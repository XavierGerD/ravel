# Installs the bundled fonts (assets\fonts: Leland, Leland Text; lucide, the ribbon's icons) for the current user, as
# Windows' own Install does: the file in %LOCALAPPDATA%\Microsoft\Windows\Fonts, its entry in the
# user's font registry key, and loaded into this sign-in session (AddFontResource, then
# WM_FONTCHANGE to the open windows). The registry entry alone is read at the next sign-in only:
# until then GDI, which REAPER's gfx draws text with, gives Arial for "Leland" (the music glyphs
# empty boxes), while DirectWrite (the native page view) already finds it. Run by install.ps1.
param([string]$FontSrc = (Join-Path (Split-Path (Split-Path (Split-Path $PSScriptRoot))) 'assets\fonts'))
$ErrorActionPreference = 'Stop'
if (-not (Test-Path $FontSrc)) { return }

Add-Type @"
using System; using System.Runtime.InteropServices;
public static class ScoreEditorFonts {
  [DllImport("gdi32.dll", CharSet = CharSet.Unicode)] public static extern int AddFontResourceW(string path);
  [DllImport("gdi32.dll", CharSet = CharSet.Unicode)] public static extern bool RemoveFontResourceW(string path);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageTimeoutW(
      IntPtr hwnd, uint msg, IntPtr w, IntPtr l, uint flags, uint timeout, out IntPtr result);
}
"@

$fontDest = Join-Path $env:LOCALAPPDATA 'Microsoft\Windows\Fonts'
New-Item -ItemType Directory -Force $fontDest | Out-Null
$fontReg = 'HKCU:\Software\Microsoft\Windows NT\CurrentVersion\Fonts'
# (created only when missing: New-Item -Force on an existing key empties it, and this one lists
# every font the user installed)
if (-not (Test-Path $fontReg)) { New-Item -Path $fontReg | Out-Null }

$loaded = 0
foreach ($f in @(
    @{ File = 'Leland.otf'; Name = 'Leland (OpenType)' },
    @{ File = 'LelandText.otf'; Name = 'Leland Text (OpenType)' },
    @{ File = 'lucide.ttf'; Name = 'lucide (TrueType)' }
)) {
    $from = Join-Path $FontSrc $f.File
    if (-not (Test-Path $from)) { continue }
    $to = Join-Path $fontDest $f.File
    if (-not ((Test-Path $to) -and ((Get-FileHash $to).Hash -eq (Get-FileHash $from).Hash))) {
        # a newer font: out of the session first (it holds the file open), then replaced
        if (Test-Path $to) { [void][ScoreEditorFonts]::RemoveFontResourceW($to) }
        try { Copy-Item $from $to -Force -ErrorAction Stop }
        catch { Write-Warning "Could not update $($f.Name): $_" }
    }
    New-ItemProperty -Path $fontReg -Name $f.Name -Value $to -PropertyType String -Force | Out-Null
    if ([ScoreEditorFonts]::AddFontResourceW($to) -gt 0) { $loaded++ }
    else { Write-Warning "$($f.Name) is installed but could not be loaded now: it is used from the next sign-in" }
    "Installed font: $($f.Name)"
}
if ($loaded -gt 0) {
    $r = [IntPtr]::Zero
    [void][ScoreEditorFonts]::SendMessageTimeoutW([IntPtr]0xFFFF, 0x001D, [IntPtr]::Zero, [IntPtr]::Zero, 2, 1000, [ref]$r)   # HWND_BROADCAST, WM_FONTCHANGE, SMTO_ABORTIFHUNG
}
