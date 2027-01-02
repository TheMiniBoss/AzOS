# Writes what the machine has left, for as long as a try runs: the machines of the CI sometimes stop answering in one,
# and their log then ends with these lines.
param([int]$of)
while (Get-Process -Id $of -ErrorAction SilentlyContinue) {
    $free = (Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1KB
    $cpu = (Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor -Filter "Name='_Total'").PercentProcessorTime
    $ours = Get-Process azos, dwm -ErrorAction SilentlyContinue | ForEach-Object { "$($_.Name): $([int]($_.PrivateMemorySize64 / 1MB)) MB, $($_.HandleCount) handles, $([int]$_.CPU) s" }
    [Console]::Out.WriteLine("watch: processor $cpu%, free $([int]$free) MB; $($ours -join '; ')")
    Start-Sleep 3
}
