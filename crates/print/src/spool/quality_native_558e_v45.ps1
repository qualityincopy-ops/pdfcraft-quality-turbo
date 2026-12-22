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
 // Same PrintDocument, opaque bitmap, A4 setup, 600 dpi and DrawImage as the successful BAT.
 public static void Print(Bitmap first,string queue,string title,int copies,bool collate,string duplex,
  int total,Func<int,SizeF> size,Func<int,Bitmap> render,float paperW,float paperH,string orientation,string output) {
  using(PrintDocument d=new PrintDocument()) {
   d.PrinterSettings.PrinterName=queue;
   if(!d.PrinterSettings.IsValid) throw new Exception("Fila invalida.");
   if(copies>1 && copies>d.PrinterSettings.MaximumCopies) throw new Exception("Copias excedem limite do driver.");
   d.PrinterSettings.Copies=(short)copies;
   d.PrinterSettings.Collate=copies>1 && collate;
   if(!d.PrinterSettings.CanDuplex && duplex!="off" && duplex!="default") throw new Exception("Driver sem duplex.");
   if(d.PrinterSettings.CanDuplex) d.PrinterSettings.Duplex=duplex=="long"?Duplex.Vertical:duplex=="short"?Duplex.Horizontal:Duplex.Simplex;
   d.DocumentName=title;
   d.PrintController=new StandardPrintController();
   d.OriginAtMargins=false;
   if(!String.IsNullOrEmpty(output)) {
    if(queue!="Microsoft Print to PDF") throw new Exception("Saida de teste invalida");
    d.PrinterSettings.PrintToFile=true; d.PrinterSettings.PrintFileName=output;
   }
   PrinterSettings.PaperSizeCollection papers=d.PrinterSettings.PaperSizes;
   int index=0;
   Action<PageSettings,int> setup=(ps,i)=>{
    SizeF sz=size(i);
    ps.Landscape=orientation=="landscape" || (orientation!="portrait" && sz.Width>sz.Height);
    ps.Color=false;
    double sw=paperW>0?Math.Min(paperW,paperH):Math.Min(sz.Width,sz.Height)*100.0/96.0;
    double sh=paperH>0?Math.Max(paperW,paperH):Math.Max(sz.Width,sz.Height)*100.0/96.0;
    // Exact A4 selection used by the proven BAT, then match other requested sizes.
    if(Math.Abs(sw-827)<=4 && Math.Abs(sh-1169)<=4) {
     foreach(PaperSize p in papers) if(p.Kind==PaperKind.A4){ps.PaperSize=p;return;}
    }
    foreach(PaperSize p in papers) {
     if(Math.Abs(Math.Min(p.Width,p.Height)-sw)<=3 && Math.Abs(Math.Max(p.Width,p.Height)-sh)<=3) {ps.PaperSize=p;return;}
    }
    if(paperW>0) throw new Exception("Papel selecionado nao disponivel no driver.");
   };
   setup(d.DefaultPageSettings,0);
   foreach(PrinterResolution r in d.PrinterSettings.PrinterResolutions) {
    if(r.X==600 && r.Y==600) { d.DefaultPageSettings.PrinterResolution=r; break; }
   }
   // First sheet is set up before Print(), exactly as the BAT.
   if(total>1) d.QueryPageSettings+=(sender,e)=>{ if(index>0) setup(e.PageSettings,index); };
   d.PrintPage+=(sender,e)=>{
    Bitmap bmp=index==0?first:render(index);
    try {
     // The following drawing operation is identical to the physically verified BAT.
     RectangleF area=e.PageSettings.PrintableArea;
     float aw=area.Width, ah=area.Height;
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
     ++index;
     e.HasMorePages=index<total;
     int ink=Ink(bmp);
     Console.WriteLine("DETAIL "+index+" GDI="+e.Graphics.DpiX+"x"+e.Graphics.DpiY+"; area="+area+"; dest="+dest+"; res="+e.PageSettings.PrinterResolution+"; ink="+ink);
     // A zero sample is diagnostic only: intentionally empty pages must remain in order.
     Console.WriteLine("PAGE "+index+" "+total+" "+ink);
     Console.Out.Flush();
    } finally {if(bmp!=first) bmp.Dispose();}
   };
   d.Print();
   if(index!=total) throw new Exception("Nem todas as paginas foram enviadas.");
   Console.WriteLine("DONE "+index); Console.Out.Flush();
  }
 }
}
'@
function Render-Page($doc,[int]$index,[int]$dpi) {
 $page=$null;$stream=$null;$net=$null;$raw=$null
 try {
  $page=$doc.GetPage([uint32]$index)
  $size=$page.Size; if($size.Width -le 0 -or $size.Height -le 0){throw 'Geometria PDF invalida'}
  # Exactly the same A4 pixel target and proportional fit as the successful BAT.
  $pw=4960.0; $ph=7014.0
  if($script:paperW -gt 0 -and $script:paperH -gt 0) {
   $short=[Math]::Min($script:paperW,$script:paperH);$long=[Math]::Max($script:paperW,$script:paperH)
   if([Math]::Abs($short-827) -gt 4 -or [Math]::Abs($long-1169) -gt 4){
    $pw=$short*6.0;$ph=$long*6.0
   }
  } elseif([Math]::Abs([Math]::Min($size.Width,$size.Height)-793.7) -gt 4 -or [Math]::Abs([Math]::Max($size.Width,$size.Height)-1122.5) -gt 4){
   $pw=[Math]::Min($size.Width,$size.Height)*600.0/96.0
   $ph=[Math]::Max($size.Width,$size.Height)*600.0/96.0
  }
  # Orientation of the actual destination, not just the source page.
  $land=($env:Q43_ORIENTATION -eq 'landscape') -or (($env:Q43_ORIENTATION -ne 'portrait') -and ($size.Width -gt $size.Height))
  if($land){$swap=$pw;$pw=$ph;$ph=$swap}
  $scale=[Math]::Min($pw/$size.Width,$ph/$size.Height)
  $opt=[Windows.Data.Pdf.PdfPageRenderOptions]::new()
  $opt.DestinationWidth=[uint32][Math]::Max(1,[Math]::Round($size.Width*$scale))
  $opt.DestinationHeight=[uint32][Math]::Max(1,[Math]::Round($size.Height*$scale))
  if([double]$opt.DestinationWidth*$opt.DestinationHeight -gt 180000000){throw 'Pagina excede limite de memoria a 600 DPI'}
  $opt.IsIgnoringHighContrast=$true
  $stream=[Windows.Storage.Streams.InMemoryRandomAccessStream]::new()
  Await-WinRt ($page.RenderToStreamAsync($stream,$opt)) $null 90000 | Out-Null
  $stream.Seek(0)
  $net=[System.IO.WindowsRuntimeStreamExtensions]::AsStream($stream)
  $raw=[System.Drawing.Bitmap]::new($net)
  return [QNativePrint]::Opaque($raw)
 } finally {
  if($raw){$raw.Dispose()};if($net){$net.Dispose()};if($stream){try{$stream.Dispose()}catch{}};if($page){$page.Dispose()}
 }
}
$first=$null;$doc=$null;$file=$null
try {
 $jobDir=$env:Q45_JOB_DIR
 $path=[IO.Path]::Combine($jobDir,'document.pdf')
 $selection=[IO.File]::ReadAllBytes([IO.Path]::Combine($jobDir,'pages.bin'))
 if($selection.Length -lt 4){throw 'Selecao incompleta'}
 $count=[BitConverter]::ToInt32($selection,0)
 if($count -lt 0 -or $count -gt 1000000 -or $selection.Length -ne (4+4*$count)){throw 'Selecao invalida'}
 $pages=[int[]]::new($count)
 for($i=0;$i -lt $count;$i++){$pages[$i]=[BitConverter]::ToInt32($selection,4+4*$i)}
 Init-PdfReader
 $file=Await-WinRt ([Windows.Storage.StorageFile]::GetFileFromPathAsync($path)) ([Windows.Storage.StorageFile])
 $doc=Await-WinRt ([Windows.Data.Pdf.PdfDocument]::LoadFromFileAsync($file)) ([Windows.Data.Pdf.PdfDocument])
 if($doc.PageCount -lt 1){throw 'PDF sem paginas'}
 if($count -eq 0){$pages=[int[]](0..([int]$doc.PageCount-1))}
 foreach($p in $pages){if($p -lt 0 -or $p -ge $doc.PageCount){throw 'Pagina fora do PDF'}}
 $script:paperW=[float]::Parse($env:Q43_PAPER_W,[Globalization.CultureInfo]::InvariantCulture)
 $script:paperH=[float]::Parse($env:Q43_PAPER_H,[Globalization.CultureInfo]::InvariantCulture)
 $getSize=[Func[int,System.Drawing.SizeF]]{
  param($i) $p=$doc.GetPage([uint32]$pages[$i])
  try {return [System.Drawing.SizeF]::new($p.Size.Width,$p.Size.Height)} finally {$p.Dispose()}
 }
 $render=[Func[int,System.Drawing.Bitmap]]{param($i) Render-Page $doc $pages[$i] 600}
 # Render BEFORE creating the PrintDocument, as in the successful test.
 $timer=[Diagnostics.Stopwatch]::StartNew()
 $first=Render-Page $doc $pages[0] 600
 [Console]::WriteLine("START V45 BAT_UNICO "+$pages.Length+" "+$first.Width+"x"+$first.Height+" ink="+[QNativePrint]::Ink($first)+" render_ms="+$timer.ElapsedMilliseconds)
 [Console]::Out.Flush()
 [QNativePrint]::Print($first,$env:Q42_QUEUE,$env:Q42_TITLE,[int]$env:Q42_COPIES,($env:Q42_COLLATE -eq '1'),
  $env:Q42_DUPLEX,$pages.Length,$getSize,$render,$script:paperW,$script:paperH,$env:Q43_ORIENTATION,$env:Q42_TEST_OUTPUT)
} catch { [Console]::Error.WriteLine($_.Exception.GetBaseException().Message);exit 1 }
finally {
 if($first){$first.Dispose()};$doc=$null;$file=$null
 # The parent removes the job directory after this process releases WinRT handles.
}
