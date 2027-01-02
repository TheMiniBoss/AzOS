# Writes in the Notes of AzOS, saves with the dialog of Windows, and starts AzOS again to find the tabs as they were.
$ErrorActionPreference = 'Stop'
Start-Process pwsh -ArgumentList '-NoProfile', '-File', '.github/watch.ps1', $PID -NoNewWindow
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -Name Try -Namespace AzOS -MemberDefinition @'
[DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, System.UIntPtr extra);
[DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(System.IntPtr window, out uint process);
[DllImport("user32.dll")] public static extern bool SetWindowPos(System.IntPtr window, System.IntPtr after, int x, int y, int w, int h, uint how);
'@

function Save-Screen($file) {
    $size = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = New-Object System.Drawing.Bitmap $size.Width, $size.Height
    [System.Drawing.Graphics]::FromImage($picture).CopyFromScreen($size.Location, [System.Drawing.Point]::Empty, $size.Size)
    $picture.Save((Join-Path (Resolve-Path target) $file))
    # Also in the log, small, for whoever reads the run without its artifacts.
    $bytes = New-Object System.IO.MemoryStream
    $picture.Save($bytes, [System.Drawing.Imaging.ImageFormat]::Jpeg)
    $text = [Convert]::ToBase64String($bytes.ToArray())
    Write-Host "::group::$file"
    for ($i = 0; $i -lt $text.Length; $i += 4000) { Write-Host "jpg:$($text.Substring($i, [Math]::Min(4000, $text.Length - $i)))" }
    Write-Host '::endgroup::'
}

$starts = 0
function Open-Notes {
    # One for each start: the first one may say why nothing was kept.
    $script:log = "target/azos-notes-log-$((++$script:starts)).txt"
    $script:azos = Start-Process target/release/azos.exe -PassThru -NoNewWindow -RedirectStandardError $log
    Start-Sleep 15
    foreach ($up in 0, 2) { [AzOS.Try]::keybd_event(0x5B, 0, $up, [UIntPtr]::Zero) }
    Start-Sleep 3
    [System.Windows.Forms.SendKeys]::SendWait('notes')
    Start-Sleep 2
    Save-Screen 'azos-notes-search.png'
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    Start-Sleep 5
    $window = [AzOS.Try]::GetForegroundWindow()
    [uint32]$process = 0
    [AzOS.Try]::GetWindowThreadProcessId($window, [ref]$process) | Out-Null
    if ($process -ne $azos.Id) { Save-Screen 'azos-notes-none.png'; Get-Content $log; throw 'The Notes of AzOS did not open' }
    [AzOS.Try]::SetWindowPos($window, 0, 20, 40, 900, 620, 0x14) | Out-Null
    Start-Sleep 2
}
function Type-Keys($keys) { [System.Windows.Forms.SendKeys]::SendWait($keys); Start-Sleep 2 }
# Waits for what a slow machine does late.
function Comes($what) {
    for ($i = 0; $i -lt 40; $i++) {
        if (& $what) { return $true }
        Start-Sleep -Milliseconds 500
    }
    $false
}
function Holds($text) { Comes { (Test-Path $file) -and [IO.File]::ReadAllText($file) -eq $text } }
$wrong = @()
function Check($what, $right) {
    Write-Host "${what}: $right"
    if (-not $right) { $script:wrong += $what }
}

$documents = [Environment]::GetFolderPath('MyDocuments')
$file = "$documents/azos try.txt"
$kept = "$env:APPDATA/AzOS/notes.json"
Remove-Item $file, $kept -ErrorAction SilentlyContinue

Open-Notes
Type-Keys 'first line{ENTER}second'
Save-Screen 'azos-notes.png'
$notes = [AzOS.Try]::GetForegroundWindow()
Type-Keys '^s'
Check 'asked where to save' (Comes { [AzOS.Try]::GetForegroundWindow() -notin $notes, 0 })
Start-Sleep 2
Save-Screen 'azos-notes-dialog.png'
Type-Keys ($file -replace '/', '\')
Type-Keys '{ENTER}'
Check 'saved' (Holds "first line`r`nsecond")
Type-Keys ' more'
Type-Keys '^s'
Check 'saved again without a question' (Holds "first line`r`nsecond more")

[IO.File]::WriteAllText($file, 'from elsewhere')
Type-Keys '!'
Type-Keys '^s'
Save-Screen 'azos-notes-over.png'
Check 'asked before writing over' ([IO.File]::ReadAllText($file) -eq 'from elsewhere')
Type-Keys '{ESC}'

Type-Keys '^n'
Type-Keys 'a draft'
Start-Sleep 2
# What is on the disk, for the day it is not what was typed.
Get-ChildItem "$kept*" | ForEach-Object { Write-Host "$($_.Name), $($_.LastWriteTime.ToString('HH:mm:ss')): $(Get-Content $_ -Raw)" }
Write-Host "now $(Get-Date -Format HH:mm:ss)"
Stop-Process $azos -Force
Start-Sleep 3
Open-Notes
Save-Screen 'azos-notes-back.png'
$tabs = (Get-Content $kept -Raw | ConvertFrom-Json).app.tabs
Check 'kept the draft' (@($tabs | Where-Object { $_[4] -eq 'a draft' }).Count -eq 1)
Type-Keys ' goes on'
Start-Sleep 2
$tabs = (Get-Content $kept -Raw | ConvertFrom-Json).app.tabs
Check 'came back to it' (@($tabs | Where-Object { $_[4] -match 'goes on' -and $_[4] -match 'a draft' }).Count -eq 1)

$said = Get-Content 'target/azos-notes-log-*.txt'
$said
$failed = $azos.HasExited -or $said
Stop-Process $azos -Force -ErrorAction SilentlyContinue
Remove-Item $file, $kept -ErrorAction SilentlyContinue
if ($failed) { throw 'AzOS did not stay open without an error' }
if ($wrong) { throw "Notes went wrong: $($wrong -join ', ')" }
