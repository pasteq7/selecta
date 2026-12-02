$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
$env:SELECTA_PROFILE = Join-Path (Get-Location) '.local/profiles/dev'
npm run tauri -- dev --config src-tauri/tauri.harness.conf.json -- --locked --features harness
exit $LASTEXITCODE
