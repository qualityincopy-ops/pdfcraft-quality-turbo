using System;
using System.Collections.Concurrent;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Printing;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;
using Windows.Data.Pdf;
using Windows.Storage.Streams;
using Windows.Graphics.Imaging;
using Image = System.Drawing.Image;
using Color = System.Drawing.Color;

// This module only handles a finished, saved PDF, one page per side.
// The Windows dialog owns all printer-specific settings, including copies and duplex.
sealed class Direto : Form {
    const string TitleText = "PdfCraft  ·  Envio direto V2";
    readonly Button choose = new Button(), send = new Button(), cancel = new Button();
    readonly ComboBox dpi = new ComboBox();
    readonly Label name = new Label(), status = new Label(), detail = new Label();
    readonly ProgressBar bar = new ProgressBar();
    string path;
    Book book;
    bool busy;
    CancellationTokenSource stop;
    readonly Color ink = Color.FromArgb(23,42,56), accent = Color.FromArgb(0,105,93);

    Direto(string initial) {
        Text = TitleText;
        Font = new Font("Segoe UI",10);
        ForeColor = ink;
        BackColor = Color.White;
        AutoScaleMode = AutoScaleMode.Dpi;
        ClientSize = new Size(566,320);
        StartPosition = FormStartPosition.CenterScreen;
        MaximizeBox = false;
        FormBorderStyle = FormBorderStyle.FixedSingle;
        var heading = new Label {Text="Envio direto V2", Font=new Font("Segoe UI",18,FontStyle.Bold)};
        Add(heading,20,14,304,44);
        Add(choose,390,17,154,36); choose.Text="&Abrir PDF";
        Add(name,23,73,520,25); name.AutoEllipsis=true; name.Text="Abra um PDF ou solte o arquivo aqui.";
        Add(detail,23,100,520,24); detail.Text="Uma página por lado, ajustada à área de impressão.";
        Add(dpi,23,141,220,34); dpi.DropDownStyle=ComboBoxStyle.DropDownList;
        dpi.Items.AddRange(new object[]{"300 DPI  ·  Uso diário","600 DPI  ·  Detalhes finos"}); dpi.SelectedIndex=0;
        Add(send,267,135,277,40); send.Text="Escolher &impressora e imprimir…"; send.FlatStyle=FlatStyle.Flat;
        send.BackColor=accent; send.ForeColor=Color.White; send.Enabled=false;
        Add(bar,23,198,521,10);
        Add(status,23,222,520,51); status.Text="Escolha o papel, a qualidade e o frente e verso nas propriedades da impressora.";
        Add(cancel,391,276,153,32); cancel.Text="Interromper"; cancel.Visible=false;
        AcceptButton=choose;
        choose.Click += delegate { SelectFile(); };
        send.Click += async delegate { await Send(); };
        cancel.Click += delegate { if(stop!=null) { stop.Cancel(); cancel.Enabled=false; status.Text="Interrompendo o envio…"; } };
        AllowDrop=true;
        DragEnter += delegate(object s, DragEventArgs e) {
            if(!busy && e.Data.GetDataPresent(DataFormats.FileDrop)) e.Effect=DragDropEffects.Copy;
        };
        DragDrop += async delegate(object s, DragEventArgs e) {
            string[] files=e.Data.GetData(DataFormats.FileDrop) as string[];
            if(files!=null && files.Length==1) await Open(files[0]);
            else MessageBox.Show(this,"Solte um PDF por vez.",TitleText);
        };
        Shown += async delegate { if(initial!=null) await Open(initial); else SelectFile(); };
        FormClosing += delegate(object s,FormClosingEventArgs e) {
            if(busy) { e.Cancel=true; if(stop!=null) stop.Cancel(); }
            else if(book!=null) book.Dispose();
        };
    }
    void Add(Control c,int x,int y,int w,int h) { c.SetBounds(x,y,w,h); Controls.Add(c); }
    void LockUI(bool value) {
        busy=value; choose.Enabled=!value; send.Enabled=!value && book!=null; dpi.Enabled=!value;
    }
    async void SelectFile() {
        if(busy) return;
        using(var fd=new OpenFileDialog {Filter="Documentos PDF|*.pdf",Multiselect=false,CheckFileExists=true})
            if(fd.ShowDialog(this)==DialogResult.OK) await Open(fd.FileName);
    }
    async Task Open(string file) {
        if(busy) return;
        LockUI(true);
        try {
            if(book!=null) {book.Dispose();book=null;}
            path=Path.GetFullPath(file);
            name.Text=Path.GetFileName(path).Replace("&","&&"); bar.Value=0;
            status.Text="Abrindo…"; detail.Text="";
            book=await Task.Run(()=>new Book(path));
            detail.Text=book.Count+" pág.  ·  1 página por lado  ·  Ajustar à área de impressão";
            status.Text="Escolha o papel, a qualidade e o frente e verso nas propriedades da impressora.";
            AcceptButton=send;
        } catch(Exception ex) { status.Text="Não foi possível abrir. "+ex.GetBaseException().Message; AcceptButton=choose; }
        finally {LockUI(false);}
    }
    async Task Send() {
        if(busy || book==null) return;
        LockUI(true);
        bool started=false;
        try {
            using(var job=new PrintDocument())
            using(var dialog=new PrintDialog()) {
                job.DocumentName=Path.GetFileName(path); job.OriginAtMargins=false;
                job.PrintController=new StandardPrintController();
                var ps=job.PrinterSettings;
                ps.MinimumPage=ps.FromPage=1; ps.MaximumPage=ps.ToPage=book.Count;
                dialog.Document=job; dialog.UseEXDialog=true;
                dialog.AllowPrintToFile=false; dialog.AllowSomePages=true;
                dialog.AllowSelection=false; dialog.AllowCurrentPage=false;
                if(dialog.ShowDialog(this)!=DialogResult.OK) return;
                var watch=Stopwatch.StartNew();
                ps=job.PrinterSettings;
                if(ps.PrintToFile) throw new InvalidOperationException("Selecione a impressora física.");
                bool subset=ps.PrintRange==PrintRange.SomePages;
                int first=subset?ps.FromPage:1, last=subset?ps.ToPage:book.Count;
                if(first<1 || last<first || last>book.Count) throw new InvalidOperationException("Intervalo de páginas inválido.");
                int resolution=dpi.SelectedIndex==0?300:600;
                int n=last-first+1;
                string printer=ps.PrinterName;
                stop=new CancellationTokenSource();
                cancel.Enabled=true; cancel.Visible=true;
                bar.Value=0; bar.Maximum=n;
                started=true; status.Text="Abrindo trabalho em "+printer+"…";
                var token=stop.Token;
                Action<int> report=delegate(int done) {
                    if(done>1 && done<n && done%4!=0) return;
                    BeginInvoke((Action)delegate {
                        if(stop==null || token.IsCancellationRequested) return;
                        bar.Value=Math.Min(bar.Maximum,done);
                        status.Text="Enviando para "+printer+"   ·   "+done+" de "+n;
                    });
                };
                string result=await Task.Run(()=>Print(book,job,first,last,resolution,watch,report,token));
                status.Text=printer+"  ·  "+n+" pág.\r\n"+result;
                AcceptButton=choose;
            }
        } catch(Exception ex) {
            status.Text=(started?"Envio interrompido. Confira a fila antes de reenviar. ":"Falha ao abrir a impressão. ")+ex.GetBaseException().Message;
        } finally {
            if(stop!=null) stop.Dispose(); stop=null; cancel.Visible=false; LockUI(false);
        }
    }

