@echo off
rem Installs the Dive in this folder. Double-click it.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" %*
pause
