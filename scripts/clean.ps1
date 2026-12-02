param(
    [switch]$Apply,
    [switch]$BuildCaches,
    [switch]$Downloads,
    [switch]$Fixtures,
    [switch]$DevScratch,
    [switch]$Inventory,
    [ValidateRange(0, 100)][int]$KeepSuccessful = 3,
    [string[]]$KeepProfile = @()
)
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath((Split-Path $PSScriptRoot -Parent))
$identity = 'dev.selecta.a1e48c8e'
if ((Get-Content -LiteralPath "$root/src-tauri/tauri.conf.json" -Raw | ConvertFrom-Json).identifier -ne $identity) {
    throw 'This cleanup command only supports the independent Selecta workspace.'
}

# Enumeration never follows junctions/symlinks. FileInfo values come from directory enumeration.
if (-not ('SelectaCleanupTree' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Collections.Generic;
public sealed class SelectaCleanupStats {
    public long Bytes, Files, Links, Archives;
    public Dictionary<string,long> Groups = new Dictionary<string,long>();
}
public static class SelectaCleanupTree {
    public static SelectaCleanupStats Measure(string root, int depth) {
        var result = new SelectaCleanupStats();
        var pending = new Stack<DirectoryInfo>();
        var entry = new DirectoryInfo(root);
        if (!entry.Exists) {
            var file = new FileInfo(root);
            if (file.Exists) {
                if ((file.Attributes & FileAttributes.ReparsePoint) != 0) result.Links++;
                else { result.Bytes = file.Length; result.Files = 1; }
            }
            return result;
        }
        if ((entry.Attributes & FileAttributes.ReparsePoint) != 0) { result.Links++; return result; }
        pending.Push(entry);
        while (pending.Count > 0) {
            foreach (var item in pending.Pop().EnumerateFileSystemInfos()) {
                if ((item.Attributes & FileAttributes.ReparsePoint) != 0) { result.Links++; continue; }
                if ((item.Attributes & FileAttributes.Directory) != 0) { pending.Push((DirectoryInfo)item); continue; }
                var file = (FileInfo)item;
                result.Bytes += file.Length; result.Files++;
                if (file.Extension.Equals(".zip", StringComparison.OrdinalIgnoreCase) ||
                    file.Extension.Equals(".7z", StringComparison.OrdinalIgnoreCase)) result.Archives++;
                if (depth > 0) {
                    var parts = file.FullName.Substring(root.Length + 1).Split(Path.DirectorySeparatorChar);
                    var key = String.Join("/", parts, 0, Math.Min(depth, Math.Max(1, parts.Length - 1)));
                    long previous; result.Groups.TryGetValue(key, out previous);
                    result.Groups[key] = previous + file.Length;
                }
            }
        }
        return result;
    }
}
'@
}

function Assert-WorkspacePath([string]$Path) {
    $full = [IO.Path]::GetFullPath($Path)
    if (-not $full.StartsWith($root + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Path is outside the workspace: $full"
    }
    for ($check = $full; $check.Length -ge $root.Length; $check = [IO.Path]::GetDirectoryName($check)) {
        if ((Test-Path -LiteralPath $check) -and ((Get-Item -LiteralPath $check -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw "Refusing reparse point: $check"
        }
    }
    return $full
}

function Get-Sha256([string]$Path) {
    $stream = [IO.File]::OpenRead($Path)
    $algorithm = [Security.Cryptography.SHA256]::Create()
    try { return ([BitConverter]::ToString($algorithm.ComputeHash($stream))).Replace('-', '').ToLowerInvariant() }
    finally { $algorithm.Dispose(); $stream.Dispose() }
}

$locks = [Collections.Generic.List[IDisposable]]::new()
$plan = [Collections.Generic.List[object]]::new()
$skipped = [Collections.Generic.List[object]]::new()
$retained = [Collections.Generic.List[string]]::new()
function Hold-Lock([string]$Path) {
    $full = Assert-WorkspacePath $Path
    if (-not (Test-Path -LiteralPath $full -PathType Leaf)) { return $false }
    try {
        $handle = [IO.File]::Open($full, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
        $locks.Add($handle)
        return $true
    } catch [IO.IOException] { return $false }
}
function Add-Candidate([string]$Relative, [string]$Kind, [switch]$AllowArchives) {
    $full = Assert-WorkspacePath (Join-Path $root $Relative)
    if (-not (Test-Path -LiteralPath $full)) { return }
    $stats = [SelectaCleanupTree]::Measure($full, 0)
    if ($stats.Links -gt 0 -or ($stats.Archives -gt 0 -and -not $AllowArchives)) {
        $skipped.Add([pscustomobject]@{path=$Relative; reason='Contains reparse points or retained archives'})
        return
    }
    $plan.Add([pscustomobject]@{path=$Relative; kind=$Kind; bytes=$stats.Bytes; files=$stats.Files})
}

try {
    if ($Inventory) {
        $stats = [SelectaCleanupTree]::Measure($root, 3)
        $groups = @($stats.Groups.GetEnumerator() | Sort-Object Value -Descending | ForEach-Object {
            [pscustomobject]@{path=$_.Key; bytes=$_.Value}
        })
        [pscustomobject]@{bytes=$stats.Bytes; files=$stats.Files; linksSkipped=$stats.Links; groups=$groups} | ConvertTo-Json -Depth 5
        return
    }

    # Lock files stay in place, blocking a concurrent Cargo invocation while its artifacts are removed.
    if ($BuildCaches) {
        foreach ($mode in @('debug', 'release')) {
            $base = "src-tauri/target/$mode"
            $available = $true
            foreach ($name in @('.cargo-lock', '.cargo-build-lock', '.cargo-artifact-lock')) {
                $path = Join-Path $root "$base/$name"
                if ((Test-Path -LiteralPath $path) -and -not (Hold-Lock $path)) { $available = $false }
            }
            if (-not $available) { $skipped.Add([pscustomobject]@{path=$base; reason='Cargo is active or its lock is unavailable'}); continue }
            foreach ($name in @('build', 'incremental', 'deps', '.fingerprint', 'examples', 'selecta.pdb', 'selecta.d')) {
                Add-Candidate "$base/$name" 'compiler'
            }
        }
    }

    $profiles = Assert-WorkspacePath (Join-Path $root '.local/profiles')
    $successful = [Collections.Generic.List[object]]::new()
    if (Test-Path -LiteralPath $profiles) {
        foreach ($profile in Get-ChildItem -LiteralPath $profiles -Directory -Force) {
            if ($profile.Name -in (@('dev', 'verification') + $KeepProfile)) { $retained.Add($profile.Name); continue }
            if ($profile.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
            $marker = Join-Path $profile.FullName '.selecta-profile'
            if (-not (Test-Path -LiteralPath $marker)) { continue }
            $null = Assert-WorkspacePath $marker
            if ((Get-Content -LiteralPath $marker -Raw).Trim() -ne $identity) { continue }
            $reports = @(Get-ChildItem -LiteralPath $profile.FullName -File -Filter '*-report.json')
            $passed = $false; $failed = $false; $latest = [DateTime]::MinValue
            foreach ($report in $reports) {
                $null = Assert-WorkspacePath $report.FullName
                try { $result = Get-Content -LiteralPath $report.FullName -Raw | ConvertFrom-Json } catch { $failed = $true; continue }
                if ($result.passed -eq $false) { $failed = $true }
                if ($result.passed -eq $true) { $passed = $true }
                if ($report.LastWriteTimeUtc -gt $latest) { $latest = $report.LastWriteTimeUtc }
            }
            if ($failed -or -not $passed) { $skipped.Add([pscustomobject]@{path=".local/profiles/$($profile.Name)"; reason='Failed or no successful native report'}); continue }
            $successful.Add([pscustomobject]@{name=$profile.Name; modified=$latest})
        }
    }
    $ordered = @($successful | Sort-Object modified -Descending)
    foreach ($profile in @($ordered | Select-Object -First $KeepSuccessful)) { $retained.Add($profile.name) }
    foreach ($profile in @($ordered | Select-Object -Skip $KeepSuccessful)) {
        $base = ".local/profiles/$($profile.name)"
        if (-not (Hold-Lock (Join-Path $root "$base/session.lock"))) {
            $skipped.Add([pscustomobject]@{path=$base; reason='Profile is active or its lock is unavailable'}); continue
        }
        foreach ($name in @('webview', 'thumbnails')) { Add-Candidate "$base/$name" 'test-cache' }
        if ($Fixtures) {
            # Only these named, reproducible fixture generators are covered. Import/program trees are excluded.
            foreach ($name in @('Benchmark 50000', 'Collection A', 'Collection B', 'Collection UX')) {
                Add-Candidate "$base/generated/$name" 'generated-fixture'
            }
        }
    }
    # Opt-in: the dev profile is otherwise never pruned. Only import recovery copies and program
    # scratch output go (they may hold generated ZIPs), never the library, previews or thumbnails.
    if ($DevScratch) {
        $dev = '.local/profiles/dev'
        if (Test-Path -LiteralPath (Join-Path $root $dev)) {
            if (Hold-Lock (Join-Path $root "$dev/session.lock")) {
                foreach ($name in @('import-staging', 'program-output')) { Add-Candidate "$dev/$name" 'dev-scratch' -AllowArchives }
            } else { $skipped.Add([pscustomobject]@{path=$dev; reason='Dev profile is active or its lock is unavailable'}) }
        }
    }
    if ($Downloads) {
        $staged =Assert-WorkspacePath (Join-Path $root 'src-tauri/binaries/selecta-mpv-x86_64-pc-windows-msvc.exe')
        if ((Test-Path -LiteralPath $staged) -and (Get-Sha256 $staged) -eq '3ea89fe7a4284b25dff3c72e1bde83e27324c90cfc4a074fe679293d19ee7c85') {
            Add-Candidate '.cache/mpv.exe' 'duplicate-download'
            Add-Candidate '.cache/mpv.7z' 'pinned-tool-download' -AllowArchives
        } else { throw 'Keep the cached mpv download until the pinned staged binary is verified.' }
    }

    $bytes = [long](($plan | Measure-Object -Property bytes -Sum).Sum)
    $summary = [ordered]@{applied=[bool]$Apply; bytes=$bytes; candidates=@($plan.ToArray()); retainedProfiles=@($retained.ToArray()); skipped=@($skipped.ToArray())}
    if (-not $Apply) {
        $summary | ConvertTo-Json -Depth 6
        return
    }

    $logDir = Assert-WorkspacePath (Join-Path $root '.local/cleanup')
    New-Item -ItemType Directory -Path $logDir -Force | Out-Null
    $journal = Join-Path $logDir ("cleanup-{0}.json" -f (Get-Date -Format 'yyyyMMdd-HHmmss-fff'))
    $summary.completed = @()
    $summary | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $journal -Encoding utf8
    foreach ($item in $plan) {
        $full = Assert-WorkspacePath (Join-Path $root $item.path)
        $check = [SelectaCleanupTree]::Measure($full, 0)
        if ($check.Links -gt 0 -or $check.Bytes -ne $item.bytes -or $check.Files -ne $item.files) {
            throw "Candidate changed after planning; retained: $($item.path)"
        }
        Write-Output "Removing $($item.path) ($($item.bytes) bytes)"
        Remove-Item -LiteralPath $full -Recurse -Force
        $summary.completed += $item.path
        $summary | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $journal -Encoding utf8
    }
    Write-Output "Cleanup completed: $bytes bytes of files removed; journal: $journal"
} finally {
    foreach ($handle in $locks) { $handle.Dispose() }
}