    sealed class Book : IDisposable {
        readonly Stream file;
        readonly byte[] snapshot;
        // Keep only a small, immutable source in RAM. Independent readers can reuse
        // those exact bytes even if someone replaces the file on disk.
        public bool CanShare {get {return snapshot!=null;}}
        public Book Reader(){return new Book(null,snapshot);}
        readonly IRandomAccessStream input;
        readonly PdfDocument pdf;
        public readonly int Count;
        public Book(string path,byte[] shared=null) {
            try {
                snapshot=shared;
                if(shared==null) {
                    var source=new FileStream(path,FileMode.Open,FileAccess.Read,FileShare.Read);
                    file=source;
                    if(source.Length<=96L*1024*1024) {
                        snapshot=new byte[(int)source.Length];
                        source.ReadExactly(snapshot);
                        source.Dispose();
                    }
                }
                if(snapshot!=null) file=new MemoryStream(snapshot,false);
                input=file.AsRandomAccessStream();
                pdf=PdfDocument.LoadFromStreamAsync(input).AsTask().GetAwaiter().GetResult();
                if(pdf.IsPasswordProtected || pdf.PageCount==0 || pdf.PageCount>32767)
                    throw new InvalidOperationException("Para este documento, use o leitor completo.");
                Count=checked((int)pdf.PageCount);
            } catch { Dispose(); throw; }
        }
        public void Dispose() {if(input!=null) input.Dispose(); if(file!=null) file.Dispose();}
        public PageData Render(int index,int resolution,CancellationToken ct,Task<SizeF> paper=null) {
            ct.ThrowIfCancellationRequested();
            using(var page=pdf.GetPage((uint)index)) {
                double w=page.Size.Width,h=page.Size.Height;
                if(!(w>0 && h>0)) throw new InvalidDataException("Tamanho de página inválido.");
                double scale=resolution/96.0;
                double pw=Math.Ceiling(w*scale),ph=Math.Ceiling(h*scale);
                // Large originals are fit to the actual printable area at the requested
                // output DPI, instead of building a gigantic full-size intermediate.
                if(paper!=null && (pw*ph>10000000 || pw>8192 || ph>8192)) {
                    SizeF area=paper.WaitAsync(ct).GetAwaiter().GetResult();
                    double x=area.Width*resolution/100.0, y=area.Height*resolution/100.0;
                    if((x>y)!=(w>h)) (x,y)=(y,x);
                    double fit=Math.Min(x/w,y/h);
                    if(fit>0 && fit<scale) {pw=Math.Ceiling(w*fit); ph=Math.Ceiling(h*fit);}
                }
                if(pw>16384 || ph>16384 || pw*ph>72000000)
                    throw new InvalidDataException("Página muito grande. Selecione 300 DPI ou use o leitor completo.");
                var settings=new PdfPageRenderOptions {
                    DestinationWidth=(uint)pw,DestinationHeight=(uint)ph,
                    IsIgnoringHighContrast=true, BitmapEncoderId=BitmapEncoder.BmpEncoderId
                };
                // A failed conversion can be retried losslessly before the driver sees
                // a page. Never retry a submitted page or a whole print job.
                for(int attempt=0;;attempt++) {
                    var data=new PageData(index);
                    try {
                        page.RenderToStreamAsync(data.Buffer,settings).AsTask(ct).GetAwaiter().GetResult();
                        if(data.Buffer.Size==0) throw new InvalidDataException("Imagem vazia.");
                        data.Buffer.Seek(0);
                        return data;
                    } catch(Exception ex) {
                        data.Dispose();
                        ct.ThrowIfCancellationRequested();
                        if(attempt!=0 || ex is OutOfMemoryException) throw;
                        settings.BitmapEncoderId=BitmapEncoder.PngEncoderId;
                    }
                }
            }
        }
    }

