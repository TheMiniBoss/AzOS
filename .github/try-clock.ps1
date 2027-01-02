# Starts AzOS with a timer and an alarm of its Clock, waits for both to ring, and stops them.
$ErrorActionPreference = 'Stop'
Start-Process pwsh -ArgumentList '-NoProfile', '-File', '.github/watch.ps1', $PID -NoNewWindow
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -Name Try -Namespace AzOS -MemberDefinition @'
public struct POINT { public int x, y; }
public struct RECT { public int left, top, right, bottom; }
[DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, System.UIntPtr extra);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, uint data, System.UIntPtr extra);
[DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(System.IntPtr window, out uint process);
[DllImport("user32.dll")] public static extern bool SetWindowPos(System.IntPtr window, System.IntPtr after, int x, int y, int w, int h, uint how);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr FindWindow(string kind, string title);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(System.IntPtr window);
[DllImport("user32.dll")] public static extern bool GetWindowRect(System.IntPtr window, out RECT area);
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

$log = 'target/azos-clock-log.txt'
$kept = "$env:APPDATA/AzOS/clock.json"
New-Item -ItemType Directory -Force (Split-Path $kept) | Out-Null
# An alarm for the next minute but one, and a timer that ends sooner, as if AzOS had closed with them.
$at = (Get-Date).AddMinutes(2)
$ends = [DateTimeOffset]::UtcNow.AddSeconds(25).ToUnixTimeMilliseconds()
@{ app = @{ alarms = @(, @($at.ToString('HH:mm'), '0000000', '1', 'School')); timer = @('60000', "$ends", '60000') }; scenes = @{} } |
    ConvertTo-Json -Depth 5 | Set-Content $kept
$azos = Start-Process target/release/azos.exe -PassThru -NoNewWindow -RedirectStandardError $log
$wrong = @()
function Check($what, $right) {
    Write-Host "${what}: $right"
    if (-not $right) { $script:wrong += $what }
}
function Test-Ringing {
    $window = [AzOS.Try]::FindWindow([NullString]::Value, 'AzOS alarm')
    $window -ne 0 -and [AzOS.Try]::IsWindowVisible($window)
}
function Comes($what, $seconds) {
    for ($i = 0; $i -lt $seconds; $i++) {
        if (& $what) { return $true }
        Start-Sleep 1
    }
    $false
}
function Stop-Ringing {
    $area = [AzOS.Try+RECT]::new()
    [AzOS.Try]::GetWindowRect([AzOS.Try]::FindWindow([NullString]::Value, 'AzOS alarm'), [ref]$area) | Out-Null
    [AzOS.Try]::SetCursorPos(($area.right - 47), ($area.top + 101)) | Out-Null
    Start-Sleep -Milliseconds 200
    foreach ($how in 2, 4) { [AzOS.Try]::mouse_event($how, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 100 }
}

Check 'the timer rings' (Comes { Test-Ringing } 60)
Start-Sleep 2
Save-Screen 'azos-clock-timer.png'
Stop-Ringing
Check 'stopped' (Comes { -not (Test-Ringing) } 10)
Check 'the alarm rings' (Comes { Test-Ringing } 150)
Write-Host "at $(Get-Date -Format HH:mm:ss), for $($at.ToString('HH:mm'))"
Start-Sleep 2
Save-Screen 'azos-clock-alarm.png'
Stop-Ringing
Check 'stopped too' (Comes { -not (Test-Ringing) } 10)

foreach ($up in 0, 2) { [AzOS.Try]::keybd_event(0x5B, 0, $up, [UIntPtr]::Zero) }
Start-Sleep 3
[System.Windows.Forms.SendKeys]::SendWait('clock')
Start-Sleep 2
Save-Screen 'azos-clock-search.png'
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
Start-Sleep 5
[uint32]$process = 0
[AzOS.Try]::GetWindowThreadProcessId([AzOS.Try]::GetForegroundWindow(), [ref]$process) | Out-Null
Save-Screen 'azos-clock.png'
Check 'opened' ($process -eq $azos.Id)
$alarm = (Get-Content $kept -Raw | ConvertFrom-Json).app.alarms[0]
Check "turned itself off ($alarm)" ($alarm[2] -eq '0')

Get-Content $log
$failed = $azos.HasExited -or (Get-Content $log)
Stop-Process $azos -Force -ErrorAction SilentlyContinue
Remove-Item $kept -ErrorAction SilentlyContinue
if ($failed) { throw 'AzOS did not stay open without an error' }
if ($wrong) { throw "The clock went wrong: $($wrong -join ', ')" }
