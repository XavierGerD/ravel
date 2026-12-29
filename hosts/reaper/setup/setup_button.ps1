# Adds a button at the end of REAPER's main toolbar, Ravel's icon (Data\toolbar_icons\ravel.png, which the
# editor writes as REAPER starts), and a keyboard shortcut that opens/closes the Score Editor.
# REAPER must be closed (it rewrites reaper-menu.ini and reaper-kb.ini when it exits).
#  1. A throwaway REAPER with default settings (-cfgfile, never the user's folder) lists the
#     default shortcuts and exports the default main toolbar (Customize menus/toolbars > Export):
#     a customized toolbar replaces the default one, so the button goes on a copy of it.
#  2. reaper-menu.ini gets that toolbar plus the button; reaper-kb.ini gets the first free shortcut
#     of a short list. Both files are backed up first (*.before-scoreeditor).
#  3. A second throwaway REAPER with copies of the new files reports the action's shortcut and
#     saves a screenshot of its window (tests\out\toolbar.png).
param(
    [string]$ResourcePath = (Join-Path $env:APPDATA 'REAPER'),
    [string]$Work = (Join-Path $env:TEMP 'ScoreEditor_setup')
)
$ErrorActionPreference = 'Stop'
$exe = 'C:\Program Files\REAPER (x64)\reaper.exe'
$root = Split-Path (Split-Path (Split-Path $PSScriptRoot))
if (Get-Process reaper -ErrorAction SilentlyContinue) {
    throw 'Close REAPER first: it rewrites reaper-menu.ini and reaper-kb.ini when it exits.'
}
$kb = Join-Path $ResourcePath 'reaper-kb.ini'
$menu = Join-Path $ResourcePath 'reaper-menu.ini'
$m = Select-String -Path $kb -Pattern '^SCR \d+ \d+ (\S+) .*ScoreEditor/Score Editor\.lua' | Select-Object -First 1
if (-not $m) { throw 'The Score Editor action is not registered yet: start REAPER once after install.ps1.' }
$cmd = '_' + $m.Matches[0].Groups[1].Value
"Score Editor action: $cmd"

