$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
$archiveHash = 'f259b5fd4b5c395617c948a4fadcdf55bba1c5282fb7c13e88626b3f71072baf'
$binaryHash = '3ea89fe7a4284b25dff3c72e1bde83e27324c90cfc4a074fe679293d19ee7c85'
$url = 'https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261111/mpv-x86_64-20261111-git-bcde6b93cc.7z'
New-Item -ItemType Directory -Force .cache,src-tauri/binaries | Out-Null
$archive = Join-Path (Get-Location) '.cache/mpv.7z'
if (!(Test-Path -LiteralPath $archive)) { Invoke-WebRequest $url -OutFile $archive }
if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant() -ne $archiveHash) { throw 'mpv archive checksum mismatch. Retained for inspection; no binary staged.' }
# Use Windows' own bsdtar: a Git-for-Windows GNU tar earlier on PATH cannot read .7z.
$tar = Join-Path $env:SystemRoot 'System32\tar.exe'
& $tar -xf $archive -C .cache mpv.exe
if ($LASTEXITCODE -ne 0) { throw 'Windows tar could not extract the pinned mpv archive.' }
$extracted = Join-Path (Get-Location) '.cache/mpv.exe'
if ((Get-FileHash -LiteralPath $extracted -Algorithm SHA256).Hash.ToLowerInvariant() -ne $binaryHash) { throw 'Extracted mpv checksum mismatch.' }
Copy-Item -LiteralPath $extracted -Destination src-tauri/binaries/selecta-mpv-x86_64-pc-windows-msvc.exe
Write-Output 'Pinned Windows x64 mpv staged and verified.'
