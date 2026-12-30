# Builds Ravel's app for Windows: hosts\app\build\Ravel-<version>-Windows.zip, its folder Ravel.exe (all of it: its fonts
# and icon inside), README.txt and the licenses. Not signed.
#   build_zip.ps1 [-NoBuild]     -NoBuild: the app already in target\release, as it is
# The version is the workspace's (Cargo.toml, at the repository's root). Needs Rust (x86_64-pc-windows-msvc) and Visual Studio's C++ build tools.
param([switch]$NoBuild)
$ErrorActionPreference = 'Stop'
$app = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$repo = (Resolve-Path (Join-Path $app '..\..')).Path
$exe = Join-Path $repo 'target\release\ravel.exe'
$version = [regex]::Match([IO.File]::ReadAllText((Join-Path $repo 'Cargo.toml')), '(?ms)^\[workspace\.package\].*?^version = "(.*?)"').Groups[1].Value

if (-not $NoBuild) {
    # from its folder, under the repository's .cargo\config.toml (the C runtime linked in); the builder's own folders kept out of
    # the exe (panic messages name source files)
    $remap = "target.x86_64-pc-windows-msvc.rustflags=['--remap-path-prefix=$env:USERPROFILE=/build', '--remap-path-prefix=$repo=/ravel']"
    Push-Location $app
    try { cargo build --release --locked --bin ravel --config $remap } finally { Pop-Location }
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
}
if (-not (Test-Path $exe)) { throw "No app in ${exe}: leave out -NoBuild" }

$work = Join-Path ([IO.Path]::GetTempPath()) ('ravel-app-zip-' + [guid]::NewGuid())
$name = "Ravel-$version-Windows"
$root = Join-Path $work $name
try {
    New-Item -ItemType Directory -Force (Join-Path $root 'fonts') | Out-Null
    Copy-Item $exe (Join-Path $root 'Ravel.exe')
    foreach ($f in 'Leland-LICENSE.txt', 'Lucide-LICENSE.txt') { Copy-Item (Join-Path $repo "assets\fonts\$f") (Join-Path $root 'fonts') }
    (Get-Content -Raw (Join-Path $PSScriptRoot 'README.txt')).Replace('@VERSION@', $version) | Set-Content -NoNewline (Join-Path $root 'README.txt')
    Copy-Item (Join-Path $repo 'LICENSE') (Join-Path $root 'LICENSE.txt')

    $outDir = Join-Path $app 'build'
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