Add-Type -ReferencedAssemblies System.Drawing @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public class RW {
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr p, EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr h);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll", EntryPoint = "SendMessageW", CharSet = CharSet.Unicode)] static extern IntPtr SendText(IntPtr h, uint m, IntPtr w, string l);
  [DllImport("user32.dll", EntryPoint = "SendMessageW", CharSet = CharSet.Unicode)] static extern IntPtr SendBuf(IntPtr h, uint m, IntPtr w, StringBuilder l);
  [DllImport("user32.dll", EntryPoint = "SendMessageW")] static extern IntPtr Send(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);

  public static string Text(IntPtr h) { var s = new StringBuilder(1024); GetWindowText(h, s, 1024); return s.ToString(); }
  public static string Class(IntPtr h) { var s = new StringBuilder(256); GetClassName(h, s, 256); return s.ToString(); }
  public static int CtrlId(IntPtr h) { return GetDlgCtrlID(h); }
  public static IntPtr[] TopWindows(uint pid) {
    var o = new List<IntPtr>();
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) o.Add(h); return true; }, IntPtr.Zero);
    return o.ToArray();
  }
  public static IntPtr[] Children(IntPtr parent) {
    var o = new List<IntPtr>();
    EnumChildWindows(parent, (h, l) => { o.Add(h); return true; }, IntPtr.Zero);
    return o.ToArray();
  }
  public static string[] ComboItems(IntPtr combo) {
    int n = (int)Send(combo, 0x146, IntPtr.Zero, IntPtr.Zero);              // CB_GETCOUNT
    var o = new List<string>();
    for (int i = 0; i < n; i++) {
      int len = (int)Send(combo, 0x149, (IntPtr)i, IntPtr.Zero);            // CB_GETLBTEXTLEN
      var s = new StringBuilder(Math.Max(len, 0) + 2);
      SendBuf(combo, 0x148, (IntPtr)i, s);                                  // CB_GETLBTEXT
      o.Add(s.ToString());
    }
    return o.ToArray();
  }
  static IntPtr Cmd(int id, int code) { return (IntPtr)((code << 16) | (id & 0xFFFF)); }
  public static void ComboSelect(IntPtr dlg, IntPtr combo, int index) {
    Send(combo, 0x14E, (IntPtr)index, IntPtr.Zero);                         // CB_SETCURSEL
    PostMessage(dlg, 0x111, Cmd(GetDlgCtrlID(combo), 1), combo);            // WM_COMMAND, CBN_SELCHANGE
  }
  public static void Click(IntPtr dlg, IntPtr button) { PostMessage(dlg, 0x111, Cmd(GetDlgCtrlID(button), 0), button); }
  public static void Post(IntPtr h, uint msg, int w) { PostMessage(h, msg, (IntPtr)w, IntPtr.Zero); }
  public static void SetText(IntPtr h, string s) { SendText(h, 0x000C, IntPtr.Zero, s); }  // WM_SETTEXT
  // the file name box of a common file dialog (an Edit inside the combo box with id 1148)
  public static IntPtr FileNameEdit(IntPtr dlg) {
    IntPtr first = IntPtr.Zero;
    foreach (var h in Children(dlg)) {
      if (Class(h) != "Edit") continue;
      if (first == IntPtr.Zero && IsWindowVisible(h)) first = h;
      for (var p = GetParent(h); p != IntPtr.Zero && p != dlg; p = GetParent(p))
        if (GetDlgCtrlID(p) == 1148) return h;
    }
    return first;
  }
  // "You have not yet selected an audio device ...": answer No (no audio hardware is opened)
  public static int AnswerAudioPrompt(uint pid) {
    int n = 0;
    foreach (var h in TopWindows(pid)) {
      if (Class(h) != "#32770") continue;
      foreach (var c in Children(h))
        if (Text(c).Contains("not yet selected an audio device")) { PostMessage(h, 0x111, (IntPtr)7, IntPtr.Zero); n++; break; }
    }
    return n;
  }
  public static int ListCount(IntPtr lv) { return (int)Send(lv, 0x1004, IntPtr.Zero, IntPtr.Zero); }   // LVM_GETITEMCOUNT
  public static int SelCount(IntPtr lv) { return (int)Send(lv, 0x1032, IntPtr.Zero, IntPtr.Zero); }    // LVM_GETSELECTEDCOUNT
  [DllImport("user32.dll")] static extern int GetMenuItemCount(IntPtr m);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetMenuString(IntPtr m, uint item, StringBuilder s, int n, uint flags);
  // the items of an open popup menu window (#32768), by position ("" = separator)
  public static string[] MenuItems(IntPtr menuWnd) {
    IntPtr hm = Send(menuWnd, 0x01E1, IntPtr.Zero, IntPtr.Zero);            // MN_GETHMENU
    var o = new List<string>();
    int n = GetMenuItemCount(hm);
    for (int i = 0; i < n; i++) { var s = new StringBuilder(256); GetMenuString(hm, (uint)i, s, 256, 0x400); o.Add(s.ToString()); }
    return o.ToArray();
  }
  public static void Key(IntPtr h, int vk) {
    PostMessage(h, 0x100, (IntPtr)vk, (IntPtr)1);                           // WM_KEYDOWN
    PostMessage(h, 0x101, (IntPtr)vk, (IntPtr)unchecked((int)0xC0000001));  // WM_KEYUP
  }
  public static void Capture(IntPtr h, string path) {
    RECT r; GetWindowRect(h, out r);
    using (var bmp = new System.Drawing.Bitmap(Math.Max(1, r.R - r.L), Math.Max(1, r.B - r.T))) {
      using (var g = System.Drawing.Graphics.FromImage(bmp)) { var dc = g.GetHdc(); PrintWindow(h, dc, 2); g.ReleaseHdc(dc); }
      bmp.Save(path, System.Drawing.Imaging.ImageFormat.Png);
    }
  }
}
"@