    sealed class PageData : IDisposable {
        public readonly int Index;
        public readonly InMemoryRandomAccessStream Buffer=new InMemoryRandomAccessStream();
        public PageData(int i){Index=i;}
        public void Dispose(){Buffer.Dispose();}
        public void Draw(Graphics g, float width, float height) {
            using(Stream s=Buffer.AsStreamForRead())
            using(Image image=Image.FromStream(s,false,false)) {
                if((width>height)!=(image.Width>image.Height)) image.RotateFlip(RotateFlipType.Rotate90FlipNone);
                float k=Math.Min(width/image.Width,height/image.Height);
                if(!(k>0)) throw new InvalidDataException("Área de impressão inválida.");
                float w=image.Width*k,h=image.Height*k;
                g.DrawImage(image,new RectangleF((width-w)/2,(height-h)/2,w,h),new RectangleF(0,0,image.Width,image.Height),GraphicsUnit.Pixel);
            }
        }
    }

    // Workers are capped according to estimated available RAM. No large
    // reservation, no system printer polling and no concurrent calls on one PDF reader.
    static int Workers(Book book,int n,int dpi) {
        if(n<=1 || !book.CanShare) return 1;
        var mem=GC.GetGCMemoryInfo();
        long available=mem.TotalAvailableMemoryBytes;
        if(mem.MemoryLoadBytes>0 && mem.HighMemoryLoadThresholdBytes>0)
            available=Math.Min(available, Math.Max(0L,mem.HighMemoryLoadThresholdBytes-mem.MemoryLoadBytes));
        long budget=Math.Min(6L<<30,available/2);
        int slots=(int)(budget/((dpi>300?1024L:512L)<<20));
        return Math.Max(1,Math.Min(n,Math.Min(slots,Math.Min(4,Environment.ProcessorCount))));
    }

