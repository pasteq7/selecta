# Prints a hash of the Rust dependencies for the CI and release build caches: Cargo.lock and the
# toolchain, with Selecta's own version blanked so a release bump does not throw the cache away.
# In GitHub Actions it also writes `hash=` to the step output.
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
$lock = (Get-Content src-tauri/Cargo.lock -Raw) -replace '(?m)^(name = "selecta"\r?\nversion = )"[^"]*"', '$1""'
$text = ($lock + (Get-Content rust-toolchain.toml -Raw)) -replace '\r\n', "`n"
$sha = [Security.Cryptography.SHA256]::Create()
$hash = -join ($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($text)) | ForEach-Object { $_.ToString('x2') })
if ($env:GITHUB_OUTPUT) { "hash=$hash" | Out-File -Append -Encoding utf8 $env:GITHUB_OUTPUT }
$hash
