# Runs driver.lua inside real REAPER with a throwaway resource folder (-cfgfile), never the
# user's: it gets copies of the scripts, the license and the plugin cache (so nothing is scanned),
# and empty plugin paths. Prints results.txt and saves the editor window as tests\out\reaper_frame.png.
# -Driver: another script in this folder run instead, or '' for none (an extension testing itself);
# -Plugins: extensions (DLLs) put in the throwaway folder's UserPlugins, loaded by that REAPER only.
param([string]$Work = (Join-Path $env:TEMP 'ScoreEditor_rt'), [int]$Timeout = 120,
      [string]$Driver = 'driver.lua', [string[]]$Plugins = @())
$ErrorActionPreference = 'Stop'
if (Get-Process reaper -ErrorAction SilentlyContinue) {
    throw 'REAPER is running: close it first (a test instance would compete for the audio device).'
}
$root = Split-Path (Split-Path $PSScriptRoot)
$user = Join-Path $env:APPDATA 'REAPER'
$env:RAVEL_OWN_PROFILES = Join-Path $root 'tests\profiles'     # (Sample, a read-only profile)
if (Test-Path $Work) { Remove-Item $Work -Recurse -Force }
$scripts = Join-Path $Work 'Scripts'
$empty = Join-Path $Work 'empty'
New-Item -ItemType Directory -Force $scripts, $empty | Out-Null
Copy-Item (Join-Path $root 'hosts\reaper\scripts\ScoreEditor') $scripts -Recurse
foreach ($f in 'reaper-license.rk', 'reaper-vstplugins64.ini') {
    if (Test-Path (Join-Path $user $f)) { Copy-Item (Join-Path $user $f) $Work }
}
if ($Plugins.Count -gt 0) {
    $up = Join-Path $Work 'UserPlugins'
    New-Item -ItemType Directory -Force $up | Out-Null
    foreach ($p in $Plugins) { Copy-Item $p $up }
}
if ($Driver) {
    $driver = (Join-Path $PSScriptRoot $Driver) -replace '\\', '/'
    Set-Content -Encoding ascii (Join-Path $scripts '__startup.lua') "dofile([[$driver]])"
}
$now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
$ini = "[REAPER]`r`nvstpath64=$empty`r`nclap_path_win64=$empty`r`nlv2path_win64=$empty`r`n[verchk]`r`nlastt=$now`r`n"
Set-Content -Encoding ascii (Join-Path $Work 'reaper.ini') $ini

# A fresh config asks "You have not yet selected an audio device ... select it now?" at every
# start; answering No keeps the test instance away from the audio hardware.
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public class RtDialogs {
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr p, EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static int AnswerAudioPrompt(uint pid) {
    int n = 0;
    EnumWindows((h, l) => {
      uint p; GetWindowThreadProcessId(h, out p);
      var cls = new StringBuilder(64); GetClassName(h, cls, 64);
      if (p != pid || cls.ToString() != "#32770") return true;
      bool audio = false;
      EnumChildWindows(h, (c, l2) => { var t = new StringBuilder(512); GetWindowText(c, t, 512);
        if (t.ToString().Contains("not yet selected an audio device")) audio = true; return true; }, IntPtr.Zero);
      if (audio) { PostMessage(h, 0x0111, (IntPtr)7, IntPtr.Zero); n++; }   // WM_COMMAND IDNO
      return true; }, IntPtr.Zero);
    return n;
  }
}
"@

$exe = 'C:\Program Files\REAPER (x64)\reaper.exe'
$out = Join-Path $Work 'rt_out'
# (the test instance's environment only: an extension that tests itself writes there, see
# hosts/reaper/window_spike)
$env:REAPER_RT_OUT = $out
try { $p = Start-Process $exe -ArgumentList '-newinst', '-nosplash', '-cfgfile', ('"' + (Join-Path $Work 'reaper.ini') + '"') -PassThru }
finally { Remove-Item Env:REAPER_RT_OUT -ErrorAction SilentlyContinue }
$t0 = Get-Date
while (-not (Test-Path (Join-Path $out 'done.txt')) -and -not $p.HasExited -and ((Get-Date) - $t0).TotalSeconds -lt $Timeout) {
    if ([RtDialogs]::AnswerAudioPrompt([uint32]$p.Id) -gt 0) { 'answered the audio device prompt: No' }
    Start-Sleep -Milliseconds 500
}
if (-not $p.WaitForExit(15000)) {
    $p.Refresh()
    if ($p.MainWindowTitle -eq '' -or $p.MainWindowTitle -match '^REAPER v|rt_test|Unsaved project') {
        "test instance did not quit (title '$($p.MainWindowTitle)'): stopping it"
        Stop-Process -Id $p.Id -Force
    } else {
        "test instance still running with '$($p.MainWindowTitle)': left alone"
    }
}
$results = Join-Path $out 'results.txt'
New-Item -ItemType Directory -Force (Join-Path $root 'tests\out') | Out-Null
if (Test-Path $results) { Get-Content $results -Encoding UTF8 } else { 'no results.txt' }
$dump = Join-Path $out 'frame.txt'
$render = Join-Path $root 'hosts\reaper\score_view\target\release\examples\render.exe'
if ((Test-Path $dump) -and (Test-Path $render)) {
    $png = Join-Path $root 'tests\out\reaper_frame.png'
    & $render $dump $png | Out-Null
    "window saved to $png"
}
