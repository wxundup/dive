<#
Installs Dive, or updates it when it is already there. The README has the one line that runs this.

Everything goes into one folder, %LOCALAPPDATA%\Programs\Dive, with its own Python. It needs no administrator,
and changes neither PATH nor a Python you have. Run from a copy of the project (Install.cmd), it sets up that copy instead.
#>
param(
    [string]$Folder,      # where to install. Leave it out for the usual place
    [string]$Branch = 'main',
    [switch]$NoModels,    # leaves out the speech models, for running the tests. Dive itself needs them
    [switch]$NoStart,     # does not start Dive at the end
    [switch]$Uninstall
)

function Install-Dive {
    param([string]$Folder, [string]$Branch, [string]$Here, [bool]$NoModels, [bool]$NoStart, [bool]$Uninstall)
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'  # with its progress bar, Windows PowerShell downloads many times slower
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $source = "https://github.com/wxundup/dive/archive/refs/heads/$Branch.zip"
    $uvFrom = 'https://github.com/astral-sh/uv/releases/download/0.14.0/uv-x86_64-pc-windows-msvc.zip'
    $uvHash = '4599e5fcab7f4eb1c1524c2ead0a95f825971b5d32015cdc22477193b4b7e27f'
    $keep = 'config.json', 'data', 'models', '.venv', '.tools'  # yours, or slow to get again

    function Test-Dive([string]$at) {  # another project may have an app.py too, and a .venv that is not ours to replace
        -not ('app.py', 'get_models.py', 'prompt_nemotron.txt', 'ui\app.js', 'quiet_tools.py' | Where-Object { -not (Test-Path -LiteralPath (Join-Path $at $_) -PathType Leaf) })
    }

    if ($Folder) { $dir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Folder) }
    elseif ($Here -and (Test-Dive $Here)) { $dir = $Here }
    else { $dir = Join-Path $env:LOCALAPPDATA 'Programs\Dive' }
    $dir = $dir.TrimEnd('\')
    $tools = Join-Path $dir '.tools'
    $mark = Join-Path $tools 'installed'  # only in a folder this installer made: it may replace and remove what is in there
    $made = Test-Path -LiteralPath $mark
    $copy = -not $made -and (Test-Dive $dir)
    $python = Join-Path $dir '.venv\Scripts\python.exe'
    $link = Join-Path ([Environment]::GetFolderPath('Programs')) 'Dive.lnk'

    function Say($text) { Write-Host "  $text" }
    function Invoke-Tool([string]$what, [string]$exe, [string[]]$with) {
        & $exe @with
        if ($LASTEXITCODE) { throw "$what did not work (code $LASTEXITCODE). The lines above say why. Run the installer again to go on from here." }
    }
    function Get-File([string]$from, [string]$to) {
        for ($try = 1; ; $try++) {
            try { Invoke-WebRequest -UseBasicParsing -Uri $from -OutFile $to; return }
            catch { if ($try -ge 3) { throw "Could not download $from. $($_.Exception.Message)" }; Start-Sleep -Seconds (2 * $try) }
        }
    }

    if ($env:OS -ne 'Windows_NT' -or [Environment]::OSVersion.Version.Major -lt 10 -or -not [Environment]::Is64BitOperatingSystem) { throw 'Dive needs 64-bit Windows 10 or 11.' }
    $ours = $dir + '\'
    $running = @(Get-Process -Name python, pythonw -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($ours, [StringComparison]::OrdinalIgnoreCase) })
    if ($running) { throw 'Dive is running. Right-click its icon beside the clock, choose Quit, then run this again.' }

    if ($Uninstall) {
        if (-not $made -and -not $copy) { Say "Dive is not installed in $dir."; return }
        if ($made) { Say "This removes $dir with your settings, history, saved commands and reports," }
        else { Say "This removes Dive's Python and speech models from $dir. The project itself and your settings stay." }
        Say 'It also removes the Start menu entry, and the ChatGPT sign-in and OpenRouter key that Dive stored.'
        if ((Read-Host '  Type yes to go on') -ne 'yes') { Say 'Nothing was removed.'; return }
        Set-Location $env:TEMP
        if (Test-Path -LiteralPath $python) { Push-Location -LiteralPath $dir; & $python -c 'import keystore; keystore.remove()'; Pop-Location }
        $signIn = Join-Path $env:LOCALAPPDATA 'Dive\chatgpt.bin'
        $gone = @($link, $signIn) + $(if ($made) { $dir } else { '.venv', '.tools', 'models' | ForEach-Object { Join-Path $dir $_ } })
        $gone | Where-Object { Test-Path -LiteralPath $_ } | ForEach-Object { Remove-Item -LiteralPath $_ -Recurse -Force }
        Say 'Dive is removed.'
        return
    }

    Write-Host ''
    Write-Host 'Dive' -ForegroundColor Yellow
    if ($copy) { Say "Setting up this copy: $dir" } elseif ($made) { Say "Updating $dir" } else { Say "Installing to $dir" }
    if (-not $copy -and -not $made -and (Test-Path -LiteralPath $dir) -and (Get-ChildItem -LiteralPath $dir -Force | Select-Object -First 1)) {
        throw "$dir already holds something that is not Dive. Move it away, or choose another place with -Folder."
    }
    $room = try { (New-Object IO.DriveInfo ([IO.Path]::GetPathRoot($dir))).AvailableFreeSpace / 1GB } catch { 99 }
    $needs = if (Test-Path -LiteralPath (Join-Path $dir 'models\parakeet-tdt-0.6b-v2')) { 1.5 } elseif ($NoModels) { 2 } else { 5 }
    if ($room -lt $needs) { throw ('Dive needs {0} GB of free disk space there, and {1:N1} GB are left.' -f $needs, $room) }
    New-Item -ItemType Directory -Force -Path $tools | Out-Null

    if (-not $copy) {
        Set-Content -LiteralPath $mark -Value 'Made by install.ps1. An update replaces this folder, except config.json, data and models.'
        Say 'Getting Dive'
        $new = Join-Path $tools 'new'
        if (Test-Path -LiteralPath $new) { Remove-Item -LiteralPath $new -Recurse -Force }
        New-Item -ItemType Directory -Path $new | Out-Null
        Get-File $source "$new\dive.zip"
        Expand-Archive -LiteralPath "$new\dive.zip" -DestinationPath "$new\files"
        $root = Get-ChildItem -LiteralPath "$new\files" -Directory | Select-Object -First 1
        if (-not $root -or -not (Test-Path -LiteralPath (Join-Path $root.FullName 'app.py'))) { throw 'The download is not complete. Run the installer again.' }
        Get-ChildItem -LiteralPath $dir -Force | Where-Object { $keep -notcontains $_.Name } | Remove-Item -Recurse -Force
        Get-ChildItem -LiteralPath $root.FullName -Force | Where-Object { $keep -notcontains $_.Name } | Move-Item -Destination $dir
        Remove-Item -LiteralPath $new -Recurse -Force
    }

    $fits = $false
    if (Test-Path -LiteralPath $python) { $fits = (& $python -c 'import sys; print(*sys.version_info[:2])') -eq '3 12' }
    $uv = Join-Path $tools 'uv.exe'
    if (-not (Test-Path -LiteralPath $uv)) {
        $zip = Join-Path $tools 'uv.zip'
        Get-File $uvFrom $zip
        if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $uvHash) { Remove-Item -LiteralPath $zip; throw 'The download of uv is damaged or was changed. Nothing was installed from it.' }
        Expand-Archive -LiteralPath $zip -DestinationPath $tools -Force
        Remove-Item -LiteralPath $zip
    }
    $set = @{ UV_PYTHON_INSTALL_DIR = "$tools\python"; UV_CACHE_DIR = "$tools\cache"; UV_MANAGED_PYTHON = '1'; UV_PYTHON_INSTALL_REGISTRY = '0'; UV_PYTHON_INSTALL_BIN = '0'; UV_NO_CONFIG = '1'; PYTHONUTF8 = '1' }
    $before = @{}
    foreach ($k in $set.Keys) { $before[$k] = [Environment]::GetEnvironmentVariable($k); [Environment]::SetEnvironmentVariable($k, $set[$k]) }
    Push-Location -LiteralPath $dir
    try {
        if (-not $fits) {
            Say 'Getting Python 3.12, for Dive only'
            Invoke-Tool 'Getting Python' $uv @('venv', '--quiet', '--clear', '--python', 'cpython-3.12-windows-x86_64-none', '.venv')
        }
        Say 'Getting the parts Dive is built on'
        Invoke-Tool 'Getting the parts' $uv @('pip', 'install', '--quiet', '--python', $python, '-r', 'requirements.txt')
        if (Test-Path -LiteralPath "$tools\cache") { Remove-Item -LiteralPath "$tools\cache" -Recurse -Force }
        if ($NoModels) { Invoke-Tool 'Getting the font' $python @('get_models.py', '--only-font') }
        else {
            Say 'Getting the speech models, 1.4 GB the first time. This is the long part'
            Invoke-Tool 'Getting the speech models' $python @('get_models.py')
        }
        & $python -c 'import app, ears, turn'
        if ($LASTEXITCODE) { throw 'Dive is installed but cannot start. If the lines above mention a DLL, install https://aka.ms/vs/17/release/vc_redist.x64.exe and run this again.' }
    } finally {
        Pop-Location
        foreach ($k in $before.Keys) { [Environment]::SetEnvironmentVariable($k, $before[$k]) }
    }

    if ($NoModels) { Say 'Set up for the tests, without the speech models. Dive cannot start like this.'; return }
    $shell = New-Object -ComObject WScript.Shell
    $s = $shell.CreateShortcut($link)
    $s.TargetPath = Join-Path $dir '.venv\Scripts\pythonw.exe'
    $s.Arguments = '"' + (Join-Path $dir 'app.py') + '"'
    $s.WorkingDirectory = $dir
    $s.IconLocation = Join-Path $dir 'ui\pip.ico'
    $s.Description = 'Voice control for Windows'
    $s.Save()

    Write-Host ''
    Write-Host 'Dive is ready.' -ForegroundColor Green
    Say 'Pip, the rabbit at the top of your screen, is Dive. Click it, open Settings and connect ChatGPT, Claude or OpenRouter.'
    Say 'Then say "Hey Dive, open Notepad". Next time, start Dive from the Start menu.'
    Say 'To update, run the same command again.'
    if (-not $NoStart) { Start-Process -FilePath $s.TargetPath -ArgumentList $s.Arguments -WorkingDirectory $dir }
}

Install-Dive -Folder $Folder -Branch $Branch -Here $PSScriptRoot -NoModels $NoModels -NoStart $NoStart -Uninstall $Uninstall