function New-Throwaway($dir, $startup) {
    if (Test-Path $dir) { Remove-Item $dir -Recurse -Force }
    $empty = Join-Path $dir 'empty'
    New-Item -ItemType Directory -Force (Join-Path $dir 'Scripts'), $empty | Out-Null
    foreach ($f in 'reaper-license.rk', 'reaper-vstplugins64.ini') {
        if (Test-Path (Join-Path $ResourcePath $f)) { Copy-Item (Join-Path $ResourcePath $f) $dir }
    }
    $now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    Set-Content -Encoding ascii (Join-Path $dir 'reaper.ini') "[REAPER]`r`nvstpath64=$empty`r`nclap_path_win64=$empty`r`nlv2path_win64=$empty`r`n[verchk]`r`nlastt=$now`r`n"
    Set-Content -Encoding ascii (Join-Path $dir 'Scripts\__startup.lua') ('dofile([[' + ($startup -replace '\\', '/') + ']])')
}
function Start-Throwaway($dir) {
    Start-Process $exe -ArgumentList '-newinst', '-nosplash', '-cfgfile', ('"' + (Join-Path $dir 'reaper.ini') + '"') -PassThru
}
function Wait-For($what, $seconds, $p, [scriptblock]$test) {
    $t0 = Get-Date
    while ($true) {
        $r = & $test
        if ($r) { return $r }
        if ($p.HasExited) { throw "the throwaway REAPER exited while waiting for $what" }
        if (((Get-Date) - $t0).TotalSeconds -gt $seconds) { throw "timed out waiting for $what" }
        [RW]::AnswerAudioPrompt([uint32]$p.Id) | Out-Null
        Start-Sleep -Milliseconds 300
    }
}
function Stop-Throwaway($p, $quitFile) {
    Set-Content -Encoding ascii $quitFile 'quit'
    if (-not $p.WaitForExit(20000)) { Stop-Process -Id $p.Id -Force }
}
function Norm($desc) { (($desc -split '\+') | ForEach-Object { $_.Trim().ToLower() } | Sort-Object) -join '+' }

New-Item -ItemType Directory -Force $Work | Out-Null

function Read-Section($lines, $name) {
    $in, $sec = $false, @()
    foreach ($l in $lines) {
        if ($l -match '^\[(.*)\]\s*$') { $in = ($matches[1] -eq $name); continue }
        if ($in -and $l.Trim() -ne '') { $sec += $l }
    }
    return , $sec
}

# 1. the default main toolbar, from throwaway REAPERs. REAPER saves only what differs from the
#    default, and an unchanged toolbar can't be exported, so one session removes the last button
#    and saves (buttons 1-16 written out), another removes the first (buttons 2-17).
function Get-ToolbarWithout($key, $dir) {
    New-Throwaway $dir (Join-Path $PSScriptRoot 'probe.lua')
    $out = Join-Path $dir 'probe_out'
    $p = Start-Throwaway $dir
    try {
        Wait-For 'the shortcut list' 120 $p { Test-Path (Join-Path $out 'ready.txt') } | Out-Null
        $dlg = Wait-For 'the Customize menus/toolbars dialog' 20 $p {
            [RW]::TopWindows([uint32]$p.Id) | Where-Object { [RW]::Class($_) -eq '#32770' -and [RW]::Text($_) -match 'ustomi' } | Select-Object -First 1
        }
        $controls = [RW]::Children($dlg)
        $controls | ForEach-Object { '{0} [{1}] {2}' -f [RW]::CtrlId($_), [RW]::Class($_), [RW]::Text($_) } |
            Set-Content (Join-Path $Work 'customize_controls.txt')
        $combo = $controls | Where-Object { [RW]::Class($_) -eq 'ComboBox' -and ([RW]::ComboItems($_) -contains 'Main toolbar') } | Select-Object -First 1
        if (-not $combo) { throw "no 'Main toolbar' entry in the dialog (controls listed in $Work\customize_controls.txt)" }
        [RW]::ComboSelect($dlg, $combo, [Array]::IndexOf([RW]::ComboItems($combo), 'Main toolbar'))
        Start-Sleep -Milliseconds 700
        $lv = $controls | Where-Object { [RW]::CtrlId($_) -eq 1530 } | Select-Object -First 1     # "Customized toolbar" list
        $remove = $controls | Where-Object { [RW]::Class($_) -eq 'Button' -and (([RW]::Text($_) -replace '&', '') -eq 'Remove') } | Select-Object -First 1
        $okBtn = $controls | Where-Object { [RW]::CtrlId($_) -eq 1 } | Select-Object -First 1
        if (-not ($lv -and $remove -and $okBtn)) { throw "unexpected Customize dialog (controls listed in $Work\customize_controls.txt)" }
        $before = [RW]::ListCount($lv)
        [RW]::Key($lv, $key)                                    # End / Home: select the last / first button
        Start-Sleep -Milliseconds 300
        if ([RW]::SelCount($lv) -ne 1) { throw 'could not select a button in the Customize dialog' }
        [RW]::Click($dlg, $remove)
        Start-Sleep -Milliseconds 400
        if ([RW]::ListCount($lv) -ne $before - 1) { throw 'could not remove a button in the Customize dialog' }
        [RW]::Click($dlg, $okBtn)                               # OK: save and close
        $written = Join-Path $dir 'reaper-menu.ini'
        Wait-For 'the saved toolbar' 15 $p { (Test-Path $written) -and @((Get-Content $written) -match '^item_\d+=').Count -gt 0 } | Out-Null
        return (Read-Section (Get-Content $written) 'Main toolbar')    # items, icons, flags (tbf_N), default= hash
    } finally {
        Stop-Throwaway $p (Join-Path $out 'quit.txt')
    }
}
function Entries($lines) {
    $h = @{}
    foreach ($l in $lines) { if ($l -match '^(item|icon)_(\d+)=(.*)$') { $h["$($matches[1])$($matches[2])"] = $matches[3] } }
    return $h
}

