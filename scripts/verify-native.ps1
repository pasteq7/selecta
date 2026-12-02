param([ValidateSet('journey','restore','scale','ui','collection','artwork','hotkeys','hotkeys-restore')][string]$Mode='journey',[string]$Profile='m5-journey')
$ErrorActionPreference='Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
if($Profile -notmatch '^[a-zA-Z0-9_-]{1,40}$'){throw 'Use a simple isolated profile name'}
$profileDir=Join-Path (Get-Location) ".local/profiles/$Profile"
$exe=Join-Path (Get-Location) 'src-tauri/target/release/selecta.exe'
$previousProfile=$env:SELECTA_PROFILE
$previousMode=$env:SELECTA_VERIFY_MODE
$previousStarted=$env:SELECTA_VERIFY_STARTED
try{
 $startedAt=[DateTime]::UtcNow
 $env:SELECTA_PROFILE=$profileDir
 $env:SELECTA_VERIFY_MODE=$Mode
 $env:SELECTA_VERIFY_STARTED=[DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds().ToString()
 $process=Start-Process -FilePath $exe -WorkingDirectory (Get-Location) -WindowStyle Hidden -PassThru
}finally{$env:SELECTA_PROFILE=$previousProfile;$env:SELECTA_VERIFY_MODE=$previousMode;$env:SELECTA_VERIFY_STARTED=$previousStarted}
$previousPhase=''
$measured=$false
$watch=[Diagnostics.Stopwatch]::StartNew()
while(!$process.HasExited){
 if($watch.Elapsed.TotalSeconds -gt 900){throw "Verification exceeded 15 minutes. Own process ID: $($process.Id)"}
 $progress=Join-Path $profileDir 'verification-progress.json'
 if((Test-Path -LiteralPath $progress) -and (Get-Item -LiteralPath $progress).LastWriteTimeUtc -ge $startedAt){try{$phase=(Get-Content -LiteralPath $progress -Raw | ConvertFrom-Json).phase;if($phase -ne $previousPhase){Write-Output $phase;$previousPhase=$phase};if($phase -eq 'settled-process-measurement' -and !$measured){$measured=$true;Start-Sleep -Seconds 4;& (Join-Path $PSScriptRoot 'measure-process.ps1') -Profile $Profile -Phase "m5-$Mode-settled" -Seconds 5 | Out-Null;Write-Output 'Process-tree measurement saved'}}catch{Write-Output "Measurement/progress: $_"}}
 Start-Sleep -Milliseconds 700
 $process.Refresh()
}
$report=Join-Path $profileDir "$Mode-report.json"
if(!(Test-Path -LiteralPath $report)){throw "No report from native application; exit $($process.ExitCode)"}
if((Get-Item -LiteralPath $report).LastWriteTimeUtc -lt $startedAt){throw 'Native application did not write a fresh report'}
$result=Get-Content -LiteralPath $report -Raw | ConvertFrom-Json
[pscustomobject]@{mode=$Mode;passed=$result.passed;elapsedMs=$result.elapsedMs;error=$result.error;report=$report} | ConvertTo-Json
if(!$result.passed){throw "Native verification failed: $($result.error)"}
