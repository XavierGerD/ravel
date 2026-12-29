# Copies the Score Editor into REAPER's resource folder and adds the startup block to
# Scripts\__startup.lua (registers the action and opens the editor at startup). Run from the repository
# (builds the score view with Rust) or from the release's zip (installer\windows\build_zip.ps1: the score
# view built, the fonts in fonts\ beside this script).
# -Uninstall takes the script, the startup block and the score view out (the fonts stay).
param([string]$ResourcePath = (Join-Path $env:APPDATA 'REAPER'), [switch]$Uninstall)
$ErrorActionPreference = 'Stop'
$src = Join-Path $PSScriptRoot 'scripts'
$dest = Join-Path $ResourcePath 'Scripts\ScoreEditor'
$startup = Join-Path $ResourcePath 'Scripts\__startup.lua'

function Remove-StartupBlock($name) {
    if (-not (Test-Path $startup)) { return }
    $text = [IO.File]::ReadAllText($startup)
    $new = [regex]::Replace($text, "(?s)-- >>> $name\b.*?-- <<< $name[^\n]*\n?", '')
    if ($new -ne $text) {
        [IO.File]::WriteAllText($startup, $new, (New-Object Text.UTF8Encoding($false)))
        "Removed the $name startup block from $startup"
    }
}

if ($Uninstall) {
    if (Test-Path $dest) { Remove-Item $dest -Recurse -Force; "Removed: $dest" }
    Remove-StartupBlock 'ScoreEditor'
    # (a running REAPER holds it: renamed aside, taken out by the next install)
    $view = Join-Path $ResourcePath 'UserPlugins\reaper_score_view.dll'
    if (Test-Path $view) {
        try { Remove-Item $view -Force -ErrorAction Stop; "Removed: $view" }
        catch { Move-Item $view ($view + '.old' + (Get-Date -Format 'yyyyMMddHHmmss')) -Force; "REAPER is running: the score view goes at its next start" }
    }
    'Done. The removed actions stay in the Action list until you remove them there.'
    return
}

if (Test-Path $dest) { Remove-Item $dest -Recurse -Force }
Copy-Item (Join-Path $src 'ScoreEditor') (Join-Path $ResourcePath 'Scripts') -Recurse -Force
"Installed: $dest"

# the bundled music fonts, installed per-user and loaded into this session, so that REAPER's gfx
# (GDI) finds them now, not only from the next sign-in, as the native view (DirectWrite) does
$fonts = Join-Path $PSScriptRoot 'fonts'                # the zip's; else assets\fonts, in the repository
if (Test-Path $fonts) { & (Join-Path $PSScriptRoot 'setup\install_fonts.ps1') -FontSrc $fonts }
else { & (Join-Path $PSScriptRoot 'setup\install_fonts.ps1') }

$text = if (Test-Path $startup) { [IO.File]::ReadAllText($startup) } else { '' }
$block = [IO.File]::ReadAllText((Join-Path $src 'startup_block.lua'))
$old = [regex]'(?s)-- >>> ScoreEditor.*?-- <<< ScoreEditor[^\n]*\n?'
if ($old.IsMatch($text)) {                        # an older copy: replaced where it is
    $new = $old.Replace($text, { param($m) $block }, 1)
    if ($new -ne $text) {
        [IO.File]::WriteAllText($startup, $new, (New-Object Text.UTF8Encoding($false)))
        "Updated the startup block in $startup"
    }
} else {
    if ($text -and -not $text.EndsWith("`n")) { $text += "`r`n" }
    $text += $block
    [IO.File]::WriteAllText($startup, $text, (New-Object Text.UTF8Encoding($false)))
    "Added the startup block to $startup"
}

