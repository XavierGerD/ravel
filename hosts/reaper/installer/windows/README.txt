Ravel @VERSION@ for REAPER on Windows (alpha)
https://github.com/XavierGerD/ravel

Install
  1. Start REAPER once, if it never was, then close it.
  2. Double-click Install.cmd. It installs for you only, in %APPDATA%\REAPER: the Score Editor
     action, its startup block (Scripts\__startup.lua), the score view (UserPlugins\reaper_score_view.dll)
     and the music fonts (Leland, Leland Text, Lucide).
  3. Start REAPER: the Score Editor action is in the Action list.
  4. For its toolbar button and shortcut: close REAPER and double-click Install.cmd again.

Windows may warn that the files came from the internet: Ravel isn't signed yet.

Uninstall
  Close REAPER, then in a command prompt in this folder: Install.cmd -Uninstall. It takes out the
  action, the startup block and the score view; the fonts stay installed.

Ravel is under the MIT license (LICENSE.txt); the fonts under their own (fonts\).
