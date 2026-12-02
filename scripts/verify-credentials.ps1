param([string]$Profile='m5-verified')
$ErrorActionPreference='Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
if($Profile -notmatch '^m5-[a-zA-Z0-9_-]{1,35}$'){throw 'Use an explicit M5 generated profile'}
$profileDir=Join-Path (Get-Location) ".local/profiles/$Profile"
$journey=Get-Content -LiteralPath (Join-Path $profileDir 'journey-report.json') -Raw | ConvertFrom-Json
if(!$journey.passed -or !$journey.native.privacyCompleteContext){throw 'A passing generated journey is required'}
if((Get-Content -LiteralPath (Join-Path $profileDir '.selecta-profile') -Raw) -ne 'dev.selecta.a1e48c8e'){throw 'Profile identity mismatch'}
# Test-only SQLite extraction. No plaintext secret is printed or written.
$code=@'
import sqlite3,json,base64,sys
d=sqlite3.connect(sys.argv[1])
print(json.dumps({'credentials':{p:base64.b64encode(b).decode() for p,b in d.execute('select provider,encrypted from provider_credentials')},'models':[json.loads(j)['model'] for (j,) in d.execute('select json from provider_configs')],'active':d.execute("select value from settings_meta where key='active_provider'").fetchone()[0]}))
'@
$json=$code | & python - (Join-Path $profileDir 'preferences.sqlite3')
if($LASTEXITCODE -ne 0){throw 'Cannot read the generated credential test database'}
$material=$json | ConvertFrom-Json
Add-Type -AssemblyName System.Security
$results=@{}
foreach($provider in @('openai','gemini')){
 $entropy=[Text.Encoding]::UTF8.GetBytes("dev.selecta.a1e48c8e|$provider|$($journey.native.profile)")
 $encrypted=[Convert]::FromBase64String($material.credentials.$provider)
 $clear=[Security.Cryptography.ProtectedData]::Unprotect($encrypted,$entropy,[Security.Cryptography.DataProtectionScope]::CurrentUser)
 try{$results[$provider]=[Text.Encoding]::UTF8.GetString($clear) -ceq "dummy-$provider-isolated-secret"}finally{[Array]::Clear($clear,0,$clear.Length)}
}
$report=[ordered]@{passed=($results.openai -and $results.gemini -and $material.active -eq 1 -and @($material.models | Where-Object {$_ -ne 'stub-model'}).Count -eq 0);separateProcessDpapiDecrypt=$results;selectedProvider='openai';allModelsRestored=(@($material.models | Where-Object {$_ -ne 'stub-model'}).Count -eq 0);qualification='Separate Windows PowerShell process reads only a passing M5 generated profile, compares dummy credentials in memory and emits booleans. No plaintext keys are written or returned.'}
$report | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $profileDir 'credential-reopen-report.json') -Encoding utf8
$report | ConvertTo-Json -Depth 4
if(!$report.passed){throw 'Generated credential/config reopen verification failed'}