$export = Join-Path $Work 'main_toolbar_defaults.txt'
$a = Get-ToolbarWithout 0x23 (Join-Path $Work 'probe_a')
$b = Get-ToolbarWithout 0x24 (Join-Path $Work 'probe_b')
$ha, $hb = (Entries $a), (Entries $b)
$n = @($a | Where-Object { $_ -match '^item_' }).Count
for ($k = 0; $k -lt $n - 1; $k++) {
    if ($ha["item$($k + 1)"] -ne $hb["item$k"] -or $ha["icon$($k + 1)"] -ne $hb["icon$k"]) { throw "the two default toolbar exports disagree at button $k" }
}
$defaults = @($a) + @("item_$n=$($hb["item$($n - 1)"])")
if ($hb.ContainsKey("icon$($n - 1)")) { $defaults += "icon_$n=$($hb["icon$($n - 1)"])" }
if ($b -contains "tbf_$($n - 1)=1") { $defaults += "tbf_$n=1" }       # its dropdown-arrow flag
$defaults | Set-Content -Encoding utf8 $export
$out = Join-Path (Join-Path $Work 'probe_a') 'probe_out'
"Default main toolbar: $($n + 1) buttons ($export)"

# 2a. the toolbar button
$userMenu = if (Test-Path $menu) { Get-Content $menu } else { @() }
$base = Read-Section $userMenu 'Main toolbar'
if (-not ($base | Where-Object { $_ -match '^item_\d+=' })) { $base = @($base) + @(Get-Content $export) }
if (-not ($base | Where-Object { $_ -match '^item_\d+=' })) { throw "the exported toolbar has no buttons: $export" }
if ($base | Where-Object { $_ -like "*=$cmd*" }) {
    'The toolbar already has the Score Editor button.'
} else {
    $max = ($base | Where-Object { $_ -match '^item_(\d+)=' } | ForEach-Object { [int]($_ -replace '^item_(\d+)=.*', '$1') } | Measure-Object -Maximum).Maximum
    $section = @($base) + @("item_$($max + 1)=-1", "item_$($max + 2)=$cmd Ravel", "icon_$($max + 2)=ravel.png")
    if (Test-Path $menu) { Copy-Item $menu "$menu.before-scoreeditor" -Force }
    $new = @(); $in = $false; $done = $false
    foreach ($l in $userMenu) {
        if ($l -match '^\[(.*)\]\s*$') {
            if ($in) { $new += ''; $in = $false }
            if ($matches[1] -eq 'Main toolbar') { $new += $l; $new += $section; $in = $true; $done = $true; continue }
        }
        if (-not $in) { $new += $l }
    }
    if (-not $done) { $new += '[Main toolbar]'; $new += $section }
    [IO.File]::WriteAllText($menu, (($new -join "`r`n") + "`r`n"), (New-Object Text.UTF8Encoding($false)))
    "Added the Score Editor button to the main toolbar ($menu)."
}

