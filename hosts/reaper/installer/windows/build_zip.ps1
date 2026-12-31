# Builds Ravel's package for REAPER on Windows: installer\out\Ravel-REAPER-<version>-Windows.zip. Its folder holds
# Install.cmd (runs install.ps1, no administrator needed), the score view built (dist\UserPlugins), the action and
# startup block (scripts), the fonts and the toolbar button's setup. Not signed.
#   build_zip.ps1 [-NoBuild]     -NoBuild: the score view already in dist\UserPlugins, as it is
# The version is the workspace's (Cargo.toml, at the repository's root). Needs Rust (x86_64-pc-windows-msvc) and Visual Studio's C++ build tools.
param([switch]$NoBuild)
$ErrorActionPreference = 'Stop'
$reaper = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$repo = (Resolve-Path (Join-Path $reaper '..\..')).Path
$view = Join-Path $reaper 'score_view'
$dll = Join-Path $reaper 'dist\UserPlugins\reaper_score_view.dll'
$version = [regex]::Match([IO.File]::ReadAllText((Join-Path $repo 'Cargo.toml')), '(?ms)^\[workspace\.package\].*?^version = "(.*?)"').Groups[1].Value

if (-not $NoBuild) {
    # from its folder, under the repository's .cargo\config.toml (the C runtime linked in); the builder's own folders kept out of
    # the DLL (panic messages name source files), added to that file's flags
    $remap = "target.x86_64-pc-windows-msvc.rustflags=['--remap-path-prefix=$env:USERPROFILE=/build', '--remap-path-prefix=$repo=/ravel']"
    Push-Location $view
    try { cargo build --release --locked --config $remap } finally { Pop-Location }
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
    New-Item -ItemType Directory -Force (Split-Path $dll) | Out-Null
    Copy-Item (Join-Path $repo 'target\release\reaper_score_view.dll') $dll -Force
}
if (-not (Test-Path $dll)) { throw "No score view in ${dll}: leave out -NoBuild" }
$text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($dll))
if (-not $text.Contains('ReaperPluginEntry')) { throw "$dll is no REAPER extension (no ReaperPluginEntry)" }

$work = Join-Path ([IO.Path]::GetTempPath()) ('ravel-zip-' + [guid]::NewGuid())
$name = "Ravel-REAPER-$version-Windows"
$root = Join-Path $work $name
try {
    New-Item -ItemType Directory -Force (Join-Path $root 'dist\UserPlugins'), (Join-Path $root 'setup'), (Join-Path $root 'fonts') | Out-Null
    Copy-Item (Join-Path $reaper 'install.ps1') $root
    Copy-Item (Join-Path $reaper 'scripts') $root -Recurse
    foreach ($f in 'install_fonts.ps1', 'setup_button.ps1', 'probe.lua', 'verify.lua') { Copy-Item (Join-Path $reaper "setup\$f") (Join-Path $root 'setup') }
    Copy-Item $dll (Join-Path $root 'dist\UserPlugins')
    foreach ($f in 'Leland.otf', 'LelandText.otf', 'lucide.ttf', 'Leland-LICENSE.txt', 'Lucide-LICENSE.txt') { Copy-Item (Join-Path $repo "assets\fonts\$f") (Join-Path $root 'fonts') }
    Copy-Item (Join-Path $PSScriptRoot 'Install.cmd') $root
    (Get-Content -Raw (Join-Path $PSScriptRoot 'README.txt')).Replace('@VERSION@', $version) | Set-Content -NoNewline (Join-Path $root 'README.txt')
    Copy-Item (Join-Path $repo 'LICENSE') (Join-Path $root 'LICENSE.txt')

    $outDir = Join-Path $reaper 'installer\out'
    New-Item -ItemType Directory -Force $outDir | Out-Null
    $out = Join-Path $outDir "$name.zip"
    if (Test-Path $out) { Remove-Item $out -Force }
    # (ZipFile, not Compress-Archive: Windows PowerShell 5.1's names the entries with backslashes)
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::CreateFromDirectory($root, $out, [IO.Compression.CompressionLevel]::Optimal, $true)
    "Built: $out"
} finally {
    Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
}
