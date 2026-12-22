$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
function Init-PdfReader {
    Add-Type -AssemblyName System.Runtime.WindowsRuntime
    $null = [Windows.Storage.StorageFile,Windows.Storage,ContentType=WindowsRuntime]
    $null = [Windows.Data.Pdf.PdfDocument,Windows.Data.Pdf,ContentType=WindowsRuntime]
    $null = [Windows.Data.Pdf.PdfPageRenderOptions,Windows.Data.Pdf,ContentType=WindowsRuntime]
    $null = [Windows.Storage.Streams.InMemoryRandomAccessStream,Windows.Storage.Streams,ContentType=WindowsRuntime]
    $script:asOp = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
        $_.Name -eq 'AsTask' -and $_.IsGenericMethodDefinition -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
    } | Select-Object -First 1
    $script:asAction = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
        $_.Name -eq 'AsTask' -and -not $_.IsGenericMethod -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncAction'
    } | Select-Object -First 1
    if (-not $script:asOp -or -not $script:asAction) { throw 'Adaptador WinRT indisponivel' }
}
function Await-WinRt($operation,[type]$type=$null,[int]$timeoutMs=30000) {
    if ($type) { $method=$script:asOp.MakeGenericMethod($type) } else { $method=$script:asAction }
    $task=$method.Invoke($null,@($operation))
    if (-not $task.Wait($timeoutMs)) { try { $operation.Cancel() } catch {}; throw 'Tempo limite ao ler PDF' }
    $task.GetAwaiter().GetResult()
}

