$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$refs = "${env:ProgramFiles(x86)}\Reference Assemblies\Microsoft\Framework\.NETFramework\v4.8"
$refRoot = "${env:ProgramFiles(x86)}\Windows Kits\10\References"
$sdk = Get-ChildItem $refRoot -Directory | Where-Object {Test-Path (Join-Path $_.FullName 'Windows.Foundation.UniversalApiContract')} | Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1
$roslyn = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -find 'MSBuild\Current\Bin\Roslyn\csc.exe' | Select-Object -First 1
if (!$roslyn -or !$sdk) { throw 'Windows SDK and Visual Studio are required to build.' }
$rt = Get-ChildItem "$env:windir\Microsoft.NET\assembly\GAC_MSIL\System.Runtime.WindowsRuntime\*\System.Runtime.WindowsRuntime.dll" | Select-Object -First 1
if (!$rt) { throw 'Windows Runtime reference missing' }
$common = @('/nologo','/noconfig','/nostdlib+','/platform:x64','/codepage:65001','/optimize+','/deterministic+','/langversion:7.3',"/r:$($rt.FullName)")
$union = "${env:ProgramFiles(x86)}\Windows Kits\10\UnionMetadata\$($sdk.Name)\Windows.winmd"
if (Test-Path $union) { $common += "/r:$union" }
foreach ($contract in @('Windows.Foundation.FoundationContract','Windows.Foundation.UniversalApiContract')) {
    $metadata = Get-ChildItem "$($sdk.FullName)\$contract\*\$contract.winmd" | Sort-Object { [version]$_.Directory.Name } -Descending | Select-Object -First 1
    if (!$metadata) {throw "Missing SDK contract $contract"}
    $common += "/r:$($metadata.FullName)"
}
foreach ($dll in @('mscorlib','System','System.Core','System.Drawing','System.Windows.Forms')) {$common += "/r:$refs\$dll.dll"}
foreach ($dll in @('System.Runtime','System.Runtime.InteropServices.WindowsRuntime','System.Threading.Tasks','System.IO','System.Collections','System.Runtime.InteropServices')) { if (Test-Path "$refs\Facades\$dll.dll") { $common += "/r:$refs\Facades\$dll.dll" } }
python prova.py
if ($LASTEXITCODE -ne 0) {throw 'Test document failed'}
& $roslyn @common /target:exe /out:Probe.exe Direto.cs
if ($LASTEXITCODE -eq 0) {
    .\Probe.exe --test .\prova.pdf
    if ($LASTEXITCODE -ne 0) {throw 'Render test failed'}
    & $roslyn @common /target:winexe /out:PdfCraft-Direto.exe Direto.cs
    if ($LASTEXITCODE -ne 0) {throw 'Build failed'}
} else {
    Write-Host 'Using the .NET desktop SDK with projected Windows APIs'
    dotnet publish Direto.csproj -c Release -o out
    if ($LASTEXITCODE -ne 0) { throw 'SDK build failed' }
    Copy-Item out/PdfCraft-Direto.exe .
}
$check = Start-Process -FilePath .\PdfCraft-Direto.exe -ArgumentList @('--test','prova.pdf') -PassThru -Wait
if ($check.ExitCode -ne 0) { throw "Packaged EXE test failed ($($check.ExitCode))" }
Write-Host 'PASS - range, order, orientation, pixel colors, 300/600 DPI and cancellation'
Get-FileHash .\PdfCraft-Direto.exe -Algorithm SHA256 | Format-List
