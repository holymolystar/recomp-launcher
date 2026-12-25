# Builds installer\Output\Cove-Setup-<version>.exe with Inno Setup 6.
# Copies only what the launcher needs into installer\stage first (an allow list, so your settings.json with its
# GitHub token, cache, play time, ROM paths, logs, backups and dumps never end up in the installer).
# Builds Cove.exe first (Rust: https://rustup.rs), and puts a copy next to games.json.
# Usage:  powershell -ExecutionPolicy Bypass -File installer\build-installer.ps1 [-Version 1.2.0] [-UpdaterDir <path>]
param(
    [string]$Version = '',                          # default: the version in rust\Cargo.toml
    [string]$UpdaterDir = 'C:\Games\TOTK Updater'   # where update-worker.ps1 (TotK updates) is copied from
)
$ErrorActionPreference = 'Stop'
$here  = Split-Path -Parent $MyInvocation.MyCommand.Path
$root  = Split-Path -Parent $here
$stage = Join-Path $here 'stage'

$iscc = @(
    (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'),
    (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'),
    (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe')
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { $c = Get-Command ISCC.exe -ErrorAction SilentlyContinue; if ($c) { $iscc = $c.Source } }
if (-not $iscc) { throw 'Inno Setup 6 is not installed. Install it with:  winget install JRSoftware.InnoSetup' }

# ---- Cove.exe ----
$cargoVersion = [regex]::Match((Get-Content (Join-Path $root 'rust\Cargo.toml') -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value
if (-not $Version) { $Version = $cargoVersion }
if ($Version -ne $cargoVersion) { throw "rust\Cargo.toml says $cargoVersion, not ${Version}: Cove would not know its own version" }
$cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
if (-not (Test-Path $cargo)) { $cargo = 'cargo' }
# your own folders don't go into the exe (Rust writes source paths into it for its crash reports)
$flags = "target.x86_64-pc-windows-msvc.rustflags=['--remap-path-prefix=$env:USERPROFILE=~','--remap-path-prefix=$root=cove']"
Push-Location (Join-Path $root 'rust')
try { & $cargo build --release --config $flags; if ($LASTEXITCODE) { throw "cargo build failed ($LASTEXITCODE)" } } finally { Pop-Location }
Copy-Item (Join-Path $root 'rust\target\release\cove.exe') (Join-Path $root 'Cove.exe') -Force

# ---- stage ----
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory $stage | Out-Null
$files = 'Cove.exe', 'games.json', 'logo.png',
         'recomp-worker.ps1', 'nsp-worker.ps1', 'playtime-worker.ps1', 'uninstall-worker.ps1'
foreach ($f in $files) {
    $p = Join-Path $root $f
    if (-not (Test-Path $p)) { throw "Missing: $p" }
    Copy-Item $p $stage
}
# the friends server's address, when one is set: friends who install this build are connected to it
$fs = Join-Path $root 'friends-server.txt'
if (Test-Path $fs) { Copy-Item $fs $stage }
# icons\ (your own game artwork) is not shipped: the launcher draws its own tiles, and players can add pictures there
foreach ($d in 'tools') {
    Copy-Item (Join-Path $root $d) (Join-Path $stage $d) -Recurse
}
# DolphinTool is downloaded by the launcher itself when it's needed (disc.rs): never shipped
$dt = Join-Path $stage 'tools\dolphin'
if (Test-Path $dt) { Remove-Item $dt -Recurse -Force }
$mp = Join-Path $stage 'tools\mpv'   # the TV app's player, downloaded when it's needed (mpv.rs)
if (Test-Path $mp) { Remove-Item $mp -Recurse -Force }
$worker = Join-Path $UpdaterDir 'update-worker.ps1'
if (-not (Test-Path $worker)) { throw "Missing the TotK Updater's worker: $worker (pass -UpdaterDir)" }
New-Item -ItemType Directory (Join-Path $stage 'totk-updater') | Out-Null
Copy-Item $worker (Join-Path $stage 'totk-updater')

# Last check: nothing personal slipped in
$bad = Get-ChildItem $stage -Recurse -File | Where-Object {
    $_.Name -in 'settings.json', 'cache.json', 'playtime.json', 'roms.json', 'tv.json', 'tv-prefs.json', 'tv-player.json', 'tv-safe.json', 'prod.keys', 'title.keys' -or
    $_.FullName -match '\\(logs|backups|dumps)\\' -or
    (($_.Extension -in '.json', '.ps1', '.ini', '.txt') -and (Select-String -Path $_.FullName -Pattern 'github_pat_|ghp_' -Quiet))
}
if ($bad) { throw "Refusing to build, personal files staged: $($bad.FullName -join ', ')" }

# ... nor your Windows user folder, in the program itself
if ([Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes((Join-Path $stage 'Cove.exe'))).IndexOf($env:USERPROFILE, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "Cove.exe has your user folder's path in it" }

# ---- compile ----
& $iscc /Q "/DMyAppVersion=$Version" (Join-Path $here 'Cove.iss')
if ($LASTEXITCODE) { throw "ISCC failed ($LASTEXITCODE)" }
Get-ChildItem (Join-Path $here 'Output') -Filter "Cove-Setup-$Version.exe" | ForEach-Object {
    # the same installer under the old name too: Recomp Launcher 2.5 looks for that name when it updates itself
    Copy-Item $_.FullName (Join-Path $_.DirectoryName "RecompLauncher-Setup-$Version.exe") -Force
    "Built: $($_.FullName) (and RecompLauncher-Setup-$Version.exe for 2.5's updater)"
}
