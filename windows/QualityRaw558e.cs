// V48. Same PDF/PJL bytes and RAW Winspool job as the successful
// 24/12/2026 physical simplex and long-edge tests. Short edge uses the
// corresponding PJL binding command, not yet physically tested on that queue.
using System;
using System.IO;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.ComponentModel;
using System.Globalization;
using System.Text;

static class QualityRaw558e {
    const int Unavailable = 20; // before StartDocPrinter only
    const long MemoryLimit = 256L * 1024L * 1024L;
    const string Uel = "\u001b%-12345X";
    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
    struct DocInfo {
        [MarshalAs(UnmanagedType.LPWStr)] public string pDocName;
        [MarshalAs(UnmanagedType.LPWStr)] public string pOutputFile;
        [MarshalAs(UnmanagedType.LPWStr)] public string pDatatype;
    }
    [DllImport("winspool.drv",EntryPoint="OpenPrinterW",ExactSpelling=true,CharSet=CharSet.Unicode,SetLastError=true)]
    [return:MarshalAs(UnmanagedType.Bool)]
    static extern bool OpenPrinter(string name,out IntPtr handle,IntPtr defaults);
    [DllImport("winspool.drv",EntryPoint="GetPrinterW",ExactSpelling=true,SetLastError=true)]
    [return:MarshalAs(UnmanagedType.Bool)]
    static extern bool GetPrinter(IntPtr handle,uint level,IntPtr data,uint size,out uint needed);
    [DllImport("winspool.drv",EntryPoint="StartDocPrinterW",ExactSpelling=true,CharSet=CharSet.Unicode,SetLastError=true)]
    static extern uint StartDocPrinter(IntPtr handle,uint level,ref DocInfo info);
    [DllImport("winspool.drv",SetLastError=true)] [return:MarshalAs(UnmanagedType.Bool)]
    static extern bool WritePrinter(IntPtr handle,IntPtr bytes,uint len,out uint written);
    [DllImport("winspool.drv",SetLastError=true)] [return:MarshalAs(UnmanagedType.Bool)]
    static extern bool EndDocPrinter(IntPtr handle);
    [DllImport("winspool.drv",SetLastError=true)] [return:MarshalAs(UnmanagedType.Bool)]
    static extern bool AbortPrinter(IntPtr handle);
    [DllImport("winspool.drv",SetLastError=true)] [return:MarshalAs(UnmanagedType.Bool)]
    static extern bool ClosePrinter(IntPtr handle);
    static Exception Fail(string api) { return new Win32Exception(Marshal.GetLastWin32Error(),api); }
    static int Skip(string reason) { Console.WriteLine("UNAVAILABLE "+reason); return Unavailable; }

    // PRINTER_INFO_2W driver name is the fifth pointer. Read only; no DEVMODE or
    // global Windows/printer configuration changes.
    static string Driver(IntPtr handle) {
        uint need;
        GetPrinter(handle,2,IntPtr.Zero,0,out need);
        if(need<5*IntPtr.Size || need>16*1024*1024) return "";
        IntPtr data=Marshal.AllocHGlobal((int)need);
        try {
            uint actual;
            if(!GetPrinter(handle,2,data,need,out actual)) return "";
            return Marshal.PtrToStringUni(Marshal.ReadIntPtr(data,4*IntPtr.Size)) ?? "";
        } finally { Marshal.FreeHGlobal(data); }
    }
    static byte[] Prefix(string side) {
        string mode;
        if(side=="off") mode="@PJL SET DUPLEX=OFF";
        else if(side=="long") mode="@PJL SET DUPLEX=ON\r\n@PJL SET BINDING=LONGEDGE";
        else if(side=="short") mode="@PJL SET DUPLEX=ON\r\n@PJL SET BINDING=SHORTEDGE";
        else throw new ArgumentException("Modo RAW invalido");
        return Encoding.ASCII.GetBytes(Uel+"@PJL JOB NAME=\"QUALITY RAW TEST\"\r\n"+mode+"\r\n@PJL ENTER LANGUAGE=PDF\r\n");
    }
    static byte[] Suffix() { return Encoding.ASCII.GetBytes("\r\n"+Uel+"@PJL EOJ\r\n"+Uel); }