# the native score view (Windows: page mode drawn on the GPU; hosts/reaper/score_view): built when Rust's
# cargo is there (else the copy in dist), put in UserPlugins for REAPER's next start. A running
# REAPER keeps the old one loaded: it's moved aside (Windows lets a loaded DLL be renamed, not
# replaced) and removed at a later install.
$view = Join-Path $PSScriptRoot 'score_view'
$cargo = Get-Command cargo -ErrorAction SilentlyContinue
if (-not $cargo -and (Test-Path (Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'))) { $cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe' }
$dll = Join-Path $PSScriptRoot 'dist\UserPlugins\reaper_score_view.dll'
if ($cargo -and (Test-Path (Join-Path $view 'Cargo.toml'))) {   # (the zip has no sources: its copy is used)
    # (cargo's own progress shown: built quietly, the window looked finished and was closed halfway
    # through, leaving REAPER the old view, 2026-11-09)
    'Building the score view: a minute or more after an update. Keep this window open until the install ends.'
    Push-Location $view
    # the builder's own folders kept out of the DLL (panic messages name source files); added to
    # .cargo\config.toml's flags, which RUSTFLAGS would replace. ('...' in TOML can't hold a quote)
    $repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
    $remap = @()
    if ("$env:USERPROFILE$repo" -notmatch "'") {
        $remap = @('--config', "target.x86_64-pc-windows-msvc.rustflags=['--remap-path-prefix=$env:USERPROFILE=/build', '--remap-path-prefix=$repo=/ravel']")
    }
    try { & $cargo build --release @remap } finally { Pop-Location }
    $built = Join-Path $repo 'target\release\reaper_score_view.dll'    # (the workspace's: Cargo.toml)
    # (dist is the zip's and git leaves it out: a checkout has none until this makes it)
    if ($LASTEXITCODE -eq 0 -and (Test-Path $built)) {
        New-Item -ItemType Directory -Force (Split-Path $dll) | Out-Null
        Copy-Item $built $dll -Force
    }
    else { Write-Warning "The score view didn't build: the copy in dist is installed" }
}
if (Test-Path $dll) {
    $plugins = Join-Path $ResourcePath 'UserPlugins'
    New-Item -ItemType Directory -Force $plugins | Out-Null
    $to = Join-Path $plugins 'reaper_score_view.dll'
    Get-ChildItem $plugins -Filter 'reaper_score_view.dll.old*' -ErrorAction SilentlyContinue |
        ForEach-Object { try { Remove-Item $_.FullName -Force -ErrorAction Stop } catch {} }
    $same = (Test-Path $to) -and ((Get-FileHash $to).Hash -eq (Get-FileHash $dll).Hash)
    if (-not $same) {
        try { Copy-Item $dll $to -Force -ErrorAction Stop }
        catch {
            Move-Item $to ($to + '.old' + (Get-Date -Format 'yyyyMMddHHmmss')) -Force
            Copy-Item $dll $to -Force
            "REAPER is running: the new score view is used from its next start"
        }
        "Installed: $to"
    }
} else {
    Write-Warning "No score view to install ($dll): install Rust (rustup.rs) and run this again, or use the release's zip"
}

# the toolbar button and a shortcut (Windows has no extension for REAPER's toolbar API): once
# REAPER has registered the action (its first start after an install), setup_button.ps1 adds them
$kb = Join-Path $ResourcePath 'reaper-kb.ini'
$registered = (Test-Path $kb) -and (Select-String -Path $kb -Pattern 'ScoreEditor/Score Editor\.lua' -Quiet)
$menu = Join-Path $ResourcePath 'reaper-menu.ini'
$hasButton = $registered -and (Test-Path $menu) -and (Select-String -Path $menu -Pattern ' (Score Editor|Ravel)$' -Quiet)   # (an older button: Score Editor)
if ($registered -and -not $hasButton) {
    try { & (Join-Path $PSScriptRoot 'setup\setup_button.ps1') -ResourcePath $ResourcePath }
    catch { Write-Warning "Could not add the toolbar button: $_" }
}
$global:ScoreEditorButton = $registered
