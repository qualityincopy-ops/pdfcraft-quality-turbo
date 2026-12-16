@echo off
setlocal
pushd "%~dp0" || exit /b 1
powershell.exe -NoProfile -NonInteractive -Command "$ErrorActionPreference='Stop'; $f=[math]::Floor((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1024); $env:PDFCRAFT_TURBO_WORK_MB=[string][math]::Min(8192,[math]::Max(256,$f-2048)); $env:PDFCRAFT_TURBO_THREADS='4'; Start-Process -FilePath (Join-Path (Get-Location) 'pdfcraft.exe')"
if errorlevel 1 pause
popd