    static void Feed(Book book,int first,int last,int resolution,Action<Func<PageData>> consume,
                     CancellationToken token,Task<SizeF> paper=null) {
        int count=Workers(book,last-first+1,resolution);
        using(var linked=CancellationTokenSource.CreateLinkedTokenSource(token)) {
            var ct=linked.Token;
            var lanes=new BlockingCollection<PageData>[count];
            var tasks=new Task[count];
            try {
                for(int lane=0;lane<count;lane++) {
                    int offset=lane;
                    var queue=lanes[lane]=new BlockingCollection<PageData>(1);
                    tasks[lane]=Task.Factory.StartNew(delegate {
                        int i=first-1+offset;
                        Book reader=null;
                        try {
                            ct.ThrowIfCancellationRequested();
                            reader=offset==0?book:book.Reader();
                            for(;i<last;i+=count) {
                                var page=reader.Render(i,resolution,ct,paper);
                                try {queue.Add(page,ct);}
                                catch {page.Dispose();throw;}
                            }
                        } catch(OperationCanceledException) {throw;}
                        catch(Exception ex) {
                            throw new InvalidDataException("Página "+(i+1)+". "+ex.GetBaseException().Message);
                        } finally {
                            queue.CompleteAdding();
                            if(offset!=0 && reader!=null) reader.Dispose();
                        }
                    },CancellationToken.None,TaskCreationOptions.LongRunning,TaskScheduler.Default);
                }
                int expected=first-1;
                consume(delegate {
                    ct.ThrowIfCancellationRequested();
                    int lane=(expected-(first-1))%count;
                    PageData page;
                    if(expected>=last || !lanes[lane].TryTake(out page,Timeout.Infinite,ct)) {
                        tasks[lane].GetAwaiter().GetResult();
                        throw new InvalidDataException("Documento incompleto.");
                    }
                    if(page.Index!=expected++) {page.Dispose();throw new InvalidDataException("Ordem de páginas incorreta.");}
                    return page;
                });
                if(expected!=last) throw new InvalidDataException("Documento incompleto.");
                Task.WhenAll(tasks).GetAwaiter().GetResult();
            } finally {
                linked.Cancel();
                foreach(var t in tasks) if(t!=null) {
                    try {t.GetAwaiter().GetResult();} catch(Exception) { /* propagate the original failure */ }
                }
                foreach(var queue in lanes) if(queue!=null) {
                    PageData spare;
                    while(queue.TryTake(out spare)) spare.Dispose();
                    queue.Dispose();
                }
            }
        }
    }

