@echo off
rem check.cmd [app, kind or task id, comma separated]
setlocal
set "HERE=%~dp0"
set "WORK=%TEMP%\dive-check-%RANDOM%%RANDOM%"
mkdir "%WORK%"
set "URL=file:///%HERE:\=/%check.html"
set "ONLY=%*"
if not defined ONLY goto :go
set "ONLY=%ONLY:"=%"
set "URL=%URL%?only=%ONLY: =,%"
:go
"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe" --headless=new --disable-gpu --allow-browser-signin=false --disable-sync --no-first-run --user-data-dir="%WORK%\profile" --allow-file-access-from-files --virtual-time-budget=600000 --dump-dom "%URL%" > "%WORK%\dom.html" 2>nul
powershell -NoProfile -Command "$h=[IO.File]::ReadAllText($env:WORK+'\dom.html'); $m=[regex]::Match($h,'(?s)<pre id=.out.>(.*?)</pre>'); $t=[Net.WebUtility]::HtmlDecode($m.Groups[1].Value); Write-Output $t; if($t -notmatch 'FAILED 0\b'){exit 1}"
set ERR=%ERRORLEVEL%
rmdir /s /q "%WORK%" 2>nul
if exist "%WORK%" ping -n 3 127.0.0.1 >nul & rmdir /s /q "%WORK%" 2>nul
exit /b %ERR%
