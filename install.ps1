<#
Installs Dive, or updates it when it is already there. The README has the one line that runs this.

Everything goes into one folder, %LOCALAPPDATA%\Programs\Dive, plus a Start menu entry. It needs no administrator.
Next to a dive.exe, as in the unpacked download (Install.cmd), it installs that one. Otherwise it gets the newest release.
#>
param(
    [string]$Folder,      # where to install. Leave it out for the usual place
    [string]$Version,     # a release such as v1.0.0. Leave it out for the newest
    [switch]$NoModels,    # leaves out the speech models. Dive gets them itself when it starts
    [switch]$NoStart,     # does not start Dive at the end
    [switch]$Uninstall
)

function Install-Dive {
    param([string]$Folder, [string]$Version, [string]$Here, [bool]$NoModels, [bool]$NoStart, [bool]$Uninstall)
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'  # with its progress bar, Windows PowerShell downloads many times slower
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $from = 'https://github.com/wxundup/dive/releases/' + $(if ($Version) { "download/$Version" } else { 'latest/download' })
    $keep = 'config.json', 'data', 'models', '.tools'  # yours, or slow to get again

    if ($Folder) { $dir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Folder) }
    elseif ($Uninstall -and $Here -and (Test-Path -LiteralPath (Join-Path $Here '.tools\installed'))) { $dir = $Here }
    else { $dir = Join-Path $env:LOCALAPPDATA 'Programs\Dive' }
    $dir = $dir.TrimEnd('\')
    $tools = Join-Path $dir '.tools'
    $mark = Join-Path $tools 'installed'  # only in a folder this installer made: it may replace and remove what is in there
    $made = Test-Path -LiteralPath $mark
    $exe = Join-Path $dir 'dive.exe'
    $link = Join-Path ([Environment]::GetFolderPath('Programs')) 'Dive.lnk'

    function Say($text) { Write-Host "  $text" }
    function Get-File([string]$from, [string]$to) {
        for ($try = 1; ; $try++) {
            try { Invoke-WebRequest -UseBasicParsing -Uri $from -OutFile $to; return }
            catch { if ($try -ge 3) { throw "Could not download $from. $($_.Exception.Message)" }; Start-Sleep -Seconds (2 * $try) }
        }
    }

    if ($env:OS -ne 'Windows_NT' -or [Environment]::OSVersion.Version.Major -lt 10 -or -not [Environment]::Is64BitOperatingSystem) { throw 'Dive needs 64-bit Windows 10 or 11.' }
    $ours = $dir + '\'
    # python: Dive was written in it before version 1.0
    $running = @(Get-Process -Name dive, python, pythonw -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($ours, [StringComparison]::OrdinalIgnoreCase) })
    if ($running) { throw 'Dive is running. Right-click its icon beside the clock, choose Quit, then run this again.' }

    if ($Uninstall) {
        if (-not $made) { Say "Dive is not installed in $dir."; return }
        Say "This removes $dir with your settings, history, saved commands and reports,"
        Say 'the Start menu entry, and the ChatGPT sign-in and OpenRouter key that Dive stored.'
        if ((Read-Host '  Type yes to go on') -ne 'yes') { Say 'Nothing was removed.'; return }
        Set-Location $env:TEMP
        if (Test-Path -LiteralPath $exe) { Start-Process -FilePath $exe -ArgumentList '--forget-key' -Wait -WindowStyle Hidden }
        $link, (Join-Path $env:LOCALAPPDATA 'Dive\chatgpt.bin'), $dir | Where-Object { Test-Path -LiteralPath $_ } | ForEach-Object { Remove-Item -LiteralPath $_ -Recurse -Force }
        Say 'Dive is removed.'
        return
    }

    Write-Host ''
    Write-Host 'Dive' -ForegroundColor Yellow
    if ($made) { Say "Updating $dir" } else { Say "Installing to $dir" }
    if (-not $made -and (Test-Path -LiteralPath $dir) -and (Get-ChildItem -LiteralPath $dir -Force | Select-Object -First 1)) {
        throw "$dir already holds something that is not an installed Dive. Move it away, or choose another place with -Folder."
    }
    $room = try { (New-Object IO.DriveInfo ([IO.Path]::GetPathRoot($dir))).AvailableFreeSpace / 1GB } catch { 99 }
    $needs = if ($NoModels -or (Test-Path -LiteralPath (Join-Path $dir 'models\parakeet-tdt-0.6b-v2'))) { 0.3 } else { 4 }
    if ($room -lt $needs) { throw ('Dive needs {0} GB of free disk space there, and {1:N1} GB are left.' -f $needs, $room) }

    $new = Join-Path ([IO.Path]::GetTempPath()) ('dive_new_' + [Guid]::NewGuid().ToString('N'))
    $files = Join-Path $new 'files'
    New-Item -ItemType Directory -Path $files | Out-Null
    try {
        if ($Here -and (Test-Path -LiteralPath (Join-Path $Here 'dive.exe') -PathType Leaf)) {
            if ($Here.TrimEnd('\') -eq $dir) { throw 'This is the installed Dive. To update it, run the line from the README.' }
            'dive.exe', 'install.ps1', 'Uninstall.cmd', 'LICENSE', 'LICENSES.txt' | ForEach-Object { Copy-Item -LiteralPath (Join-Path $Here $_) -Destination $files }
        } else {
            Say 'Getting Dive'
            Get-File "$from/dive.zip" "$new\dive.zip"
            Get-File "$from/dive.zip.sha256" "$new\dive.zip.sha256"
            $want = ((Get-Content -LiteralPath "$new\dive.zip.sha256" -Raw) -split '\s+')[0]
            if ((Get-FileHash -LiteralPath "$new\dive.zip" -Algorithm SHA256).Hash -ne $want) { throw 'The download is damaged. Nothing was installed from it. Run the installer again.' }
            Expand-Archive -LiteralPath "$new\dive.zip" -DestinationPath $files
        }
        if (-not (Test-Path -LiteralPath "$files\dive.exe")) { throw 'The download is not complete. Run the installer again.' }
        New-Item -ItemType Directory -Force -Path $tools | Out-Null
        Set-Content -LiteralPath $mark -Value 'Made by install.ps1. An update replaces this folder, except config.json, data and models.'
        Get-ChildItem -LiteralPath $dir -Force | Where-Object { $keep -notcontains $_.Name } | Remove-Item -Recurse -Force
        Get-ChildItem -LiteralPath $tools -Force | Where-Object { $_.Name -ne 'installed' } | Remove-Item -Recurse -Force
        Get-ChildItem -LiteralPath $files -Force | Copy-Item -Destination $dir
    } finally { Remove-Item -LiteralPath $new -Recurse -Force -ErrorAction SilentlyContinue }

    if (-not $NoModels) {
        Say 'Getting the speech models, 1.5 GB the first time. This is the long part'
        $p = Start-Process -FilePath $exe -ArgumentList '--get-models' -NoNewWindow -Wait -PassThru
        if ($p.ExitCode) { throw 'The speech models did not arrive. The lines above say why. Run the installer again to go on from here.' }
    }
    $shell = New-Object -ComObject WScript.Shell
    $s = $shell.CreateShortcut($link)
    $s.TargetPath = $exe
    $s.WorkingDirectory = $dir
    $s.Description = 'Voice control for Windows'
    $s.Save()

    Write-Host ''
    Write-Host 'Dive is ready.' -ForegroundColor Green
    Say 'The small orange dot at the edge of your screen is Dive. Click it, open Settings and connect ChatGPT, Claude or OpenRouter.'
    Say 'Then say "Hey Dive, open Notepad". Next time, start Dive from the Start menu.'
    Say 'To update, run the same command again.'
    if (-not $NoStart) { Start-Process -FilePath $exe -WorkingDirectory $dir }
}

Install-Dive -Folder $Folder -Version $Version -Here $PSScriptRoot -NoModels $NoModels -NoStart $NoStart -Uninstall $Uninstall
