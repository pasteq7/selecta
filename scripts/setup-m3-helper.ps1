$ErrorActionPreference='Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
New-Item -ItemType Directory -Force .local | Out-Null
& rustc --edition 2021 src-tauri/tests/support/m3-helper.rs -o .local/selecta-m3-helper.exe
if ($LASTEXITCODE -ne 0) { throw 'Generated M3 helper build failed' }
