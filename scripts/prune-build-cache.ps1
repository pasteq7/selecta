# Cargo keys the app's build output on its package version, so every version bump leaves the
# previous version's incremental cache and build output behind (gigabytes per release), and
# cargo never removes it. When the version changed since the last run, drop the app's own
# output in both profiles. Dependencies stay; the app recompiles after a bump anyway.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$manifest = Join-Path $root 'src-tauri/Cargo.toml'
$target = Join-Path $root 'src-tauri/target'
$stamp = Join-Path $target '.selecta-version'

$match = Select-String -LiteralPath $manifest -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
if (-not $match) { throw 'No package version found in src-tauri/Cargo.toml.' }
$version = $match.Matches[0].Groups[1].Value

$previous = if (Test-Path -LiteralPath $stamp) { (Get-Content -LiteralPath $stamp -Raw).Trim() } else { '' }
if ($previous -eq $version) { exit 0 }

if (Test-Path -LiteralPath $target) {
    Write-Output "Build cache is from $(if ($previous) { $previous } else { 'an unknown version' }); removing stale selecta output for $version."
    foreach ($profileArgs in @(@(), @('--release'))) {
        cargo clean --quiet --manifest-path $manifest -p selecta @profileArgs
        if ($LASTEXITCODE -ne 0) { throw "cargo clean failed with exit code $LASTEXITCODE." }
    }
} else {
    New-Item -ItemType Directory -Path $target -Force | Out-Null
}
Set-Content -LiteralPath $stamp -Value $version -Encoding ascii
