// Quality in Copy V47: exact original-PDF RAW transport, same Winspool calls as the
// successful 2026-12-23 BAT. No rasterization, PJL rewrite, or driver configuration changes.
using System;
using System.IO;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.ComponentModel;
using System.Drawing.Printing;
using System.Globalization;

static class QualityRaw558e {
    const string TestedQueue = "KONICA 558e - Preto e branco";
    const int Unavailable = 20;  // reserved exclusively for failures before StartDocPrinter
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

    // PRINTER_INFO_2W begins with five pointers: server, queue, share, port, driver.
    // Read only the documented driver-name field; never modify the returned DEVMODE.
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
    static bool A4(PaperSize p) {
        return p.Kind==PaperKind.A4 ||
            (Math.Abs(Math.Min(p.Width,p.Height)-827)<=3 && Math.Abs(Math.Max(p.Width,p.Height)-1169)<=3);
    }
    static bool DefaultSimplexA4(string queue) {
        var settings=new PrinterSettings { PrinterName=queue };
        return settings.IsValid && settings.Copies==1 &&
            (!settings.CanDuplex || settings.Duplex==Duplex.Simplex) &&
            A4(settings.DefaultPageSettings.PaperSize);
    }
    static int Skip(string reason) {
        Console.WriteLine("UNAVAILABLE "+reason);
        return Unavailable;
    }

    // Exact byte stream, handles partial WritePrinter returns and detects short/long input.
    // Used by both real spool and the no-printer byte-stream regression below.
    delegate int WriteChunk(byte[] buffer,int offset,int count);
    static long CopyExact(Stream source,long expected,WriteChunk write) {
        byte[] buffer=new byte[1024*1024];
        long total=0;
        while(total<expected) {
            int count=source.Read(buffer,0,(int)Math.Min(buffer.Length,expected-total));
            if(count<=0) throw new EndOfStreamException("PDF incompleto.");
            int off=0;
            while(off<count) {
                int n=write(buffer,off,count-off);
                if(n<=0 || n>count-off) throw new IOException("Quantidade escrita invalida.");
                off+=n; total+=n;
            }
        }
        if(source.ReadByte()!=-1) throw new IOException("PDF maior que o declarado.");
        return total;
    }
    static bool IsPdfHeader(byte[] prefix) {
        return prefix.Length==5 && prefix[0]==37 && prefix[1]==80 && prefix[2]==68 && prefix[3]==70 && prefix[4]==45;
    }
    static int Main(string[] args) {
        if(args.Length==1 && args[0]=="--self-test") {
            // A stream larger than a chunk, varying every byte; artificial partial writes.
            byte[] source=new byte[3*1024*1024+73];
            for(int i=0;i<source.Length;i++) source[i]=(byte)(i%251);
            using(var input=new MemoryStream(source))
            using(var output=new MemoryStream()) {
                long result=CopyExact(input,source.LongLength,(buffer,off,count)=>{
                    int n=Math.Min(count,7919); output.Write(buffer,off,n); return n;
                });
                byte[] actual=output.ToArray();
                if(result!=source.LongLength || actual.Length!=source.Length) return 1;
                for(int i=0;i<actual.Length;i++) if(actual[i]!=source[i]) return 1;
            }
            try {
                CopyExact(new MemoryStream(new byte[10]),11,(b,o,n)=>n);
                return 2;
            } catch(EndOfStreamException) {}
            try {
                CopyExact(new MemoryStream(new byte[11]),10,(b,o,n)=>n);
                return 3;
            } catch(IOException) {}
            Console.WriteLine("RAW exact stream, partial-write and length tests OK"); return 0;
        }
        long expected;
        if(args.Length!=3 || !Int64.TryParse(args[2],NumberStyles.None,CultureInfo.InvariantCulture,out expected) || expected<5)
            return Skip("argumentos invalidos");
        string queue=args[0];
        if(!String.Equals(queue,TestedQueue,StringComparison.OrdinalIgnoreCase))
            return Skip("fila nao validada fisicamente");
        IntPtr h=IntPtr.Zero;
        bool attempted=false, active=false;
        uint id=0;
        long total=0;
        Stopwatch watch=Stopwatch.StartNew();
        try {
            if(!OpenPrinter(queue,out h,IntPtr.Zero)) return Skip("fila indisponivel");
            if(Driver(h).IndexOf("558SeriesPCL",StringComparison.OrdinalIgnoreCase)<0)
                return Skip("driver diferente do testado");
            if(!DefaultSimplexA4(queue))
                return Skip("padrao do driver nao e uma copia A4 simplex");
            using(Stream input=Console.OpenStandardInput()) {
                byte[] prefix=new byte[5];
                int got=0;
                while(got<5) {int n=input.Read(prefix,got,5-got);if(n==0)break;got+=n;}
                if(got!=5 || !IsPdfHeader(prefix)) return Skip("cabecalho PDF invalido");
                DocInfo doc=new DocInfo {pDocName=args[1],pOutputFile=null,pDatatype="RAW"};
                attempted=true;
                id=StartDocPrinter(h,1,ref doc);
                if(id==0) throw Fail("StartDocPrinter RAW");
                active=true;
                WriteChunk writer=(buffer,off,count)=>{
                    GCHandle pin=GCHandle.Alloc(buffer,GCHandleType.Pinned);
                    try {
                        uint wrote;
                        if(!WritePrinter(h,IntPtr.Add(pin.AddrOfPinnedObject(),off),(uint)count,out wrote)) throw Fail("WritePrinter");
                        if(wrote==0 || wrote>(uint)count) throw new IOException("Quantidade escrita invalida.");
                        total+=wrote;
                        return (int)wrote;
                    } finally { pin.Free(); }
                };
                int sent=0;
                while(sent<5) sent+=writer(prefix,sent,5-sent);
                CopyExact(input,expected-5,writer);
                if(total!=expected) throw new IOException("PDF incompleto.");
                if(!EndDocPrinter(h)) throw Fail("EndDocPrinter");
                active=false;
                Console.WriteLine("OK "+id+" "+total+" "+watch.ElapsedMilliseconds);
                return 0;
            }
        } catch(Exception e) {
            if(active && h!=IntPtr.Zero) AbortPrinter(h);
            if(!attempted) return Skip(e.Message.Replace('\r',' ').Replace('\n',' '));
            Console.Error.WriteLine("RAW job="+id+" bytes="+total+": "+e.Message+"; verifique a fila antes de repetir.");
            return 1;
        } finally { if(h!=IntPtr.Zero) ClosePrinter(h); }
    }
}