    // Observe the native job creation without enumerating or querying the queues.
    sealed class TimedController : PrintController {
        readonly StandardPrintController native=new StandardPrintController();
        readonly Stopwatch clock;
        public double OpenSeconds {get;private set;}
        public TimedController(Stopwatch watch){clock=watch;}
        public override void OnStartPrint(PrintDocument doc,PrintEventArgs args) {
            native.OnStartPrint(doc,args);
            OpenSeconds=clock.Elapsed.TotalSeconds;
        }
        public override Graphics OnStartPage(PrintDocument doc,PrintPageEventArgs args){return native.OnStartPage(doc,args);}
        public override void OnEndPage(PrintDocument doc,PrintPageEventArgs args){native.OnEndPage(doc,args);}
        public override void OnEndPrint(PrintDocument doc,PrintEventArgs args){native.OnEndPrint(doc,args);}
    }

    static string Print(Book book,PrintDocument job,int first,int last,int resolution,Stopwatch clock,Action<int> report,CancellationToken token) {
        int drawn=0,total=last-first+1;
        double firstDraw=0;
        bool aborted=false;
        var paper=new TaskCompletionSource<SizeF>(TaskCreationOptions.RunContinuationsAsynchronously);
        var controller=new TimedController(clock);
        job.PrintController=controller;
        Feed(book,first,last,resolution,delegate(Func<PageData> next) {
            job.PrintPage+=delegate(object sender,PrintPageEventArgs e) {
                try {
                    token.ThrowIfCancellationRequested();
                    var area=e.Graphics.VisibleClipBounds;
                    if(!(area.Width>0 && area.Height>0)) throw new InvalidDataException("Área inválida no driver.");
                    paper.TrySetResult(area.Size);
                    using(PageData page=next()) {
                        page.Draw(e.Graphics,area.Width,area.Height);
                    }
                    token.ThrowIfCancellationRequested();
                    drawn++;
                    if(drawn==1) firstDraw=clock.Elapsed.TotalSeconds;
                    report(drawn);
                    e.HasMorePages=drawn<total;
                } catch { e.Cancel=true; e.HasMorePages=false; throw; }
            };
            job.EndPrint+=delegate(object sender,PrintEventArgs e) {aborted=e.Cancel;};
            token.ThrowIfCancellationRequested();
            job.Print();
            if(aborted || drawn!=total) throw new OperationCanceledException();
        },token,paper.Task);
        return String.Format("Driver aberto em {0:N1} s  ·  1ª pág. em {1:N1} s  ·  Envio em {2:N1} s",
                             controller.OpenSeconds,firstDraw,clock.Elapsed.TotalSeconds);
    }

