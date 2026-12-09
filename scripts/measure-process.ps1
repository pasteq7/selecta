param([string]$Profile = 'm1-verification', [string]$Phase = 'settled', [ValidateRange(2,30)][int]$Seconds = 5)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
if ($Profile -notmatch '^[a-zA-Z0-9_-]{1,40}$' -or $Phase -notmatch '^[a-zA-Z0-9_-]{1,40}$') { throw 'Use simple profile/phase names.' }
$exe = Join-Path (Get-Location) 'src-tauri/target/release/selecta.exe'
$appProcesses = @(Get-CimInstance Win32_Process -Filter "Name='selecta.exe'" | Where-Object ExecutablePath -EQ $exe)
if ($appProcesses.Count -ne 1) { throw 'Run exactly one instance of this repository build for this measurement.' }
$profileDir = Join-Path (Get-Location) ".local/profiles/$Profile"
if ((Get-Content -LiteralPath (Join-Path $profileDir '.selecta-profile') -Raw) -ne 'dev.selecta.a1e48c8e') { throw 'Profile identity mismatch.' }
$children = @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe' OR Name='selecta-mpv.exe'")
$ids = @($appProcesses[0].ProcessId)
do { $found = @($children | Where-Object { $_.ParentProcessId -in $ids -and $_.ProcessId -notin $ids }); $ids += @($found.ProcessId) } while ($found.Count -gt 0)
$ids = @($ids | Select-Object -Unique)
$before = @{}
foreach ($process in (Get-Process -Id $ids -ErrorAction SilentlyContinue)) { $before[$process.Id] = $process.TotalProcessorTime.TotalSeconds }
$watch = [Diagnostics.Stopwatch]::StartNew()
Start-Sleep -Seconds $Seconds
$cpuSeconds = 0.0
foreach ($process in (Get-Process -Id $ids -ErrorAction SilentlyContinue)) { if ($before.ContainsKey($process.Id)) { $cpuSeconds += $process.TotalProcessorTime.TotalSeconds - $before[$process.Id] } }
$elapsed = $watch.Elapsed.TotalSeconds
# Direct PSAPI counters work when WMI performance-counter instances are unavailable.
# https://learn.microsoft.com/windows/win32/api/psapi/ns-psapi-process_memory_counters_ex2
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.ComponentModel;
public static class SelectaProcessMemory {
 [StructLayout(LayoutKind.Sequential)] public struct Counters {
  public uint cb,PageFaultCount;
  public UIntPtr PeakWorkingSetSize,WorkingSetSize,QuotaPeakPagedPoolUsage,QuotaPagedPoolUsage,QuotaPeakNonPagedPoolUsage,QuotaNonPagedPoolUsage,PagefileUsage,PeakPagefileUsage,PrivateUsage,PrivateWorkingSetSize;
  public ulong SharedCommitUsage;
 }
 [DllImport("kernel32.dll",SetLastError=true)] static extern IntPtr OpenProcess(uint access,bool inherit,int id);
 [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
 [DllImport("psapi.dll",SetLastError=true)] static extern bool GetProcessMemoryInfo(IntPtr process,ref Counters counters,uint size);
 public static Counters Read(int id) {
  var handle=OpenProcess(0x1000,false,id);
  if(handle==IntPtr.Zero)throw new Win32Exception(Marshal.GetLastWin32Error());
  try{var result=new Counters();result.cb=(uint)Marshal.SizeOf(typeof(Counters));if(!GetProcessMemoryInfo(handle,ref result,result.cb))throw new Win32Exception(Marshal.GetLastWin32Error());return result;}finally{CloseHandle(handle);}
 }
}
'@
$memory = @(foreach($processId in $ids){$c=[SelectaProcessMemory]::Read($processId);[pscustomobject]@{id=$processId;privateWorkingSetBytes=$c.PrivateWorkingSetSize.ToUInt64();privateBytes=$c.PrivateUsage.ToUInt64();workingSetBytes=$c.WorkingSetSize.ToUInt64()}})
$tree = @($appProcesses) + @($children | Where-Object ProcessId -In $ids)
$report = [ordered]@{
    phase = $Phase
    sampledAtUtc = [DateTime]::UtcNow.ToString('O')
    cpuIntervalSeconds = $elapsed
    logicalProcessors = [Environment]::ProcessorCount
    # Share of one logical processor: the unit PERFORMANCE.md quotes.
    cpuPercentOfOneCore = 100.0 * $cpuSeconds / $elapsed
    # Share of all logical processors: the unit Task Manager shows.
    cpuPercentOfWholeCpu = 100.0 * $cpuSeconds / $elapsed / [Environment]::ProcessorCount
    privateWorkingSetBytes = ($memory | Measure-Object privateWorkingSetBytes -Sum).Sum
    privateBytes = ($memory | Measure-Object PrivateBytes -Sum).Sum
    workingSetBytes = ($memory | Measure-Object workingSetBytes -Sum).Sum
    processCount = $memory.Count
    processes = @($tree | Select-Object ProcessId,ParentProcessId,Name,ExecutablePath)
    memoryCounters = $memory
    qualification = 'One CPU interval and subsequent memory snapshot; full measured own-app tree including WebView2 and mpv when present. Process churn during the interval is not a steady-state benchmark.'
}
$output = Join-Path $profileDir "process-$Phase.json"
$report | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $output -Encoding utf8
$report | ConvertTo-Json -Depth 5