Add-Type -ReferencedAssemblies 'System.Drawing.dll','System.dll' -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Drawing.Drawing2D;
using System.Drawing.Printing;
public static class QNativePrint {
 public static Bitmap Opaque(Bitmap src) {
  Bitmap dst=new Bitmap(src.Width,src.Height,PixelFormat.Format24bppRgb);
  using(Graphics g=Graphics.FromImage(dst)) {
   g.Clear(Color.White);
   g.DrawImageUnscaled(src,0,0);
  }
  return dst;
 }
 public static int Ink(Bitmap bmp) {
  int n=0;
  int dx=Math.Max(1,bmp.Width/160), dy=Math.Max(1,bmp.Height/160);
  for(int y=0;y<bmp.Height;y+=dy) for(int x=0;x<bmp.Width;x+=dx) {
   Color c=bmp.GetPixel(x,y); if(c.R<245 || c.G<245 || c.B<245) n++;
  }
  return n;
 }
 public static string Print(Bitmap bmp,string queue,bool landscape,int dpi) {
  using(PrintDocument d=new PrintDocument()) {
   d.PrinterSettings.PrinterName=queue;
   if(!d.PrinterSettings.IsValid) throw new Exception("Fila invalida.");
   d.PrinterSettings.Copies=1;
   d.PrinterSettings.Collate=false;
   if(d.PrinterSettings.CanDuplex) d.PrinterSettings.Duplex=Duplex.Simplex;
   d.DocumentName="QUALITY TESTE NATIVO PDF - 1 pagina";
   d.PrintController=new StandardPrintController();
   d.OriginAtMargins=false;
   // Test-only virtual output; production removes this variable from the child.
   string testOutput=Environment.GetEnvironmentVariable("Q44_TEST_OUTPUT");
   if(!String.IsNullOrEmpty(testOutput)) {
    if(queue!="Microsoft Print to PDF") throw new Exception("Saida virtual invalida.");
    d.PrinterSettings.PrintToFile=true; d.PrinterSettings.PrintFileName=testOutput;
   }
   d.DefaultPageSettings.Landscape=landscape;
   d.DefaultPageSettings.Color=false;
   foreach(PaperSize paper in d.PrinterSettings.PaperSizes) {
    if(paper.Kind==PaperKind.A4) { d.DefaultPageSettings.PaperSize=paper; break; }
   }
   foreach(PrinterResolution r in d.PrinterSettings.PrinterResolutions) {
    if(r.X==dpi && r.Y==dpi) { d.DefaultPageSettings.PrinterResolution=r; break; }
   }
   string result="";
   int count=0;
   d.PrintPage+=(sender,e)=>{
    if(++count!=1) throw new Exception("Mais de uma pagina nao autorizada.");
    // Graphics origin is the printable area, not the physical paper edge.
    // Fit the entire source without stretching or dropping content.
    RectangleF area=e.PageSettings.PrintableArea;
    float aw=area.Width, ah=area.Height;
    // Some drivers report the portrait PrintableArea for landscape.
    if(e.PageSettings.Landscape && aw<ah) { float tmp=aw; aw=ah; ah=tmp; }
    if(!e.PageSettings.Landscape && aw>ah) { float tmp=aw; aw=ah; ah=tmp; }
    if(aw<=0 || ah<=0) throw new Exception("Area imprimivel invalida.");
    const float guard=2f; aw-=2*guard; ah-=2*guard;
    float scale=Math.Min(aw/bmp.Width,ah/bmp.Height);
    if(scale<=0) throw new Exception("Escala invalida.");
    float w=bmp.Width*scale,h=bmp.Height*scale;
    RectangleF dest=new RectangleF(guard+(aw-w)/2,guard+(ah-h)/2,w,h);
    e.Graphics.PageUnit=GraphicsUnit.Display;
    e.Graphics.InterpolationMode=InterpolationMode.HighQualityBicubic;
    e.Graphics.PixelOffsetMode=PixelOffsetMode.HighQuality;
    e.Graphics.DrawImage(bmp,dest,new RectangleF(0,0,bmp.Width,bmp.Height),GraphicsUnit.Pixel);
    e.HasMorePages=false;
    result="GDI DPI="+e.Graphics.DpiX+"x"+e.Graphics.DpiY+"; area="+area+"; destino="+dest+"; resolucao="+e.PageSettings.PrinterResolution;
   };
   d.Print();
   if(count!=1) throw new Exception("PrintPage nao executado.");
   return result;
  }
 }
}
'@
$tmp=$null;$page=$null;$stream=$null;$net=$null;$raw=$null;$bmp=$null;$doc=$null;$file=$null
try {
 $inputStream=[Console]::OpenStandardInput()
 $reader=[IO.BinaryReader]::new($inputStream)
 $count=$reader.ReadInt32()
 if($count -ne 1){throw 'A rota exata do BAT requer uma pagina selecionada'}
 $n=$reader.ReadInt32()+1
 $tmp=[IO.Path]::Combine([IO.Path]::GetTempPath(),[Guid]::NewGuid().ToString()+".pdf")
 $fileStream=[IO.File]::Open($tmp,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
 try {$inputStream.CopyTo($fileStream)} finally {$fileStream.Dispose();$reader.Dispose()}
 Init-PdfReader
 $file=Await-WinRt ([Windows.Storage.StorageFile]::GetFileFromPathAsync($tmp)) ([Windows.Storage.StorageFile])
 $doc=Await-WinRt ([Windows.Data.Pdf.PdfDocument]::LoadFromFileAsync($file)) ([Windows.Data.Pdf.PdfDocument])
 if($n -lt 1 -or $n -gt $doc.PageCount){throw 'Pagina fora do PDF'}
 $page=$doc.GetPage([uint32]($n-1))
 $size=$page.Size; if($size.Width -le 0 -or $size.Height -le 0){throw 'Geometria PDF invalida'}
 $land=$size.Width -gt $size.Height
 # Fit to A4 at 600 dpi without changing aspect ratio.
 $pw=4960.0; $ph=7014.0; if($land){$pw=7014.0;$ph=4960.0}
 $scale=[Math]::Min($pw/$size.Width,$ph/$size.Height)
 $opt=[Windows.Data.Pdf.PdfPageRenderOptions]::new()
 $opt.DestinationWidth=[uint32][Math]::Max(1,[Math]::Round($size.Width*$scale))
 $opt.DestinationHeight=[uint32][Math]::Max(1,[Math]::Round($size.Height*$scale))
 $opt.IsIgnoringHighContrast=$true
 $timer=[Diagnostics.Stopwatch]::StartNew()
 $stream=[Windows.Storage.Streams.InMemoryRandomAccessStream]::new()
 Await-WinRt ($page.RenderToStreamAsync($stream,$opt)) $null 90000 | Out-Null
 $stream.Seek(0)
 $net=[System.IO.WindowsRuntimeStreamExtensions]::AsStream($stream)
 $raw=[System.Drawing.Bitmap]::new($net)
 $bmp=[QNativePrint]::Opaque($raw)
 $ink=[QNativePrint]::Ink($bmp)
 $renderMs=$timer.ElapsedMilliseconds
 [Console]::WriteLine("START 1 $($bmp.Width)x$($bmp.Height) ink=$ink render_ms=$renderMs")
 if($ink -eq 0){throw 'Amostra sem tinta: nenhuma pagina foi enviada; selecione uma pagina com conteudo.'}

 $timer.Restart()
 $details=[QNativePrint]::Print($bmp,$env:Q42_QUEUE,$land,600)
 [Console]::WriteLine("DETAIL "+$details+" send_ms="+$timer.ElapsedMilliseconds)
 [Console]::WriteLine("PAGE 1 1 "+$ink)
 [Console]::WriteLine("DONE 1")
 [Console]::Out.Flush()
} catch { [Console]::Error.WriteLine($_.Exception.GetBaseException().Message);exit 1 }
finally {
 if($bmp){$bmp.Dispose()};if($raw){$raw.Dispose()};if($net){$net.Dispose()};if($stream){try{$stream.Dispose()}catch{}};if($page){try{$page.Dispose()}catch{}}
 $doc=$null;$file=$null
 if($tmp){[GC]::Collect();[GC]::WaitForPendingFinalizers();Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue}
}
