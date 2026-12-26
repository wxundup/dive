# Builds dive.exe and packs the files of a release into dist: Dive-Setup.exe, which installs itself with a double click, and dive.zip for many PCs, each with its checksum.
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
# What is inside dive.exe keeps its licenses: our own notes first, then the texts that come with each crate
$all = cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc | Out-String | ConvertFrom-Json
$used = cargo tree -p dive -e normal --target x86_64-pc-windows-msvc --prefix none --format '{p}' | ForEach-Object { ($_ -split ' ')[0..1] -join ' ' } | Sort-Object -Unique
$texts = [ordered]@{}
foreach ($p in $all.packages | Where-Object { $_.source -and $used -contains "$($_.name) v$($_.version)" } | Sort-Object name) {
    $found = Get-ChildItem -LiteralPath (Split-Path $p.manifest_path) -File | Where-Object { $_.Name -match '^(licen[sc]e|copying|notice|unlicense)' }
    $text = if ($found) { ($found | ForEach-Object { [IO.File]::ReadAllText($_.FullName).Trim() }) -join "`n`n" } else { "License: $($p.license). $($p.repository)" }
    if (-not $texts.Contains($text)) { $texts[$text] = @() }
    $texts[$text] += "$($p.name) $($p.version)"
}
$own = [IO.File]::ReadAllText("$PSScriptRoot\LICENSES.txt").TrimEnd()
$rest = ($texts.GetEnumerator() | ForEach-Object { "`n== $($_.Value -join ', ')`n$($_.Key)`n" }) -join ''

$dist = (New-Item -ItemType Directory -Force -Path dist).FullName
$stage = Join-Path $dist 'files'
if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
New-Item -ItemType Directory -Path $stage | Out-Null
[IO.File]::WriteAllText("$stage\LICENSES.txt", "$own`n$rest")
$env:DIVE_LICENSES = "$stage\LICENSES.txt"  # the installer carries them
try { cargo build --release --locked -p dive } finally { Remove-Item Env:DIVE_LICENSES }
if ($LASTEXITCODE) { throw 'The build failed.' }
Copy-Item target\release\dive.exe, install.ps1, Install.cmd, Uninstall.cmd, LICENSE -Destination $stage
Compress-Archive -Path "$stage\*" -DestinationPath "$dist\dive.zip" -Force
Copy-Item target\release\dive.exe -Destination "$dist\Dive-Setup.exe"
'dive.zip', 'Dive-Setup.exe' | ForEach-Object { "$((Get-FileHash "$dist\$_" -Algorithm SHA256).Hash.ToLower())  $_" | Set-Content -Encoding ascii "$dist\$_.sha256" }
Get-ChildItem $dist -File | ForEach-Object { '{0}  {1:N1} MB' -f $_.Name, ($_.Length / 1MB) }
