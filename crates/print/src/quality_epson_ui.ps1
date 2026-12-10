$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[System.Text.Encoding]::UTF8
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class EpsonProfile {
 [DllImport("winspool.drv",CharSet=CharSet.Unicode)] static extern bool OpenPrinter(string n,out IntPtr h,IntPtr d);
 [DllImport("winspool.drv")] static extern bool ClosePrinter(IntPtr h);
 [DllImport("winspool.drv",CharSet=CharSet.Unicode)] static extern int DocumentProperties(IntPtr w,IntPtr h,string n,IntPtr o,IntPtr i,int m);
 delegate bool EnumProc(IntPtr h,IntPtr l);
 [DllImport("user32.dll")] static extern bool EnumThreadWindows(uint id,EnumProc cb,IntPtr l);
 [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h,EnumProc cb,IntPtr l);
 [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h,StringBuilder b,int n);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h,StringBuilder b,int n);
 [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] static extern bool IsWindowEnabled(IntPtr h);
 [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr h);
 [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr h);
 [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr h,int id);
 [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h,out Rect r);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr h,uint m,IntPtr w,StringBuilder l);
 [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [StructLayout(LayoutKind.Sequential)] struct Rect {public int L,T,R,B;}
 static string Text(IntPtr h,bool cls=false){var b=new StringBuilder(512);if(cls)GetClassName(h,b,b.Capacity);else GetWindowText(h,b,b.Capacity);return b.ToString();}
 static List<IntPtr> Kids(IntPtr h){var a=new List<IntPtr>();EnumChildWindows(h,(x,l)=>{if(IsWindowVisible(x)&&IsWindowEnabled(x))a.Add(x);return true;},IntPtr.Zero);return a;}
 static string Norm(string s){var b=new StringBuilder();foreach(char c in s.ToLowerInvariant().Normalize(NormalizationForm.FormD))if(char.IsLetterOrDigit(c))b.Append(c);return b.ToString();}
 static IntPtr Combo(IntPtr h,string[] labels){
 var a=Kids(h);IntPtr best=IntPtr.Zero;int score=int.MaxValue;
 foreach(var x in a){if(Text(x,true)!="Static")continue;string n=Norm(Text(x));bool match=false;foreach(string l in labels)if(n==Norm(l))match=true;if(!match)continue;Rect r;GetWindowRect(x,out r);
 foreach(var y in a){if(Text(y,true)!="ComboBox")continue;Rect q;GetWindowRect(y,out q);int dy=Math.Abs((q.T+q.B)-(r.T+r.B));if(q.L<r.R-12||dy>32)continue;int v=dy*10+Math.Abs(q.L-r.R);if(v<score){score=v;best=y;}}}return best;}
 static string Item(IntPtr h,int i){int len=SendMessage(h,0x149,(IntPtr)i,IntPtr.Zero).ToInt32();if(len<0||len>4096)return "";var b=new StringBuilder(len+1);SendMessage(h,0x148,(IntPtr)i,b);return b.ToString();}
 static int Find(IntPtr h,string[] choices){if(h==IntPtr.Zero)return -1;int n=SendMessage(h,0x146,IntPtr.Zero,IntPtr.Zero).ToInt32();foreach(string want in choices)for(int i=0;i<n;i++)if(Norm(Item(h,i))==Norm(want))return i;return -1;}
 static bool Set(IntPtr h,string[] choices){int i=Find(h,choices);if(i<0)return false;SendMessage(h,0x14E,(IntPtr)i,IntPtr.Zero);SendMessage(GetParent(h),0x111,(IntPtr)((1<<16)|(GetDlgCtrlID(h)&65535)),h);SendMessage(GetParent(h),0x111,(IntPtr)((9<<16)|(GetDlgCtrlID(h)&65535)),h);return true;}
 static bool Verify(IntPtr h,string[] choices){int i=Find(h,choices);return i>=0&&SendMessage(h,0x147,IntPtr.Zero,IntPtr.Zero).ToInt32()==i;}
 public static byte[] Run(string printer,string preset,byte[] input){
 IntPtr ph;if(!OpenPrinter(printer,out ph,IntPtr.Zero))throw new Exception("OpenPrinter falhou");
 IntPtr dm=IntPtr.Zero;IntPtr src=IntPtr.Zero;
 try{int size=DocumentProperties(IntPtr.Zero,ph,printer,IntPtr.Zero,IntPtr.Zero,0);if(size<=0||size>1048576)throw new Exception("DEVMODE inválido");
 dm=Marshal.AllocHGlobal(size);int mode=2|4;
 if(input.Length==size){src=Marshal.AllocHGlobal(size);Marshal.Copy(input,0,src,size);mode|=8;}
 uint tid=GetCurrentThreadId();bool verified=false;string error="Controles Epson não encontrados";
 var worker=new Thread(()=>{IntPtr dialog=IntPtr.Zero;try{
 string[] sl={"Origem do papel","Paper Source"},ml={"Tipo de papel","Paper Type","Media Type"},ql={"Qualidade","Quality"};
 string[] source=preset=="comum"?new[]{"Gaveta de papel 1","Paper Cassette 1","Cassette 1"}:new[]{"Alimentador de papel traseiro","Rear Paper Feeder","Rear Paper Feed"};
 string[] media=preset=="comum"?new[]{"Papel comum / Bright White Paper","Plain Paper / Bright White Paper","Plain Paper","Papel comum"}:preset=="cartao"?new[]{"Cartão 1","Card Stock 1","Cardstock 1"}:new[]{"Premium Presentation Paper Matte","Premium Presentation Paper","Premium Presentation Matte"};
 string[] quality=preset=="comum"?new[]{"Normal","Standard","Padrão"}:new[]{"Alto","High","Alta"};
 for(int n=0;n<60;n++){EnumThreadWindows(tid,(h,l)=>{if(IsWindowVisible(h)&&Combo(h,sl)!=IntPtr.Zero&&Combo(h,ml)!=IntPtr.Zero){dialog=h;return false;}return true;},IntPtr.Zero);if(dialog!=IntPtr.Zero)break;Thread.Sleep(100);}
 if(dialog==IntPtr.Zero)return;
 for(int attempt=0;attempt<3;attempt++){
 if(!Set(Combo(dialog,sl),source)){error="Origem do papel indisponível";break;}Thread.Sleep(250);
 if(!Set(Combo(dialog,ml),media)){error="Tipo de papel indisponível";break;}Thread.Sleep(350);
 if(!Set(Combo(dialog,ql),quality)){error="Qualidade indisponível";break;}Thread.Sleep(350);
 if(Verify(Combo(dialog,sl),source)&&Verify(Combo(dialog,ml),media)&&Verify(Combo(dialog,ql),quality)){verified=true;break;}
 error="Driver não confirmou os três parâmetros";
 }
 }catch(Exception e){error=e.Message;}finally{if(dialog!=IntPtr.Zero){int id=verified?1:2;IntPtr btn=GetDlgItem(dialog,id);if(btn!=IntPtr.Zero)PostMessage(btn,0xF5,IntPtr.Zero,IntPtr.Zero);else PostMessage(dialog,0x111,(IntPtr)id,IntPtr.Zero);}}});
 worker.IsBackground=true;worker.Start();int result=DocumentProperties(IntPtr.Zero,ph,printer,dm,src,mode);worker.Join(1000);
 if(result!=1||!verified)throw new Exception(error);
 byte[] bytes=new byte[size];Marshal.Copy(dm,bytes,0,size);return bytes;
 }finally{if(dm!=IntPtr.Zero)Marshal.FreeHGlobal(dm);if(src!=IntPtr.Zero)Marshal.FreeHGlobal(src);ClosePrinter(ph);}
 }
}
'@
$hex=$env:QUALITY_DM
$bytes=New-Object byte[] ([int]($hex.Length/2))
for($i=0;$i -lt $bytes.Length;$i++){$bytes[$i]=[Convert]::ToByte($hex.Substring($i*2,2),16)}
$result=[EpsonProfile]::Run($env:QUALITY_PRINTER,$env:QUALITY_PRESET,$bytes)
[BitConverter]::ToString($result).Replace('-','')
