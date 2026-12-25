@echo off
rem Installs Ravel in REAPER for this user (close REAPER first). Install.cmd -Uninstall takes it out.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" %*
echo.
pause
