@echo off
set "dive=%~dp0"
cd /d "%TEMP%"
powershell -NoProfile -ExecutionPolicy Bypass -File "%dive%install.ps1" -Uninstall & pause & exit
