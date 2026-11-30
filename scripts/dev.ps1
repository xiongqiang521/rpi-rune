# Build and run the M0 vertical slice on Windows.
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

Write-Host "Building host..."
cargo build -p rpi-rune-host
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$hostExe = Join-Path $root "target\debug\rpi-rune-host.exe"
Write-Host "Starting $hostExe"
$host = Start-Process -FilePath $hostExe -PassThru
try {
    Write-Host "Starting desktop (Ctrl+C to stop)..."
    cargo run -p rpi-rune-desktop
}
finally {
    if ($host -and -not $host.HasExited) {
        Stop-Process -Id $host.Id -Force -ErrorAction SilentlyContinue
    }
}