# 2b. the shortcut
$kbLines = Get-Content $kb
if ($kbLines | Where-Object { $_ -match "^KEY \d+ \d+ $([regex]::Escape($cmd)) 0" }) {
    'The Score Editor already has a shortcut.'
    $shortcut = $null
} else {
    $used = @{}
    Get-Content (Join-Path $out 'shortcuts.txt') | ForEach-Object { $used[(Norm (($_ -split "`t")[0]))] = $true }
    $userKeys = @{}
    $kbLines | Where-Object { $_ -match '^KEY (\d+) (\d+) ' } | ForEach-Object { $userKeys["$($matches[1]) $($matches[2])"] = $true }
    $candidates = @(
        @{ desc = 'Ctrl+Shift+N'; flags = 13; vk = 78 }, @{ desc = 'Ctrl+Alt+N'; flags = 25; vk = 78 },
        @{ desc = 'Ctrl+Shift+E'; flags = 13; vk = 69 }, @{ desc = 'Alt+Shift+N'; flags = 21; vk = 78 },
        @{ desc = 'Ctrl+Alt+Shift+N'; flags = 29; vk = 78 })
    $shortcut = $candidates | Where-Object { -not $used[(Norm $_.desc)] -and -not $userKeys["$($_.flags) $($_.vk)"] } | Select-Object -First 1
    if (-not $shortcut) { throw 'none of the candidate shortcuts is free' }
    Copy-Item $kb "$kb.before-scoreeditor" -Force
    $text = [IO.File]::ReadAllText($kb)
    if (-not $text.EndsWith("`n")) { $text += "`r`n" }
    $text += "KEY $($shortcut.flags) $($shortcut.vk) $cmd 0`r`n"
    [IO.File]::WriteAllText($kb, $text, (New-Object Text.UTF8Encoding($false)))
    "Shortcut $($shortcut.desc) now opens/closes the Score Editor ($kb)."
}

# 3. check with a throwaway REAPER that has copies of the new files
$ver = Join-Path $Work 'verify'
New-Throwaway $ver (Join-Path $PSScriptRoot 'verify.lua')
Copy-Item $kb $ver
if (Test-Path $menu) { Copy-Item $menu $ver }
New-Item -ItemType Directory -Force (Join-Path $ver 'Scripts\ScoreEditor') | Out-Null
Copy-Item (Join-Path $ResourcePath 'Scripts\ScoreEditor\*') (Join-Path $ver 'Scripts\ScoreEditor') -Recurse
Set-Content -Encoding ascii (Join-Path $ver 'verify_cmd.txt') $cmd
$vout = Join-Path $ver 'verify_out'
$p = Start-Throwaway $ver
try {
    Wait-For 'the check' 120 $p { Test-Path (Join-Path $vout 'result.txt') } | Out-Null
    Start-Sleep -Seconds 2
    $main = [RW]::TopWindows([uint32]$p.Id) | Where-Object { [RW]::Class($_) -eq 'REAPERwnd' } | Select-Object -First 1
    # (in the repository, tests\out; from the release's zip, which has no tests, the work folder)
    $shots = if (Test-Path (Join-Path $root 'tests')) { Join-Path $root 'tests\out' } else { $Work }
    New-Item -ItemType Directory -Force $shots | Out-Null
    if ($main) { $png = Join-Path $shots 'toolbar.png'; [RW]::Capture($main, $png); "Screenshot: $png" }
    Get-Content (Join-Path $vout 'result.txt')
} finally {
    Stop-Throwaway $p (Join-Path $vout 'quit.txt')
}
