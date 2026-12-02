$ErrorActionPreference = 'Stop'
$workspace = [IO.Path]::GetFullPath((Split-Path $PSScriptRoot -Parent))
$sandbox = Join-Path $workspace ('.local/cleanup/safety-' + [Guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path "$sandbox/scripts", "$sandbox/src-tauri" -Force
Copy-Item -LiteralPath "$workspace/scripts/clean.ps1" -Destination "$sandbox/scripts/clean.ps1"
'{"identifier":"dev.selecta.a1e48c8e"}' | Set-Content -LiteralPath "$sandbox/src-tauri/tauri.conf.json"
$checks = [Collections.Generic.List[string]]::new()
function Check([bool]$Condition, [string]$Name) { if (-not $Condition) { throw "FAIL: $Name" }; $checks.Add($Name) }
function Put([string]$Relative, [string]$Content = 'generated sentinel') {
    $full = Join-Path $sandbox $Relative
    $null = New-Item -ItemType Directory -Path (Split-Path $full -Parent) -Force
    [IO.File]::WriteAllText($full, $Content)
}
function Profile([string]$Name, [string]$Passed, [int]$Age) {
    Put ".local/profiles/$Name/.selecta-profile" 'dev.selecta.a1e48c8e'
    Put ".local/profiles/$Name/session.lock"
    Put ".local/profiles/$Name/ui-report.json" ('{"passed":' + $Passed + '}')
    (Get-Item -LiteralPath "$sandbox/.local/profiles/$Name/ui-report.json").LastWriteTimeUtc = [DateTime]::UtcNow.AddDays(-$Age)
    Put ".local/profiles/$Name/webview/cache"
    Put ".local/profiles/$Name/thumbnails/cover.png"
    Put ".local/profiles/$Name/generated/Collection UX/test.wav"
    Put ".local/profiles/$Name/library.sqlite3"
}
Profile 'old-pass' 'true' 5
Profile 'new-pass' 'true' 0
Profile 'failed' 'false' 10
Profile 'active' 'true' 8
Profile 'dev' 'true' 12
Put '.local/profiles/old-pass/generated/Collection B/original.zip' 'retained original'
Put '.local/profiles/old-pass/import-staging/recovery.wav' 'retained failure output'
Put '.local/profiles/old-pass/program-output/failed.wav' 'retained failure output'
Put '.local/profiles/unknown/webview/cache'
Put 'src-tauri/target/debug/build/dependency.obj'
Put 'src-tauri/target/debug/.cargo-lock'
Put 'src-tauri/target/release/build/dependency.obj'
Put 'src-tauri/target/release/.cargo-lock'
Put 'src-tauri/target/release/selecta.exe' 'verified runtime sentinel'
Put 'src-tauri/target/release/selecta-mpv.exe' 'verified sidecar sentinel'
$active = [IO.File]::Open("$sandbox/.local/profiles/active/session.lock", 'Open', 'ReadWrite', 'None')
$cargo = [IO.File]::Open("$sandbox/src-tauri/target/release/.cargo-lock", 'Open', 'ReadWrite', 'None')
try {
    & powershell -NoProfile -ExecutionPolicy Bypass -File "$sandbox/scripts/clean.ps1" -KeepSuccessful 1 -BuildCaches -Fixtures > "$sandbox/preview.json"
    Check ($LASTEXITCODE -eq 0) 'preview succeeds'
    Check ((Test-Path -LiteralPath "$sandbox/src-tauri/target/debug/build/dependency.obj") -and (Test-Path -LiteralPath "$sandbox/.local/profiles/old-pass/webview/cache")) 'preview deletes nothing'
    $preview = Get-Content -LiteralPath "$sandbox/preview.json" -Raw | ConvertFrom-Json
    Check (-not $preview.applied -and $preview.bytes -gt 0) 'preview reports planned savings'
    & powershell -NoProfile -ExecutionPolicy Bypass -File "$sandbox/scripts/clean.ps1" -KeepSuccessful 1 -BuildCaches -Fixtures -Apply > "$sandbox/apply.log"
    Check ($LASTEXITCODE -eq 0) 'apply succeeds'
    Check (-not (Test-Path -LiteralPath "$sandbox/src-tauri/target/debug/build")) 'inactive compiler output removed'
    Check ((Test-Path -LiteralPath "$sandbox/src-tauri/target/release/build/dependency.obj")) 'active Cargo output retained'
    Check (-not (Test-Path -LiteralPath "$sandbox/.local/profiles/old-pass/webview") -and -not (Test-Path -LiteralPath "$sandbox/.local/profiles/old-pass/generated/Collection UX")) 'old successful cache and named fixtures removed'
    Check ((Test-Path -LiteralPath "$sandbox/.local/profiles/new-pass/webview/cache") -and (Test-Path -LiteralPath "$sandbox/.local/profiles/dev/webview/cache")) 'recent and development profiles retained'
    Check ((Test-Path -LiteralPath "$sandbox/.local/profiles/failed/webview/cache") -and (Test-Path -LiteralPath "$sandbox/.local/profiles/unknown/webview/cache") -and (Test-Path -LiteralPath "$sandbox/.local/profiles/active/webview/cache")) 'failed unknown and active profiles retained'
    Check ((Get-Content -LiteralPath "$sandbox/.local/profiles/old-pass/generated/Collection B/original.zip" -Raw) -eq 'retained original') 'archive original retained'
    Check ((Test-Path -LiteralPath "$sandbox/.local/profiles/old-pass/import-staging/recovery.wav") -and (Test-Path -LiteralPath "$sandbox/.local/profiles/old-pass/program-output/failed.wav")) 'import and program recovery retained'
    Check ((Test-Path -LiteralPath "$sandbox/.local/profiles/old-pass/library.sqlite3") -and (Test-Path -LiteralPath "$sandbox/.local/profiles/old-pass/ui-report.json")) 'database and report retained'
    Check ((Get-Content -LiteralPath "$sandbox/src-tauri/target/release/selecta.exe" -Raw) -eq 'verified runtime sentinel') 'runtime retained'
} finally { $active.Dispose(); $cargo.Dispose() }

$protected = Join-Path $workspace ('.local/cleanup/protected-' + [Guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $protected
[IO.File]::WriteAllText((Join-Path $protected 'sentinel.txt'), 'outside candidate')
$null = New-Item -ItemType Junction -Path "$sandbox/src-tauri/target/debug/build" -Target $protected
$ErrorActionPreference = 'Continue'
& powershell -NoProfile -ExecutionPolicy Bypass -File "$sandbox/scripts/clean.ps1" -BuildCaches -Apply *> "$sandbox/junction.log"
$junctionExit = $LASTEXITCODE
$ErrorActionPreference = 'Stop'
Check ($junctionExit -ne 0 -and (Test-Path -LiteralPath "$protected/sentinel.txt")) 'junction candidate rejected without touching target'
[IO.Directory]::Delete("$sandbox/src-tauri/target/debug/build")
$null = New-Item -ItemType Directory -Path "$sandbox/.local/profiles/old-pass/webview"
$null = New-Item -ItemType Junction -Path "$sandbox/.local/profiles/old-pass/webview/link" -Target $protected
& powershell -NoProfile -ExecutionPolicy Bypass -File "$sandbox/scripts/clean.ps1" -KeepSuccessful 1 -Apply *> "$sandbox/nested-junction.log"
Check ($LASTEXITCODE -eq 0 -and (Test-Path -LiteralPath "$protected/sentinel.txt") -and (Test-Path -LiteralPath "$sandbox/.local/profiles/old-pass/webview/link")) 'nested junction causes whole candidate to be retained'
[IO.Directory]::Delete("$sandbox/.local/profiles/old-pass/webview/link")
Put 'src-tauri/binaries/selecta-mpv-x86_64-pc-windows-msvc.exe' 'unverified staged tool'
Put '.cache/mpv.exe' 'retained until staging verified'
$ErrorActionPreference = 'Continue'
& powershell -NoProfile -ExecutionPolicy Bypass -File "$sandbox/scripts/clean.ps1" -Downloads -Apply *> "$sandbox/download-guard.log"
$downloadExit = $LASTEXITCODE
$ErrorActionPreference = 'Stop'
Check ($downloadExit -ne 0 -and (Test-Path -LiteralPath "$sandbox/.cache/mpv.exe")) 'unverified staged tool prevents download cleanup'
[pscustomobject]@{passed=$true; count=$checks.Count; checks=$checks.ToArray(); sandbox=$sandbox} | ConvertTo-Json -Depth 4
