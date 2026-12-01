# Optional launch profile. Does not alter Windows or printer configuration.
param([switch]$DriverGray)
$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot 'pdfcraft.exe'
if (!(Test-Path $exe)) { $exe = Join-Path $PSScriptRoot 'target\release\pdfcraft.exe' }
if (!(Test-Path $exe)) { throw 'pdfcraft.exe nao encontrado.' }
$free = [math]::Floor((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1024)
# Reserve 2 GiB for OS/spool; this is a startup estimate, not a hard memory cap.
$env:PDFCRAFT_TURBO_WORK_MB = [string][math]::Min(6144,[math]::Max(256,($free - 2048)))
$env:PDFCRAFT_TURBO_THREADS = '4'
$env:PDFCRAFT_TURBO_DRIVER_GRAY = $(if ($DriverGray) {'1'} else {'0'})
Write-Host "Orcamento estimado: $env:PDFCRAFT_TURBO_WORK_MB MiB; 4 workers; driver grayscale: $env:PDFCRAFT_TURBO_DRIVER_GRAY"
Start-Process -FilePath $exe
