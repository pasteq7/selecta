$ErrorActionPreference='Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
$cache=Join-Path (Get-Location) '.cache/m2-tools'
New-Item -ItemType Directory -Force $cache | Out-Null
$archive=Join-Path $cache 'MAC_1347_x64.exe'
$expected='2616bc376521ddad26a8517fecf7896f86733c55f5fd615809293a0109be49bb'
if (!(Test-Path -LiteralPath $archive)) { Invoke-WebRequest 'https://monkeysaudio.com/files/MAC_1347_x64.exe' -OutFile $archive }
if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant() -ne $expected) { throw 'Monkey Audio 13.47 test encoder checksum mismatch; do not run it.' }
$sevenZip='C:\Program Files\7-Zip\7z.exe'
if (!(Test-Path -LiteralPath $sevenZip)) { throw '7-Zip is needed only to extract the test encoder.' }
# Never execute the installer or copy DLLs into system directories.
& $sevenZip e $archive 'MAC.exe' '$SYSDIR/MACDll64.dll' "-o$cache/mac" -y
if ($LASTEXITCODE -ne 0) { throw 'Test encoder extraction failed' }
Write-Output (Join-Path $cache 'mac/MAC.exe')
