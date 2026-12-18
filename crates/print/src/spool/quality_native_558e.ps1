$ErrorActionPreference='Stop'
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
using System.Runtime.InteropServices;
public static class QNativePrint {
 [DllImport("kernel32.dll", SetLastError=true)] static extern IntPtr GlobalAlloc(uint flags, UIntPtr size);
 [DllImport("kernel32.dll")] static extern IntPtr GlobalLock(IntPtr h);
 [DllImport("kernel32.dll")] static extern bool GlobalUnlock(IntPtr h);
 [DllImport("kernel32.dll")] static extern IntPtr GlobalFree(IntPtr h);
 public static Bitmap Opaque(Bitmap src) {
  Bitmap dst=new Bitmap(src.Width,src.Height,PixelFormat.Format24bppRgb);
  using(Graphics g=Graphics.FromImage(dst)) { g.Clear(Color.White); g.DrawImageUnscaled(src,0,0); }
  return dst;
 }
 static void Profile(PrintDocument d,byte[] data) {
  if(data.Length==0) return;
  if(data.Length<220 || BitConverter.ToUInt16(data,68)+BitConverter.ToUInt16(data,70)!=data.Length)
   throw new Exception("DEVMODE invalido");
  IntPtr h=GlobalAlloc(2,(UIntPtr)(uint)data.Length);
  if(h==IntPtr.Zero) throw new Exception("GlobalAlloc DEVMODE");
  try {
   IntPtr p=GlobalLock(h);
   if(p==IntPtr.Zero) throw new Exception("GlobalLock DEVMODE");
   try { Marshal.Copy(data,0,p,data.Length); } finally { GlobalUnlock(h); }
   d.PrinterSettings.SetHdevmode(h);
   d.DefaultPageSettings.SetHdevmode(h);
  } finally { GlobalFree(h); }
 }
 public static void Print(string queue,string title,int copies,bool collate,string duplex,bool exact,
   byte[] profile,int total,Func<int,SizeF> getSize,Func<int,int,Bitmap> render,string output) {
  using(PrintDocument d=new PrintDocument()) {
   d.PrinterSettings.PrinterName=queue;
   if(!d.PrinterSettings.IsValid) throw new Exception("Fila invalida.");
   Profile(d,profile);
   if(copies>1 && copies>d.PrinterSettings.MaximumCopies) throw new Exception("Copias excedem limite do driver.");
   d.PrinterSettings.Copies=(short)copies;
   d.PrinterSettings.Collate=collate;
   if(duplex!="default") {
    if(!d.PrinterSettings.CanDuplex && duplex!="off") throw new Exception("Driver sem duplex.");
    if(d.PrinterSettings.CanDuplex) d.PrinterSettings.Duplex=duplex=="long"?Duplex.Vertical:duplex=="short"?Duplex.Horizontal:Duplex.Simplex;
   }
   d.DocumentName=title;
   d.PrintController=new StandardPrintController();
   d.OriginAtMargins=false;
   d.DefaultPageSettings.Color=false;
   int dpi=600;
   PrinterResolution selected=d.DefaultPageSettings.PrinterResolution;
   if(selected.X>600 && selected.Y>600) dpi=Math.Min(selected.X,selected.Y);
   else foreach(PrinterResolution r in d.PrinterSettings.PrinterResolutions) {
    if(r.X==600 && r.Y==600) { d.DefaultPageSettings.PrinterResolution=r; break; }
   }
   if(!String.IsNullOrEmpty(output)) {
    if(queue!="Microsoft Print to PDF") throw new Exception("Saida de teste invalida");
    d.PrinterSettings.PrintToFile=true; d.PrinterSettings.PrintFileName=output;
   }
   PrinterSettings.PaperSizeCollection papers=d.PrinterSettings.PaperSizes;
   int index=0;
   SizeF size=getSize(0);
   Action<PageSettings> setup=ps=>{
    ps.Landscape=size.Width>size.Height;
    ps.Color=false;
    double sw=Math.Min(size.Width,size.Height)*100.0/96.0, sh=Math.Max(size.Width,size.Height)*100.0/96.0;
    foreach(PaperSize p in papers) {
     if(Math.Abs(Math.Min(p.Width,p.Height)-sw)<=3 && Math.Abs(Math.Max(p.Width,p.Height)-sh)<=3) {
      ps.PaperSize=p; break;
     }
    }
   };
   setup(d.DefaultPageSettings);
   Bitmap first=render(0,dpi);
   try {
    d.QueryPageSettings+=(sender,e)=>{ if(index!=0) size=getSize(index); setup(e.PageSettings); };
    d.PrintPage+=(sender,e)=>{
     Bitmap bmp=index==0?first:render(index,dpi);
     try {
      RectangleF area=e.PageSettings.PrintableArea;
      float aw=area.Width,ah=area.Height;
      if((e.PageSettings.Landscape && aw<ah)||(!e.PageSettings.Landscape && aw>ah)){float swap=aw;aw=ah;ah=swap;}
      if(aw<=4||ah<=4) throw new Exception("Area imprimivel invalida.");
      // As in the physically verified test, fit to the printable area. Exact retains
      // physical size when the source fits; hardware margins may require shrinking.
      const float guard=2f; aw-=2*guard; ah-=2*guard;
      float scale=Math.Min(aw/bmp.Width,ah/bmp.Height);
      if(exact) scale=Math.Min(scale,100f/dpi);
      float w=bmp.Width*scale,h=bmp.Height*scale;
      RectangleF dest=new RectangleF(guard+(aw-w)/2,guard+(ah-h)/2,w,h);
      e.Graphics.PageUnit=GraphicsUnit.Display;
      e.Graphics.InterpolationMode=InterpolationMode.HighQualityBicubic;
      e.Graphics.PixelOffsetMode=PixelOffsetMode.HighQuality;
      e.Graphics.DrawImage(bmp,dest,new RectangleF(0,0,bmp.Width,bmp.Height),GraphicsUnit.Pixel);
      ++index; e.HasMorePages=index<total;
      Console.WriteLine("PAGE "+index+" "+total);
      Console.Out.Flush();
     } finally { if(bmp!=first) bmp.Dispose(); else {first.Dispose();first=null;} }
    };
    d.Print();
    if(index!=total) throw new Exception("Nem todas as paginas foram enviadas.");
    Console.WriteLine("DONE "+index); Console.Out.Flush();
   } finally { if(first!=null) first.Dispose(); }
  }
 }
}
'@
function Render-Page($doc,[int]$index,[int]$dpi) {
 $page=$null;$stream=$null;$net=$null;$raw=$null
 try {
  $page=$doc.GetPage([uint32]$index);$size=$page.Size
  if($size.Width -le 0 -or $size.Height -le 0){throw 'Geometria PDF invalida'}
  $w=[Math]::Max(1,[Math]::Round($size.Width*$dpi/96.0))
  $h=[Math]::Max(1,[Math]::Round($size.Height*$dpi/96.0))
  if($w*$h -gt 180000000){throw 'Pagina excede limite de memoria na resolucao escolhida'}
  $opt=[Windows.Data.Pdf.PdfPageRenderOptions]::new()
  $opt.DestinationWidth=[uint32]$w;$opt.DestinationHeight=[uint32]$h;$opt.IsIgnoringHighContrast=$true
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
$tmp=$null
try {
 $inputStream=[Console]::OpenStandardInput()
 $reader=[IO.BinaryReader]::new($inputStream)
 $length=$reader.ReadInt32()
 if($length -lt 0 -or $length -gt 1048576){throw 'Perfil invalido'}
 $profile=$reader.ReadBytes($length)
 if($profile.Length -ne $length){throw 'Perfil incompleto'}
 $tmp=[IO.Path]::Combine([IO.Path]::GetTempPath(),[Guid]::NewGuid().ToString()+".pdf")
 $fileStream=[IO.File]::Open($tmp,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
 try {$inputStream.CopyTo($fileStream)} finally {$fileStream.Dispose();$reader.Dispose()}
 Init-PdfReader
 $file=Await-WinRt ([Windows.Storage.StorageFile]::GetFileFromPathAsync($tmp)) ([Windows.Storage.StorageFile])
 $doc=Await-WinRt ([Windows.Data.Pdf.PdfDocument]::LoadFromFileAsync($file)) ([Windows.Data.Pdf.PdfDocument])
 if($doc.PageCount -lt 1){throw 'PDF sem paginas'}
 $getSize=[Func[int,System.Drawing.SizeF]]{
  param($i) $p=$doc.GetPage([uint32]$i)
  try {return [System.Drawing.SizeF]::new($p.Size.Width,$p.Size.Height)} finally {$p.Dispose()}
 }
 $render=[Func[int,int,System.Drawing.Bitmap]]{param($i,$dpi) Render-Page $doc $i $dpi}
 [QNativePrint]::Print($env:Q42_QUEUE,$env:Q42_TITLE,[int]$env:Q42_COPIES,($env:Q42_COLLATE -eq '1'),
  $env:Q42_DUPLEX,($env:Q42_EXACT -eq '1'),$profile,[int]$doc.PageCount,$getSize,$render,$env:Q42_TEST_OUTPUT)
} catch { [Console]::Error.WriteLine($_.Exception.GetBaseException().Message);exit 1 }
finally {if($tmp){Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue}}
