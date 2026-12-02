# Checks that this machine can build and run Selecta, and says how to fix anything missing.
# Read-only: it installs nothing and writes nothing. Run it with `npm run doctor`.
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
$script:problems = 0

function Show-Check([string]$name, [bool]$ok, [string]$detail, [string]$fix) {
    if ($ok) { Write-Host ("  [ok]   {0}: {1}" -f $name, $detail) -ForegroundColor Green; return }
    $script:problems++
    Write-Host ("  [FAIL] {0}: {1}" -f $name, $detail) -ForegroundColor Red
    Write-Host ("         Fix: {0}" -f $fix)
}

function Get-ToolVersion([string]$command, [string[]]$arguments) {
    if (-not (Get-Command $command -ErrorAction SilentlyContinue)) { return $null }
    try { return (& $command @arguments 2>$null | Select-Object -First 1) } catch { return $null }
}

Write-Host 'Selecta setup check'

$is64 = [Environment]::Is64BitOperatingSystem -and ($env:PROCESSOR_ARCHITECTURE -ne 'ARM64')
Show-Check 'Windows x64' $is64 ([Environment]::OSVersion.VersionString) 'Selecta supports Windows 10/11 x64 only.'

$node = Get-ToolVersion 'node' @('--version')
$nodeOk = $false
if ($node -match '^v(\d+)\.(\d+)') { $nodeOk = ([int]$Matches[1] -gt 22) -or ([int]$Matches[1] -eq 22 -and [int]$Matches[2] -ge 12) }
Show-Check 'Node.js 22.12+' $nodeOk ($(if ($node) { $node } else { 'not found' })) 'Install the current LTS from https://nodejs.org.'

$cargo = Get-ToolVersion 'cargo' @('--version')
Show-Check 'Rust (rustup)' ([bool]$cargo) ($(if ($cargo) { $cargo } else { 'cargo not found' })) 'Install rustup from https://rustup.rs; the pinned toolchain installs itself on the first build.'

$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$vs = $null
if (Test-Path -LiteralPath $vswhere) {
    $vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null | Select-Object -First 1
}
Show-Check 'Visual Studio C++ Build Tools' ([bool]$vs) ($(if ($vs) { $vs } else { 'MSVC x64 tools not found' })) 'Install "Build Tools for Visual Studio" with the "Desktop development with C++" workload (it includes the Windows SDK).'

$webview = @(
    'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}',
    'HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}',
    'HKCU:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
) | Where-Object { Test-Path $_ }
Show-Check 'WebView2 runtime' ([bool]$webview) ($(if ($webview) { 'installed' } else { 'not found' })) 'Install the Evergreen runtime from https://developer.microsoft.com/microsoft-edge/webview2/ (Windows 11 includes it).'

$tar = Join-Path $env:SystemRoot 'System32\tar.exe'
Show-Check 'Windows tar' (Test-Path -LiteralPath $tar) ($(if (Test-Path -LiteralPath $tar) { $tar } else { 'System32\tar.exe not found' })) 'Use Windows 10 1803+ or Windows 11. `npm run setup` needs its tar to unpack the .7z archive of mpv.'

Show-Check 'node_modules' (Test-Path 'node_modules') ($(if (Test-Path 'node_modules') { 'present' } else { 'missing' })) 'Run `npm ci`.'
$mpv = Test-Path 'src-tauri/binaries/selecta-mpv-x86_64-pc-windows-msvc.exe'
Show-Check 'Bundled mpv' $mpv ($(if ($mpv) { 'staged' } else { 'not staged' })) 'Run `npm run setup` (downloads the pinned build and checks its SHA-256).'

Write-Host ''
if ($script:problems -eq 0) { Write-Host 'All set. Start the app with: npm run desktop:dev' -ForegroundColor Green; exit 0 }
Write-Host ("{0} problem(s) found. Fix them, then run `npm run doctor` again." -f $script:problems) -ForegroundColor Yellow
exit 1