    // Synthetic pages only. No print queue or hardware is used by this test.
    static void SelfTest(string path) {
        using(var book=new Book(path)) {
#if TEST_PRINT
            CheckPrintDocument(book);
            CheckMixed();
#endif
            if(book.Count!=6) throw new Exception("bad count");
            foreach(int resolution in new int[]{300,600}) {
                Feed(book,2,6,resolution,delegate(Func<PageData> next) {
                    for(int i=1;i<6;i++) using(PageData page=next())
                    using(var canvas=new Bitmap(200,260))
                    using(var g=Graphics.FromImage(canvas)) {
                        if(page.Index!=i) throw new Exception("bad order");
                        page.Draw(g,200,260);
                        g.Flush();
                        var c=canvas.GetPixel(100,130);
                        if(c.A<245 || (i%2==1 ? c.R<230 || c.B>25 : c.B<230 || c.R>25)) throw new Exception("blank or wrong page "+i);
                    }
                },CancellationToken.None);
            }
            using(var cts=new CancellationTokenSource()) {
                bool cancelled=false;
                try {
                    Feed(book,1,6,300,delegate(Func<PageData> next) {
                        using(next()){cts.Cancel();}
                        using(next()){}
                    },cts.Token);
                } catch(OperationCanceledException){ cancelled=true; }
                if(!cancelled) throw new Exception("cancellation failed");
            }
        }
    }

#if TEST_PRINT
    static void CheckMixed() {
        using(var b=new Book("mixed.pdf")) {
            if(b.Count!=113) throw new Exception("Invalid test PDF");
            var area=Task.FromResult(new SizeF(800,1100));
            var clock=Stopwatch.StartNew();
            double firstMs=0;
            Feed(b,1,b.Count,300,delegate(Func<PageData> next) {
                for(int i=0;i<b.Count;i++) using(var p=next())
                using(var canvas=new Bitmap(120,160))
                using(var g=Graphics.FromImage(canvas)) {
                    p.Draw(g,120,160);
                    g.Flush();
                    if(i==0) firstMs=clock.Elapsed.TotalMilliseconds;
                    var c=canvas.GetPixel(60,80);
                    bool ok=i==112 ? c.B>200 && c.R<40 :
                        i%4==0 ? c.R>75 && c.B>75 && c.G<40 :
                        i%4==1 ? c.G>120 && c.R<100 :
                        i%4==2 ? c.R>210 && c.G>210 && c.B>210 :
                        c.R>210 && c.B<45;
                    if(p.Index!=i || !ok) throw new Exception("Mixed sheet "+i+" "+c);
                }
            },CancellationToken.None,area);
            Console.WriteLine("MIXED PASS 113 pages 300 DPI / {0} workers / first {1:N0} ms / total {2:N2} s / peak process {3} MiB",
                Workers(b,b.Count,300),firstMs,clock.Elapsed.TotalSeconds,Process.GetCurrentProcess().PeakWorkingSet64>>20);
        }
    }
    // Only in the CI probe. Refuse anything other than the built-in file printer.
    static void CheckPrintDocument(Book source) {
        const string selected="Microsoft Print to PDF";
        string output=Path.Combine(Path.GetTempPath(),"pdfcraft-proof-"+Guid.NewGuid().ToString("N")+".pdf");
        try {
            using(var doc=new PrintDocument()) {
                doc.PrinterSettings.PrinterName=selected;
                if(!doc.PrinterSettings.IsValid || doc.PrinterSettings.PrinterName!=selected) {
                    Console.WriteLine("NO VIRTUAL QUEUE - only the in-memory tests can run on this Windows image.");
                    return;
                }
                doc.PrinterSettings.PrintToFile=true;
                doc.PrinterSettings.PrintFileName=output;
                doc.PrintController=new StandardPrintController();
                doc.DocumentName="PdfCraft synthetic proof";
                int progress=0;
                var watch=Stopwatch.StartNew();
                var result=Print(source,doc,1,6,300,watch,delegate(int n){
                    if(n!=++progress) throw new Exception("wrong print order");
                },CancellationToken.None);
                if(progress!=6) throw new Exception("incomplete print");
                Console.WriteLine("VIRTUAL TIMING "+result);
            }
            using(var check=new Book(output)) {
                if(check.Count!=6) throw new Exception("invalid virtual page count");
                for(int i=0;i<6;i++) using(var page=check.Render(i,96,CancellationToken.None))
                using(var image=new Bitmap(200,260))
                using(var g=Graphics.FromImage(image)) {
                    page.Draw(g,200,260);
                    g.Flush();
                    var pixel=image.GetPixel(100,130);
                    if(i%2==1 ? pixel.R<160 || pixel.B>90 : pixel.B<160 || pixel.R>90)
                        throw new Exception("virtual print blank or out of order at "+i);
                }
                Console.WriteLine("VIRTUAL PASS - six pages verified by reopening the result and sampling in order");
            }
        } finally {
            if(File.Exists(output)) File.Delete(output);
        }
    }
#endif

    [STAThread]
    static int Main(string[] args) {
        if(args.Length==2 && args[0]=="--test") {
            try {Task.Run(()=>SelfTest(args[1])).GetAwaiter().GetResult();return 0;}
            catch(Exception ex){Console.Error.WriteLine(ex); return 1;}
        }
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        if(args.Length>1) {MessageBox.Show("Selecione apenas um PDF por vez.",TitleText);return 1;}
        Application.Run(new Direto(args.Length==1?args[0]:null));
        return 0;
    }
}
