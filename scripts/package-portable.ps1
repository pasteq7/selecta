# Packages the last `npm run desktop:build` (or desktop:installer) output as a portable zip in
# .local/portable. Its portable.txt marker keeps the app's data in a `profile` folder next to
# Selecta.exe instead of %LOCALAPPDATA%.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$release = Join-Path $root 'src-tauri/target/release'
$version = (Get-Content (Join-Path $root 'src-tauri/tauri.conf.json') -Raw | ConvertFrom-Json).version
$name = "Selecta-$version-portable-x64"
$out = Join-Path $root '.local/portable'
$stage = Join-Path $out $name
$zip = Join-Path $out "$name.zip"

foreach ($exe in 'selecta.exe', 'selecta-mpv.exe') {
    if (-not (Test-Path (Join-Path $release $exe))) { throw "Missing $exe; run npm run desktop:build first." }
}
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
if (Test-Path $zip) { Remove-Item $zip -Force }
if (Test-Path "$zip.sig") { Remove-Item "$zip.sig" -Force }
New-Item -ItemType Directory -Force (Join-Path $stage 'licenses/mpv') | Out-Null

Copy-Item (Join-Path $release 'selecta.exe') (Join-Path $stage 'Selecta.exe')
Copy-Item (Join-Path $release 'selecta-mpv.exe') $stage
Copy-Item (Join-Path $root 'third-party/mpv/*') (Join-Path $stage 'licenses/mpv')
Copy-Item (Join-Path $root 'LICENSE*') (Join-Path $stage 'licenses') -ErrorAction SilentlyContinue
@'
Selecta (portable, pre-release build)

Run Selecta.exe. Your library, settings and caches are kept in the "profile"
folder created next to it; move or delete that folder to move or reset the app.
Keep selecta-mpv.exe in the same folder (it is the bundled player).
Selecta updates itself (Settings > Updates): it downloads the new version,
checks its signature and swaps the files in when you quit. If this folder is
read-only, it only tells you; then quit Selecta, extract the new zip here and
replace the files. Your profile folder is always kept, and its databases are
backed up when a new version first starts.
Requires the Microsoft Edge WebView2 Runtime (included with Windows 11).
mpv is GPL-licensed; see licenses/mpv.
'@ | Set-Content (Join-Path $stage 'README.txt') -Encoding utf8
@'
This file makes Selecta portable: it keeps its data in the "profile" folder
next to Selecta.exe instead of %LOCALAPPDATA%. Keep it with Selecta.exe.
'@ | Set-Content (Join-Path $stage 'portable.txt') -Encoding utf8

Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip
Write-Output $zip
