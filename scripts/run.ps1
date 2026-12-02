param([string]$Profile = 'verification')
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
if ($Profile -notmatch '^[a-zA-Z0-9_-]{1,40}$') { throw 'Use a simple isolated profile name.' }
$env:SELECTA_PROFILE = Join-Path (Get-Location) ".local/profiles/$Profile"
Start-Process -FilePath (Join-Path (Get-Location) 'src-tauri/target/release/selecta.exe') -WorkingDirectory (Get-Location) -WindowStyle Normal
