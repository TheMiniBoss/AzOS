# Writes a release as AzOS downloads it: `azos-update.txt` in $list, the programs in $programs.
param([int]$build, [string]$list, [string]$programs)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $list, $programs | Out-Null
$lines = @("build $build")
foreach ($name in 'azos.exe', 'azos-probe.exe', 'azos-rescue.exe') {
    Copy-Item "target/release/$name" $programs
    $lines += "$((Get-FileHash "$programs/$name" -Algorithm SHA256).Hash)  $name"
}
$lines | Set-Content "$list/azos-update.txt" -Encoding ascii