    // Complete the entire byte stream before StartDocPrinter. Ordinary PDFs are
    // prepared in memory and written in one WritePrinter (except partial returns).
    // Enormous files use a private delete-on-close staging file, still one job.
    static Stream Stage(long wireLength) {
        if(wireLength<=MemoryLimit) return new MemoryStream((int)wireLength);
        string path=Path.Combine(Path.GetTempPath(),"QualityRaw558e-"+Guid.NewGuid().ToString("N")+".tmp");
        return new FileStream(path,FileMode.CreateNew,FileAccess.ReadWrite,FileShare.None,8*1024*1024,FileOptions.SequentialScan|FileOptions.DeleteOnClose);
    }
    static void CopyPdf(Stream input,Stream dest,long expected) {
        byte[] buf=new byte[1024*1024];
        byte[] first=new byte[5]; int got=0;
        while(got<5){int n=input.Read(first,got,5-got);if(n==0)throw new EndOfStreamException("PDF incompleto");got+=n;}
        if(first[0]!=37||first[1]!=80||first[2]!=68||first[3]!=70||first[4]!=45)throw new IOException("Cabecalho PDF invalido");
        dest.Write(first,0,5);
        long total=5;
        while(total<expected){
            int n=input.Read(buf,0,(int)Math.Min(buf.LongLength,expected-total));
            if(n==0)throw new EndOfStreamException("PDF incompleto");
            dest.Write(buf,0,n);total+=n;
        }
        if(input.ReadByte()!=-1)throw new IOException("PDF maior que o declarado");
    }
    static void Build(Stream input,Stream output,long expected,string side) {
        byte[] head=Prefix(side),tail=Suffix();
        output.Write(head,0,head.Length);
        CopyPdf(input,output,expected);
        output.Write(tail,0,tail.Length);
        output.Flush();
        output.Position=0;
    }
    delegate int WriteChunk(byte[] buffer,int offset,int count);
    static void WriteAll(byte[] buffer,int count,WriteChunk write) {
        int off=0;
        while(off<count) {
            int n=write(buffer,off,count-off);
            if(n<=0||n>count-off)throw new IOException("Quantidade RAW invalida");
            off+=n;
        }
    }
    static int SelfTest() {
        // Exact overheads measured on the user's BAT reports; verify all bindings,
        // unchanged PDF bytes, truncation and ordered partial-write recovery.
        byte[] pdf=new byte[3*1024*1024+73]; for(int i=0;i<pdf.Length;i++)pdf[i]=(byte)(i%251);
        byte[] marker=Encoding.ASCII.GetBytes("%PDF-1.4\n");Array.Copy(marker,pdf,marker.Length);
        string[] sides={"off","long","short"};int[] overhead={119,145,146};
        for(int i=0;i<sides.Length;i++){
            using(var source=new MemoryStream(pdf))
            using(var output=new MemoryStream()){
                Build(source,output,pdf.LongLength,sides[i]);
                byte[] actual=output.ToArray(),head=Prefix(sides[i]),tail=Suffix();
                if(actual.Length!=pdf.Length+overhead[i])return 1;
                for(int j=0;j<head.Length;j++)if(actual[j]!=head[j])return 2;
                for(int j=0;j<pdf.Length;j++)if(actual[head.Length+j]!=pdf[j])return 3;
                for(int j=0;j<tail.Length;j++)if(actual[head.Length+pdf.Length+j]!=tail[j])return 4;
                using(var received=new MemoryStream()){
                    WriteAll(actual,actual.Length,(b,o,n)=>{int k=Math.Min(n,7919);received.Write(b,o,k);return k;});
                    byte[] copied=received.ToArray();
                    if(copied.Length!=actual.Length)return 5;
                    for(int j=0;j<copied.Length;j++)if(copied[j]!=actual[j])return 6;
                }
            }
        }
        try{Build(new MemoryStream(pdf),new MemoryStream(),pdf.Length+1,"off");return 7;}catch(EndOfStreamException){}
        try{Build(new MemoryStream(pdf),new MemoryStream(),pdf.Length-1,"long");return 8;}catch(IOException){}
        Console.WriteLine("RAW PDF/PJL exact framing and partial-write tests OK (all 3 modes)");
        return 0;
    }
    static int Main(string[] args) {
        if(args.Length==1&&args[0]=="--self-test")return SelfTest();
        long expected;
        if(args.Length!=4||!Int64.TryParse(args[2],NumberStyles.None,CultureInfo.InvariantCulture,out expected)||expected<5)
            return Skip("argumentos invalidos");
        string queue=args[0],side=args[3];
        if(queue.IndexOf("558e",StringComparison.OrdinalIgnoreCase)<0)return Skip("fila nao validada para RAW 558e");
        if(side!="off"&&side!="long"&&side!="short")return Skip("modo duplex invalido");
        IntPtr h=IntPtr.Zero;bool attempted=false,active=false;uint id=0;long total=0;
        try {
            if(!OpenPrinter(queue,out h,IntPtr.Zero))return Skip("fila indisponivel");
            if(Driver(h).IndexOf("558SeriesPCL",StringComparison.OrdinalIgnoreCase)<0)return Skip("driver diferente do testado");
            long wireLength=checked(expected+Prefix(side).LongLength+Suffix().LongLength);
            using(Stream staged=Stage(wireLength)){
                using(Stream input=Console.OpenStandardInput())Build(input,staged,expected,side);
                if(staged.Length!=wireLength)return Skip("PDF preparado incompleto");
                Stopwatch watch=Stopwatch.StartNew();
                var info=new DocInfo {pDocName=args[1],pOutputFile=null,pDatatype="RAW"};
                attempted=true;
                id=StartDocPrinter(h,1,ref info);
                if(id==0)throw Fail("StartDocPrinter RAW");
                active=true;
                WriteChunk writer=(buffer,off,count)=>{
                    GCHandle pin=GCHandle.Alloc(buffer,GCHandleType.Pinned);
                    try{
                        uint wrote;
                        if(!WritePrinter(h,IntPtr.Add(pin.AddrOfPinnedObject(),off),(uint)count,out wrote))throw Fail("WritePrinter");
                        if(wrote==0||wrote>(uint)count)throw new IOException("Quantidade RAW invalida");
                        total+=wrote;return (int)wrote;
                    }finally{pin.Free();}
                };
                MemoryStream memory=staged as MemoryStream;
                if(memory!=null)WriteAll(memory.GetBuffer(),(int)wireLength,writer);
                else{
                    byte[] buf=new byte[8*1024*1024];int n;
                    while((n=staged.Read(buf,0,buf.Length))>0)WriteAll(buf,n,writer);
                }
                if(total!=wireLength)throw new IOException("Envio incompleto");
                if(!EndDocPrinter(h))throw Fail("EndDocPrinter");
                active=false;
                Console.WriteLine("OK "+id+" "+expected+" "+watch.ElapsedMilliseconds+" "+total);
                return 0;
            }
        }catch(Exception e){
            if(active&&h!=IntPtr.Zero)AbortPrinter(h);
            if(!attempted)return Skip(e.Message.Replace('\r',' ').Replace('\n',' '));
            Console.Error.WriteLine("RAW job="+id+" bytes="+total+": "+e.Message+"; verifique a fila antes de repetir.");
            return 1;
        }finally{if(h!=IntPtr.Zero)ClosePrinter(h);}
    }
}
