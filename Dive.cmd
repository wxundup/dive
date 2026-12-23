@echo off
if not exist "%~dp0.venv\Scripts\pythonw.exe" (
  echo Dive is not set up yet. Double-click Install.cmd first.
  pause
  exit /b 1
)
start "" "%~dp0.venv\Scripts\pythonw.exe" "%~dp0app.py"
