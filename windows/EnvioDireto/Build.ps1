$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
python prova.py
if ($LASTEXITCODE -ne 0) {throw 'Test document failed'}
dotnet build Direto.csproj -p:DefineConstants=TEST_PRINT -p:OutputType=Exe -p:PublishSingleFile=false -c Release -o probe
if ($LASTEXITCODE -ne 0) { throw 'Test build failed' }
.\probe\PdfCraft-Direto.exe --test .\prova.pdf
if ($LASTEXITCODE -ne 0) { throw 'Print path test failed' }
dotnet publish Direto.csproj -c Release -o out
if ($LASTEXITCODE -ne 0) { throw 'SDK build failed' }
Copy-Item out/PdfCraft-Direto.exe .
$check = Start-Process -FilePath .\PdfCraft-Direto.exe -ArgumentList @('--test','prova.pdf') -PassThru -Wait
if ($check.ExitCode -ne 0) { throw "Packaged EXE test failed ($($check.ExitCode))" }
Write-Host 'PASS - range, order, orientation, pixel colors, 300/600 DPI and cancellation'
Get-FileHash .\PdfCraft-Direto.exe -Algorithm SHA256 | Format-List
