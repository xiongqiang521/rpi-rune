# Fetch the Rune UI framework source used by the M0 desktop build.
#
# Rune is not published on crates.io. M0 uses a sibling checkout at
# ..\rune-local-build because Cargo resolves workspace inheritance from the
# nearest workspace root (a nested checkout would inherit rpi-rune's workspace).
#
# The official GitHub remote is slow from some networks, so this script tries
# the official URL first and falls back to a mirror. Pin/verify the commit in
# CI before release.
$ErrorActionPreference = "Stop"

$repo = Split-Path -Parent $PSScriptRoot
$dest = Join-Path $repo "..\rune-local-build"
$ref = "a32e89e770f8c8b82bc679b4683426a8fd020544"

if (Test-Path (Join-Path $dest "crates\rune\Cargo.toml")) {
    Write-Host "Rune already present at $dest"
    exit 0
}

$urls = @(
    "https://ghfast.top/https://github.com/anomalyco/rune.git",
    "https://github.com/anomalyco/rune.git"
)

foreach ($url in $urls) {
    try {
        Write-Host "Cloning Rune from $url"
        if (Test-Path $dest) { Remove-Item -Recurse -Force $dest }
        git clone --depth 1 $url $dest
        if ($LASTEXITCODE -ne 0) { throw "git clone exited $LASTEXITCODE" }
        Push-Location $dest
        try {
            git fetch --depth 1 origin $ref 2>$null
            if ($LASTEXITCODE -eq 0) {
                git checkout --detach FETCH_HEAD
            } else {
                Write-Warning "Could not fetch pinned Rune commit $ref; using mirror HEAD $(git rev-parse HEAD)"
            }
        }
        finally {
            Pop-Location
        }
        Write-Host "Rune ready at $dest"
        exit 0
    }
    catch {
        Write-Warning $_
    }
}

throw "Unable to fetch Rune. Clone anomalyco/rune to $dest manually."
