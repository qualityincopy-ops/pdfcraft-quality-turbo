@echo off
setlocal
title Quality in Copy - Diagnostico de impressao
set "QUALITY_DIAG_BAT=%~f0"
powershell.exe -NoLogo -NoProfile -STA -ExecutionPolicy Bypass -Command "$l=[IO.File]::ReadAllLines($env:QUALITY_DIAG_BAT,[Text.Encoding]::UTF8); $i=[Array]::IndexOf($l,'#===QUALITY_POWERSHELL==='); if($i -lt 0){throw 'BAT incompleto'}; & ([scriptblock]::Create(($l[($i+1)..($l.Length-1)] -join [Environment]::NewLine)))"
set "ERR=%ERRORLEVEL%"
if not "%PDFCRAFT_DIAG_SELFTEST%"=="1" pause
exit /b %ERR%
#===QUALITY_POWERSHELL===
# Diagnostic only. Does not change drivers, defaults, jobs or spooler service.
# Files stay local and are not sent anywhere.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms

$stamp = Get-Date -Format yyyyMMdd_HHmmss
$desktop = [Environment]::GetFolderPath('Desktop')
try {
    if (-not $desktop) { throw 'Desktop indisponivel' }
    $root = Join-Path $desktop ("Diagnostico_PdfCraft_" + $stamp)
    New-Item -ItemType Directory -Path $root -Force | Out-Null
} catch {
    $root = Join-Path $env:TEMP ("Diagnostico_PdfCraft_" + $stamp)
    New-Item -ItemType Directory -Path $root -Force | Out-Null
}
$report = Join-Path $root 'Relatorio.txt'
$timeline = Join-Path $root 'Fila_e_tempos.jsonl'
$utf8 = New-Object System.Text.UTF8Encoding($false)
function Log([string]$s) {
    $line = ('[{0:yyyy-MM-dd HH:mm:ss.fff}] {1}' -f (Get-Date),$s)
    [IO.File]::AppendAllText($report,$line+[Environment]::NewLine,$utf8)
    Write-Host $line
}
function Save-Text([string]$name,$data) {
    [IO.File]::WriteAllText((Join-Path $root $name),[string]($data | Out-String -Width 240),$utf8)
}
function Note([string]$section,[scriptblock]$action) {
    try { & $action } catch { Log "$section - indisponivel: $($_.Exception.GetBaseException().Message)" }
}
function Pick-File([string]$title,[string]$filter,[string]$initial='') {
    $dlg = New-Object Windows.Forms.OpenFileDialog
    try {
        $dlg.Title=$title; $dlg.Filter=$filter; $dlg.CheckFileExists=$true
        if ($initial -and (Test-Path -LiteralPath $initial -PathType Container)) { $dlg.InitialDirectory=$initial }
        if ($dlg.ShowDialog() -eq [Windows.Forms.DialogResult]::OK) { return $dlg.FileName }
        return $null
    } finally { $dlg.Dispose() }
}

