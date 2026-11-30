# Local checks for the M0 vertical slice (Windows).
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$sources = @(
    "crates/protocol/src/lib.rs",
    "crates/client/src/lib.rs",
    "crates/client/examples/probe.rs",
    "crates/client/examples/engine_demo.rs",
    "crates/client/examples/m1_demo.rs",
    "apps/host/src/main.rs",
    "apps/host/src/approval.rs",
    "apps/host/src/skill_settings.rs",
    "apps/host/src/files.rs",
    "apps/host/src/skills.rs",
    "apps/host/src/sessions.rs",
    "apps/host/src/state.rs",
    "apps/host/src/store.rs",
    "apps/desktop/src/main.rs"
)

Write-Host "rustfmt..."
foreach ($file in $sources) {
    rustfmt --edition 2021 --check $file
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Write-Host "protocol tests..."
cargo test -p rpi-rune-protocol
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "host + client..."
cargo check -p rpi-rune-host -p rpi-rune-client --all-targets
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "desktop..."
cargo check -p rpi-rune-desktop
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "OK"
