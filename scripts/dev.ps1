$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
$env:SELECTA_PROFILE = Join-Path (Get-Location) '.local/profiles/dev'
npm run tauri -- dev -- --locked
exit $LASTEXITCODE