# Read-only native job information. JOB_INFO_2 carries the actual job DEVMODE.
$native = @'
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Runtime.InteropServices;
public static class QPrintDiag {
    [StructLayout(LayoutKind.Sequential)] struct Job {
        public uint Id;
        public IntPtr Printer, Machine, User, Document, Notify, DataType, Processor, Parameters, Driver, DevMode, StatusString, Security;
        public uint Status, Priority, Position, StartTime, UntilTime, TotalPages, Size;
        public ushort Year, Month, DayOfWeek, Day, Hour, Minute, Second, Milliseconds;
        public uint Time, PagesPrinted;
    }
    public sealed class Entry {
        public uint Id, StatusMask, TotalPages, PagesPrinted, SizeBytes, Position;
        public string Name, Driver, DataType, Processor, StatusText, Color, Duplex;
        public int? DpiX, DpiY, Orientation, PaperCode, Copies, PaperSource;
        public string DevModeFields, SubmittedUtc;
    }
    [DllImport("winspool.drv", EntryPoint="OpenPrinterW", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern bool OpenPrinter(string name, out IntPtr printer, IntPtr defaults);
    [DllImport("winspool.drv", EntryPoint="ClosePrinter", SetLastError=true)]
    static extern bool ClosePrinter(IntPtr printer);
    [DllImport("winspool.drv",EntryPoint="EnumJobsW", SetLastError=true)]
    static extern bool EnumJobs(IntPtr printer, uint first, uint number, uint level, IntPtr data, uint bytes, out uint required, out uint returned);
    static string Str(IntPtr p) { return p == IntPtr.Zero ? null : Marshal.PtrToStringUni(p); }
    static int? Field(IntPtr p, uint fields, uint flag, int offset, int size) {
        return ((fields & flag)!=0 && size>=offset+2) ? (int?)Marshal.ReadInt16(p,offset) : null;
    }
    public static Entry[] Snapshot(string queue) {
        IntPtr handle;
        if (!OpenPrinter(queue,out handle,IntPtr.Zero)) throw new Win32Exception(Marshal.GetLastWin32Error());
        try {
            uint required, returned;
            bool ok=EnumJobs(handle,0,256,2,IntPtr.Zero,0,out required,out returned);
            int error=Marshal.GetLastWin32Error();
            if (required==0) {
                if(!ok && error!=122) throw new Win32Exception(error);
                return new Entry[0];
            }
            for(int attempt=0; attempt<3; attempt++) {
                if(required>32u*1024u*1024u) throw new InvalidOperationException("Fila muito grande para diagnostico.");
                uint capacity=required;
                IntPtr buf=Marshal.AllocHGlobal((int)capacity);
                try {
                    ok=EnumJobs(handle,0,256,2,buf,capacity,out required,out returned);
                    error=Marshal.GetLastWin32Error();
                    if(!ok) { if(error==122) continue; throw new Win32Exception(error); }
                    int stride=Marshal.SizeOf(typeof(Job));
                    if((ulong)returned*(ulong)stride>capacity) throw new InvalidOperationException("JOB_INFO_2 invalido.");
                    var result=new List<Entry>((int)returned);
                    for(int i=0;i<(int)returned;i++) {
                        Job j=(Job)Marshal.PtrToStructure(IntPtr.Add(buf,i*stride),typeof(Job));
                        var e=new Entry {Id=j.Id,Name=Str(j.Document),Driver=Str(j.Driver),DataType=Str(j.DataType),
                            Processor=Str(j.Processor),StatusText=Str(j.StatusString),StatusMask=j.Status,
                            TotalPages=j.TotalPages,PagesPrinted=j.PagesPrinted,SizeBytes=j.Size,Position=j.Position,
                            Color="nao informado",Duplex="nao informado"};
                        try {e.SubmittedUtc=new DateTime(j.Year,j.Month,j.Day,j.Hour,j.Minute,j.Second,j.Milliseconds,DateTimeKind.Utc).ToString("o");} catch {}
                        IntPtr dm=j.DevMode;
                        // DEVMODEW public header only; never read private driver bytes.
                        long pos=dm.ToInt64()-buf.ToInt64();
                        if(dm!=IntPtr.Zero && pos>=0 && pos+76<=capacity) {
                            int size=(ushort)Marshal.ReadInt16(dm,68);
                            if(size>=76 && pos+size<=capacity) {
                                uint f=unchecked((uint)Marshal.ReadInt32(dm,72)); e.DevModeFields="0x"+f.ToString("X8");
                                var c=Field(dm,f,0x800,92,size); if(c.HasValue)e.Color=c==1?"MONOCROMATICO":c==2?"COLORIDO":"valor "+c;
                                var d=Field(dm,f,0x1000,94,size); if(d.HasValue)e.Duplex=d==1?"SIMPLES":d==2?"BORDA LONGA":d==3?"BORDA CURTA":"valor "+d;
                                e.DpiX=Field(dm,f,0x400,90,size); e.DpiY=Field(dm,f,0x2000,96,size);
                                e.Orientation=Field(dm,f,1,76,size); e.PaperCode=Field(dm,f,2,78,size);
                                e.Copies=Field(dm,f,0x100,86,size); e.PaperSource=Field(dm,f,0x200,88,size);
                            }
                        }
                        result.Add(e);
                    }
                    return result.ToArray();
                } finally { Marshal.FreeHGlobal(buf); }
            }
            throw new InvalidOperationException("Fila mudou durante todas as leituras.");
        } finally { ClosePrinter(handle); }
    }
}
'@
$script:nativeOK=$false
Note 'Leitor nativo DEVMODE' { Add-Type -TypeDefinition $native -Language CSharp; $script:nativeOK=$true }

# Windows PDF renderer, sample low-resolution pixels, not original customer content.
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
function Inspect-Pdf([string]$path) {
    Init-PdfReader
    $file=Await-WinRt ([Windows.Storage.StorageFile]::GetFileFromPathAsync($path)) ([Windows.Storage.StorageFile])
    $doc=Await-WinRt ([Windows.Data.Pdf.PdfDocument]::LoadFromFileAsync($file)) ([Windows.Data.Pdf.PdfDocument])
    Log ("Windows.Data.Pdf abriu {0} paginas. Amostra visual de cada pagina, sem salvar imagens." -f $doc.PageCount)
    $rows=New-Object 'System.Collections.Generic.List[object]'
    for($i=0;$i -lt $doc.PageCount;$i++){
        $page=$null; $stream=$null; $net=$null; $bmp=$null
        $timer=[Diagnostics.Stopwatch]::StartNew()
        try {
            $page=$doc.GetPage([uint32]$i)
            $size=$page.Size
            if ($size.Width -le 0 -or $size.Height -le 0) { throw 'Tamanho invalido' }
            $scale=240.0/[Math]::Max($size.Width,$size.Height)
            $opts=[Windows.Data.Pdf.PdfPageRenderOptions]::new()
            $opts.DestinationWidth=[uint32][Math]::Max(1,[Math]::Round($size.Width*$scale))
            $opts.DestinationHeight=[uint32][Math]::Max(1,[Math]::Round($size.Height*$scale))
            $opts.IsIgnoringHighContrast=$true
            $stream=[Windows.Storage.Streams.InMemoryRandomAccessStream]::new()
            Await-WinRt ($page.RenderToStreamAsync($stream,$opts)) | Out-Null
            $stream.Seek(0)
            $net=[System.IO.WindowsRuntimeStreamExtensions]::AsStream($stream)
            $bmp=[System.Drawing.Bitmap]::new($net)
            $ink=0; $color=0; $total=0
            for($y=0;$y -lt $bmp.Height;$y+=2) {
                for($x=0;$x -lt $bmp.Width;$x+=2) {
                    $p=$bmp.GetPixel($x,$y)
                    # Composite transparent pixels over white before classification.
                    $r=255-((255-[int]$p.R)*[int]$p.A/255)
                    $g=255-((255-[int]$p.G)*[int]$p.A/255)
                    $b=255-((255-[int]$p.B)*[int]$p.A/255)
                    $min=[Math]::Min($r,[Math]::Min($g,$b))
                    $max=[Math]::Max($r,[Math]::Max($g,$b))
                    if($min -lt 245){$ink++}
                    if(($max-$min) -gt 18){$color++}
                    $total++
                }
            }
            $kind=if($color -gt 0){'COR DETECTADA'}elseif($ink -gt 0){'CINZA/PRETO DETECTADO'}else{'POSSIVEL PAGINA VAZIA'}
            $rows.Add([pscustomobject]@{Pagina=$i+1; Largura_pt=[Math]::Round($size.Width*0.75,2);Altura_pt=[Math]::Round($size.Height*0.75,2);
                Amostra=$total;PixelsComTinta=$ink;PixelsComCor=$color;Resultado=$kind;Ms=$timer.ElapsedMilliseconds;Erro=''})
        } catch {
            $rows.Add([pscustomobject]@{Pagina=$i+1;Largura_pt='';Altura_pt='';Amostra=0;PixelsComTinta=0;PixelsComCor=0;Resultado='ERRO';Ms=$timer.ElapsedMilliseconds;Erro=$_.Exception.GetBaseException().Message})
        } finally {
            if($bmp){$bmp.Dispose()};if($net){$net.Dispose()};if($stream){try{$stream.Dispose()}catch{}};if($page){try{$page.Dispose()}catch{}}
        }
        if (($i+1)%10 -eq 0 -or $i+1 -eq $doc.PageCount){Write-Host ("PDF: {0}/{1} paginas" -f ($i+1),$doc.PageCount)}
    }
    $rows | Export-Csv -LiteralPath (Join-Path $root 'PDF_paginas.csv') -NoTypeInformation -Encoding UTF8
    $summary=$rows|Group-Object Resultado|Select-Object Name,Count
    Save-Text 'PDF_resumo.txt' $summary
    Log (($summary|ForEach-Object{"$($_.Name)=$($_.Count)"}) -join '; ')
    return ,$rows.ToArray()
}

# Non-interactive smoke test (only for development CI). No print job is submitted.
if ($env:PDFCRAFT_DIAG_SELFTEST -eq '1') {
    if(-not $script:nativeOK){Get-Content -LiteralPath $report;throw 'PInvoke compile failure'}
    if($env:PDFCRAFT_DIAG_PDF) {
        $r=Inspect-Pdf $env:PDFCRAFT_DIAG_PDF
        if($r.Count -ne 3 -or $r[0].Resultado -ne 'COR DETECTADA' -or $r[1].Resultado -ne 'CINZA/PRETO DETECTADO' -or $r[2].Resultado -ne 'POSSIVEL PAGINA VAZIA') {
            throw ('PDF selftest: '+($r|ConvertTo-Json -Depth 4 -Compress))
        }
    }
    $installed=@([System.Drawing.Printing.PrinterSettings]::InstalledPrinters)
    if($installed.Count -gt 0){$null=[QPrintDiag]::Snapshot($installed[0])}
    Write-Host 'PASS: native job reader compiled, PDF inspection and queue query.'
    exit 0
}

Log 'DIAGNOSTICO QUALITY IN COPY - PDFCRAFT / IMPRESSAO V1'
Log 'Nenhuma impressao automatica. Nenhuma mudanca em driver, fila ou servico.'
Log 'Arquivos ficam no computador. O relatorio pode conter nomes de documentos, filas e caminhos.'
$begin=Get-Date
Note 'Sistema' {
    $os=Get-CimInstance Win32_OperatingSystem
    $cpu=Get-CimInstance Win32_Processor
    Save-Text 'Sistema.txt' @($os|Select-Object Caption,Version,BuildNumber,OSArchitecture,TotalVisibleMemorySize,FreePhysicalMemory,LastBootUpTime|Format-List;
       $cpu|Select-Object Name,NumberOfCores,NumberOfLogicalProcessors,MaxClockSpeed|Format-List;
       Get-CimInstance Win32_VideoController|Select-Object Name,DriverVersion,AdapterRAM|Format-List;
       Get-Service Spooler|Select-Object Name,Status,StartType|Format-List)
}
$pdf=Pick-File 'Selecione o PDF que apresenta o problema' 'Documentos PDF (*.pdf)|*.pdf'
if (-not $pdf) { Log 'Cancelado: nenhum PDF selecionado.'; exit 1 }
Note 'PDF arquivo' {
    $f=Get-Item -LiteralPath $pdf
    Save-Text 'PDF_arquivo.txt' @($f|Select-Object Name,FullName,Length,LastWriteTime|Format-List;Get-FileHash -LiteralPath $pdf -Algorithm SHA256|Format-List)
    Log ("PDF selecionado: {0}, {1:N1} MB" -f $f.Name,($f.Length/1MB))
}
$script:pdfRows=@()
Note 'PDF visual' {$script:pdfRows=Inspect-Pdf $pdf}
# Optional existing PDF parser, no download.
Note 'pdfinfo' {
    $info=Get-Command pdfinfo.exe -ErrorAction SilentlyContinue
    if($info){ & $info.Source $pdf 2>&1 | Out-File (Join-Path $root 'PDF_pdfinfo.txt') -Encoding UTF8 }
}
$queues=@([System.Drawing.Printing.PrinterSettings]::InstalledPrinters)
if(-not $queues.Count){Log 'Nenhuma impressora instalada foi localizada.'; exit 1}
Write-Host ''
for($i=0;$i -lt $queues.Count;$i++){Write-Host ("{0,3}  {1}" -f ($i+1),$queues[$i])}
$def=0
for($i=0;$i -lt $queues.Count;$i++){if($queues[$i] -match '558e'){$def=$i+1;break}}
do { $choice=Read-Host "Numero da impressora com problema (Enter = $def)"
    if(-not $choice){$choice="$def"}
    $index=0; $valid=[int]::TryParse($choice,[ref]$index) -and $index -ge 1 -and $index -le $queues.Count
} until($valid)
$queue=$queues[$index-1]
Log "Fila monitorada: $queue"
Save-Text 'Impressoras_instaladas.txt' $queues
$script:colorDefault=$null; $script:supports=$null
Note 'Configuracao da fila' {
    $q=Get-Printer -Name $queue | Where-Object Name -eq $queue | Select-Object -First 1
    Save-Text 'Fila_driver.txt' ($q|Select-Object Name,DriverName,PortName,PrinterStatus,Type,PrintProcessor,RenderingMode,Shared,KeepPrintedJobs|Format-List)
    $cfg=Get-PrintConfiguration -PrinterName $queue
    $script:colorDefault=$cfg.Color
    Save-Text 'Fila_configuracao.txt' ($cfg|Select-Object PrinterName,Color,Collate,DuplexingMode,PaperSize,NUp|Format-List)
    if($q.DriverName){
        $driver=Get-PrinterDriver -Name $q.DriverName | Where-Object Name -eq $q.DriverName | Select-Object -First 1
        Save-Text 'Driver.txt' ($driver|Select-Object Name,Manufacturer,MajorVersion,DriverVersion,InfPath,DriverPath,ConfigFile,DataFile,PrinterEnvironment|Format-List)
    }
    if($q.PortName){
        $port=Get-PrinterPort -Name $q.PortName | Where-Object Name -eq $q.PortName | Select-Object -First 1
        Save-Text 'Porta.txt' ($port|Select-Object Name,PrinterHostAddress,PortNumber,Protocol,Description|Format-List)
    }
}
Note 'Capacidades do driver' {
    $ps=New-Object System.Drawing.Printing.PrinterSettings
    $ps.PrinterName=$queue
    $script:supports=$ps.SupportsColor
    Save-Text 'Capacidades.txt' @($ps|Select-Object PrinterName,IsValid,SupportsColor,CanDuplex,Copies,Collate,Duplex|Format-List;
        $ps.DefaultPageSettings|Select-Object Color,Landscape,PaperSize,PaperSource,PrinterResolution,PrintableArea|Format-List)
    Log "Suporte cor reportado: $($ps.SupportsColor); padrao do driver Color=$($ps.DefaultPageSettings.Color)"
}
# Enable diagnostic event channel only with explicit consent, no changes to printer settings.
$channel='Microsoft-Windows-PrintService/Operational'
$script:restoreLog=$false
Note 'Canal de eventos' {
    $logConfig=Get-WinEvent -ListLog $channel
    if(-not $logConfig.IsEnabled) {
        Log 'Log operacional esta desativado. Sem ele trabalhos muito rapidos podem escapar da captura.'
        $yes=Read-Host 'Ativar SOMENTE durante o teste (administrador), depois restaurar? [S/N]'
        if($yes -match '^(s|sim)$') {
            & wevtutil.exe sl $channel /e:true
            if($LASTEXITCODE -eq 0){$script:restoreLog=$true; Log 'Canal de eventos ativado temporariamente.'}
            else{Log 'Sem permissao para ativar o canal. Monitoramento continua.'}
        }
    }else{Log 'Canal operacional ja esta ativo.'}
}
$target='';$script:launched=$null;$unique=@{};$seenColors=@{};$testStart=Get-Date;$testResult='nao informado'
try {
    Write-Host ''
    Write-Host 'Selecione o executavel real do PdfCraft (target\release\pdfcraft.exe), ou cancele para monitorar o programa aberto.'
    $initial=''
    $running=Get-Process -Name pdfcraft -ErrorAction SilentlyContinue | Select-Object -First 1
    if($running){try{$initial=Split-Path -Parent $running.Path; $f=Get-Item -LiteralPath $running.Path; Save-Text 'PdfCraft_em_execucao.txt' @($f|Select-Object Name,FullName,Length,LastWriteTime|Format-List;$f.VersionInfo|Format-List FileVersion,ProductVersion,ProductName;Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256|Format-List)}catch{Log "Executavel em uso: $($_.Exception.Message)"}}
    $target=Pick-File 'Executavel do PdfCraft para diagnostico (opcional)' 'Executavel (*.exe)|*.exe' $initial
    if($target) {
        Note 'Executavel' {
            $f=Get-Item -LiteralPath $target
            Save-Text 'PdfCraft_executavel.txt' @($f|Select-Object Name,FullName,Length,LastWriteTime|Format-List;$f.VersionInfo|Format-List FileVersion,ProductVersion,ProductName;Get-FileHash -LiteralPath $target -Algorithm SHA256|Format-List)
        }
    }
    Log 'A captura comeca agora. Imprima manualmente a pagina que falha. Escolha exatamente a fila informada.'
    Log 'Depois de sair o papel, volte a esta janela e pressione ENTER. Limite de 15 minutos.'
    $testStart=Get-Date
    if($target){
        Note 'Abrir programa instrumentado' {
            $env:RUST_LOG='info';$env:RUST_BACKTRACE='1'
            Log "Perfil neste processo, sem alterar memoria ou threads: WORK_MB=$env:PDFCRAFT_TURBO_WORK_MB; THREADS=$env:PDFCRAFT_TURBO_THREADS; RUST_LOG=info"
            $script:launched=Start-Process -FilePath $target -ArgumentList ('"{0}"' -f $pdf) -WorkingDirectory (Split-Path -Parent $target) -RedirectStandardOutput (Join-Path $root 'PdfCraft_stdout.txt') -RedirectStandardError (Join-Path $root 'PdfCraft_stderr.txt') -PassThru
            Log "Processo iniciado PID=$($script:launched.Id)"
        }
    }else{Log 'Abra o PDF no PdfCraft existente. O monitor continua sem reiniciar o programa.'}
    $watch=[Diagnostics.Stopwatch]::StartNew()
    $lastProgress=-10;$lastProc=-10;$lastFile=-10;$lastNativeError='';$prior=@{};$seenSpool=@{}
    while($watch.Elapsed.TotalMinutes -lt 15) {
        $now=Get-Date;$ms=$watch.ElapsedMilliseconds
        try {
            if($script:nativeOK){$jobs=@([QPrintDiag]::Snapshot($queue))}
            else{$jobs=@(Get-PrintJob -PrinterName $queue | Select-Object @{n='Id';e={$_.Id}},@{n='Name';e={$_.DocumentName}},JobStatus,TotalPages,PagesPrinted,Size)}
            $current=@{}
            foreach($j in $jobs) {
                $key=[string]$j.Id; $current[$key]=$true
                $json=$j|ConvertTo-Json -Compress -Depth 4
                if(-not $unique.ContainsKey($key)){
                    $unique[$key]=$ms;Log "Trabalho visto ID=$key em $ms ms; documento=$($j.Name); datatype=$($j.DataType); cor=$($j.Color)"
                }
                if($j.PSObject.Properties['Color']){$seenColors[$key]=$j.Color}
                if(-not $prior.ContainsKey($key) -or $prior[$key] -ne $json) {
                    [IO.File]::AppendAllText($timeline,(([pscustomobject]@{Hora=$now.ToString('o');Ms=$ms;Tipo='JOB';Dados=$j}|ConvertTo-Json -Depth 5 -Compress)+[Environment]::NewLine),$utf8)
                    $prior[$key]=$json
                }
            }
            foreach($key in @($prior.Keys)){
                if(-not $current.ContainsKey($key)){
                    [IO.File]::AppendAllText($timeline,(([pscustomobject]@{Hora=$now.ToString('o');Ms=$ms;Tipo='SAIU_DA_FILA';Id=$key}|ConvertTo-Json -Compress)+[Environment]::NewLine),$utf8)
                    $prior.Remove($key)
                    Log "Trabalho ID=$key saiu da fila (nao comprova impressao fisica)."
                }
            }
        }catch{
            $msg=$_.Exception.GetBaseException().Message
            if($lastNativeError -ne $msg){Log "Leitura fila: $msg";$lastNativeError=$msg}
        }
        if($ms-$lastProc -ge 1000){
            $lastProc=$ms
            try{
                $proc=@(Get-Process -Name pdfcraft,PdfCraft-Turbo,spoolsv,PrintIsolationHost,splwow64 -ErrorAction SilentlyContinue|Select-Object Id,ProcessName,CPU,WorkingSet64,PrivateMemorySize64,HandleCount,Responding)
                $row=[pscustomobject]@{Hora=$now.ToString('o');Ms=$ms;Tipo='PROCESSOS';Dados=$proc}
                [IO.File]::AppendAllText($timeline,(($row|ConvertTo-Json -Depth 4 -Compress)+[Environment]::NewLine),$utf8)
            }catch{}
        }
        if($ms-$lastFile -ge 2000){
            $lastFile=$ms
            try{
                # Only filename, size and time; never copy SHD/SPL document data.
                $files=Get-ChildItem -LiteralPath (Join-Path $env:windir 'System32\spool\PRINTERS') -File -ErrorAction Stop | Where-Object {$_.LastWriteTime -ge $testStart -and $_.Extension -in '.spl','.shd'}
                foreach($f in $files){
                    $v="$($f.Length)|$($f.LastWriteTime.Ticks)"
                    if($seenSpool[$f.Name] -ne $v){
                        $seenSpool[$f.Name]=$v
                        $row=[pscustomobject]@{Hora=$now.ToString('o');Ms=$ms;Tipo='SPOOL_ARQUIVO';Nome=$f.Name;Bytes=$f.Length}
                        [IO.File]::AppendAllText($timeline,(($row|ConvertTo-Json -Compress)+[Environment]::NewLine),$utf8)
                    }
                }
            }catch{if($lastFile -lt 3000){Log 'Pasta do spool sem acesso (normal sem administrador).'}}
        }
        try{if([Console]::KeyAvailable -and [Console]::ReadKey($true).Key -eq [ConsoleKey]::Enter){break}}catch{}
        if($ms-$lastProgress -ge 10000){$lastProgress=$ms;Write-Host ("Monitorando: {0}s. ENTER para finalizar." -f [int]$watch.Elapsed.TotalSeconds)}
        Start-Sleep -Milliseconds 400
    }
    Log "Captura terminada. Trabalhos distintos vistos=$($unique.Count)."
    $testResult=Read-Host 'Resultado no papel (1=tudo branco, 2=algumas folhas brancas, 3=preto/branco no lugar de cor, 4=correto, 5=erro/nao saiu)'
    $problemPages=Read-Host 'Paginas afetadas (ex.: 1-3, todas); Enter se nao souber'
    $adobe=Read-Host 'Mesmo PDF e mesma fila no Adobe (1=correto, 2=mesmo defeito, 3=nao testado)'
    Log "Papel resposta=$testResult; paginas=$problemPages; Adobe=$adobe"
} finally {
    foreach($eventLog in @('Microsoft-Windows-PrintService/Operational','Microsoft-Windows-PrintService/Admin','Application','System')) {
        Note "Eventos $eventLog" {
            $ev=@(Get-WinEvent -FilterHashtable @{LogName=$eventLog;StartTime=$testStart.AddSeconds(-3)} -MaxEvents 1000 -ErrorAction SilentlyContinue)
            if($eventLog -in 'Application','System') {
                $ev=@($ev | Where-Object {$_.ProviderName -match 'Print|Spool' -or ($_.Message -and $_.Message -match 'pdfcraft|spoolsv|PrintIsolationHost')})
            }else{
                $ev=@($ev|Where-Object {$_.Message -and ($_.Message.IndexOf($queue,[StringComparison]::OrdinalIgnoreCase) -ge 0 -or $_.Level -in 1,2,3)})
            }
            $filename=($eventLog -replace '[/\\]','_')+'.txt'
            Save-Text $filename ($ev|Select-Object TimeCreated,Id,LevelDisplayName,ProviderName,Message|Format-List)
        }
    }
    if($script:restoreLog){& wevtutil.exe sl $channel /e:false;Log "Restauracao canal operacional: codigo $LASTEXITCODE"}
}

# Locate app-owned recent logs, limited to known PdfCraft data folders.
Note 'Logs do PdfCraft' {
    $dirs=@()
    foreach($base in @($env:LOCALAPPDATA,$env:APPDATA)) {
        if($base){
            foreach($rel in @('pdfcraft\logs','PdfCraft\logs','storytold\pdfcraft\logs','Storytold\PdfCraft\logs')){
                $dirs+=Join-Path $base $rel
            }
        }
    }
    if($target){$dirs+=Join-Path (Split-Path $target -Parent) 'logs'}
    $found=@($dirs|Select-Object -Unique|Where-Object{Test-Path -LiteralPath $_ -PathType Container}|ForEach-Object{Get-ChildItem -LiteralPath $_ -File -ErrorAction SilentlyContinue}|Where-Object{$_.LastWriteTime -ge $begin.AddMinutes(-1)}|Sort-Object LastWriteTime -Descending|Select-Object -First 8)
    $n=0
    foreach($f in $found){$n++;Save-Text ("PdfCraft_log_$n.txt") (Get-Content -LiteralPath $f.FullName -Tail 1500 -ErrorAction SilentlyContinue)}
    Log "Logs recentes localizados=$($found.Count)."
}
Note 'Processos finais' {
    Save-Text 'Processos_finais.txt' (Get-Process -Name pdfcraft,PdfCraft-Turbo,spoolsv,PrintIsolationHost,splwow64 -ErrorAction SilentlyContinue|Select-Object Id,ProcessName,Path,CPU,WorkingSet64,PrivateMemorySize64,Responding|Format-List)
}
Log 'CONCLUSAO PRELIMINAR (hipoteses; depende do papel e do mesmo trabalho na fila)'
if($script:supports -eq $false){Log 'Driver informa impressora sem suporte a cor. Cor em papel nao e possivel nesse equipamento/fila.'}
if($script:colorDefault -eq $false){Log 'Padrao da fila configurado para monocromatico. Verifique a cor no DEVMODE do trabalho, que pode sobrescrever o padrao.'}
if($script:pdfRows.Count){
    if(@($script:pdfRows|Where-Object Resultado -eq 'COR DETECTADA').Count -eq 0){Log 'A amostra do PDF nao encontrou cor. Isso nao exclui detalhes de cor pequenos.'}
    if(@($script:pdfRows|Where-Object Resultado -eq 'POSSIVEL PAGINA VAZIA').Count){Log 'Ha paginas sem tinta na amostra do leitor Windows. Veja numeros em PDF_paginas.csv; detalhes finos podem escapar.'}
}
if($seenColors.Count){Log ('DEVMODE dos trabalhos capturados: '+(($seenColors.GetEnumerator()|ForEach-Object{"ID $($_.Key)=$($_.Value)"}) -join '; '))}
else{Log 'Nenhum DEVMODE real capturado: o trabalho pode ter sido muito rapido, remoto, ou sem permissao.'}
if($testResult -in '1','2' -and $adobe -eq '1'){Log 'Adobe correto e PdfCraft em branco na mesma fila: investigue renderizador/transformacao e envio do PdfCraft, alem da interacao com o driver.'}
if($testResult -eq '3' -and $script:supports -eq $true){Log 'Impressora suporta cor e papel saiu PB: compare amostra do PDF, DEVMODE do trabalho e configuracao do driver.'}
Log 'Fila aceitou/saiu != imagem correta no papel. Os dados de tempo contam a partir do inicio da captura, nao do clique exato.'
$zip=$root+'.zip'
try{
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive=[IO.Compression.ZipFile]::Open($zip,[IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach($item in Get-ChildItem -LiteralPath $root -File) {
            $inStream=$null; $outStream=$null
            try {
                $inStream=[IO.File]::Open($item.FullName,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::ReadWrite)
                $e=$archive.CreateEntry($item.Name,[IO.Compression.CompressionLevel]::Optimal)
                $outStream=$e.Open()
                $remaining=$inStream.Length
                $buffer=New-Object byte[] 65536
                while($remaining -gt 0) {
                    $n=$inStream.Read($buffer,0,[int][Math]::Min($buffer.Length,$remaining))
                    if($n -le 0){break};$outStream.Write($buffer,0,$n);$remaining-=$n
                }
            }catch{Write-Warning "Nao foi possivel adicionar $($item.Name): $_"}
            finally{if($outStream){$outStream.Dispose()};if($inStream){$inStream.Dispose()}}
        }
    } finally {$archive.Dispose()}
    Write-Host ''
    Write-Host "PRONTO. Envie este ZIP no chat: $zip" -ForegroundColor Green
    Start-Process explorer.exe -ArgumentList ('/select,"{0}"' -f $zip)
}catch{Log "ZIP indisponivel: envie a pasta $root"}
