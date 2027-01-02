# Starts AzOS and plays a video in its Videos: its colors on the screen, a skip, a pause, the full screen, where it was left.
$ErrorActionPreference = 'Stop'
Start-Process pwsh -ArgumentList '-NoProfile', '-File', '.github/watch.ps1', $PID -NoNewWindow
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -Name Try -Namespace AzOS -MemberDefinition @'
public struct POINT { public int x, y; }
[DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, System.UIntPtr extra);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, uint data, System.UIntPtr extra);
[DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(System.IntPtr window, out uint process);
[DllImport("user32.dll")] public static extern bool ClientToScreen(System.IntPtr window, ref POINT point);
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


# Without sound, since this machine has no loudspeaker: 30 seconds of red, then of green, then of blue.
$clip = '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'
$films = "$([Environment]::GetFolderPath('MyVideos'))/Colors"
New-Item -ItemType Directory -Force $films | Out-Null
$zip = New-Object System.IO.Compression.GZipStream ([System.IO.MemoryStream]::new([Convert]::FromBase64String($clip))), ([System.IO.Compression.CompressionMode]::Decompress)
$file = [System.IO.File]::Create("$films/Colors.mp4")
$zip.CopyTo($file); $file.Close()
Set-Content "$films/Words.mp4" 'not a video'

$wrong = @()
function Check($what, $right) {
    Write-Host "${what}: $right"
    if (-not $right) { $script:wrong += $what }
}
# What Windows says an app plays.
function Plays { "$(target/release/azos-probe.exe media)" -replace 'rgba: \[.*?\]', 'rgba' }
function Comes($what, $seconds) {
    for ($i = 0; $i -lt $seconds; $i++) {
        $now = Plays
        if ($now -match $what) { return $true }
        Start-Sleep 1
    }
    Write-Host "still $now"
    $false
}
function Press($key) { foreach ($up in 0, 2) { [AzOS.Try]::keybd_event($key, 0, $up, [UIntPtr]::Zero) } }

# The color of a point of the screen, in words.
function Color-At($x, $y) {
    $one = New-Object System.Drawing.Bitmap 1, 1
    [System.Drawing.Graphics]::FromImage($one).CopyFromScreen($x, $y, 0, 0, $one.Size)
    $c = $one.GetPixel(0, 0)
    foreach ($name in 'R', 'G', 'B') {
        $others = 'R', 'G', 'B' | Where-Object { $_ -ne $name }
        if ($c.$name -gt 200 -and $c.($others[0]) -lt 60 -and $c.($others[1]) -lt 60) { return $name }
    }
    "$($c.R) $($c.G) $($c.B)"
}
function Turns($x, $y, $color) {
    for ($i = 0; $i -lt 40; $i++) {
        $now = Color-At $x $y
        if ($now -eq $color) { return $true }
        Start-Sleep -Milliseconds 500
    }
    Write-Host "still $now"
    $false
}
function Click($x, $y) {
    [AzOS.Try]::SetCursorPos($x, $y) | Out-Null
    Start-Sleep -Milliseconds 300
    foreach ($how in 2, 4) { [AzOS.Try]::mouse_event($how, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 100 }
}

$log = 'target/azos-videos-log.txt'
$azos = Start-Process target/release/azos.exe -PassThru -NoNewWindow -RedirectStandardError $log
Start-Sleep 15
Press 0x5B
Start-Sleep 3
[System.Windows.Forms.SendKeys]::SendWait('videos')
Start-Sleep 2
Save-Screen 'azos-videos-search.png'
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
Start-Sleep 8
$window = [AzOS.Try]::GetForegroundWindow()
[uint32]$process = 0
[AzOS.Try]::GetWindowThreadProcessId($window, [ref]$process) | Out-Null
Save-Screen 'azos-videos-all.png'
Check 'opened' ($process -eq $azos.Id)
$origin = [AzOS.Try+POINT]::new()
[AzOS.Try]::ClientToScreen($window, [ref]$origin) | Out-Null
$x = $origin.x + 500; $y = $origin.y + 300
Click ($origin.x + 120) ($origin.y + 130)
Check 'red' (Turns $x $y 'R')
Start-Sleep 3
# Where the title is when the buttons are there.
$title = @(($origin.x + 100), ($origin.y + 60))
Check 'the buttons are gone' ((Color-At @title) -eq 'R')
# Only to look at: without a loudspeaker, Windows may not count it among what plays.
Write-Host "Windows says: $(Plays)"
Save-Screen 'azos-videos.png'
for ($i = 0; $i -lt 3; $i++) { Press 0x27; Start-Sleep -Milliseconds 400 }
Check 'green after a skip' (Turns $x $y 'G')
Press 0x20
Start-Sleep 4
Check 'paused, with its buttons' ((Color-At @title) -ne 'G')
Save-Screen 'azos-videos-paused.png'
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
Press 0x46
Check 'green from edge to edge' ((Turns 6 ([int]($screen.Height / 2)) 'G') -and (Turns ($screen.Width - 6) ([int]($screen.Height / 2)) 'G'))
Save-Screen 'azos-videos-full.png'
Press 0x20
Start-Sleep 5
Save-Screen 'azos-videos-alone.png'
# The screen is taller than the video: black where the bar was.
Check 'without the bar' ((Color-At ([int]($screen.Width / 2)) 5) -eq '0 0 0')
Press 0x1B
Start-Sleep 2
Check 'no longer full' ((Color-At 6 ($screen.Height / 2)) -ne 'G')
Press 0x1B
Start-Sleep 2
Save-Screen 'azos-videos-back.png'
Check 'back to all of them' ((Color-At $x $y) -ne 'G')
Click ($origin.x + 120) ($origin.y + 130)
Check 'green again, where it was left' (Turns $x $y 'G')
Press 0x1B
Start-Sleep 2
Click ($origin.x + 370) ($origin.y + 130)
Start-Sleep 4
Save-Screen 'azos-videos-words.png'

Get-Content $log
$failed = $azos.HasExited -or (Get-Content $log)
Stop-Process $azos -Force -ErrorAction SilentlyContinue
Remove-Item $films -Recurse -ErrorAction SilentlyContinue
if ($failed) { throw 'AzOS did not stay open without an error' }
if ($wrong) { throw "Videos went wrong: $($wrong -join ', ')" }
