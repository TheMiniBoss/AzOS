# Writes what the machine has left, every second, until it is stopped.
while ($true) {
    $os = Get-CimInstance Win32_OperatingSystem
    $cpu = (Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor -Filter "Name='_Total'").PercentProcessorTime
    $top = Get-Process | Sort-Object WorkingSet64 -Descending | Select-Object -First 3 | ForEach-Object { "$($_.Name)=$([int]($_.WorkingSet64 / 1MB))" }
    $ours = Get-Process azos, dwm -ErrorAction SilentlyContinue | ForEach-Object { "$($_.Name):ws=$([int]($_.WorkingSet64 / 1MB)),private=$([int]($_.PrivateMemorySize64 / 1MB)),handles=$($_.HandleCount),threads=$($_.Threads.Count),cpu=$([int]$_.CPU)" }
    [Console]::Out.WriteLine("watch cpu=$cpu free=$([int]($os.FreePhysicalMemory / 1KB)) commit=$([int]($os.FreeVirtualMemory / 1KB)) $($ours -join ' ') top $($top -join ' ')")
    Start-Sleep 1
}
