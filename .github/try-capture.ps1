# Takes a part of the screen then a window with the Screenshot app of AzOS, and reads them in the clipboard and the files.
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
[DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(System.IntPtr window, uint what, out RECT area, uint size);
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

$log = 'target/azos-capture-log.txt'
$folder = Join-Path ([Environment]::GetFolderPath('MyPictures')) 'Screenshots'
Remove-Item $folder -Recurse -ErrorAction SilentlyContinue
$azos = Start-Process target/release/azos.exe -PassThru -NoNewWindow -RedirectStandardError $log
Start-Sleep 15
function Button($how) { [AzOS.Try]::mouse_event($how, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 100 }
function Move-To($x, $y) {
    [AzOS.Try]::SetCursorPos($x, $y) | Out-Null
    # A real move: Windows tells it to the window under the pointer.
    [AzOS.Try]::mouse_event(1, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 150
}
function Key([byte[]]$keys) {
    foreach ($key in $keys) { [AzOS.Try]::keybd_event($key, 0, 0, [UIntPtr]::Zero) }
    [array]::Reverse($keys)
    foreach ($key in $keys) { [AzOS.Try]::keybd_event($key, 0, 2, [UIntPtr]::Zero) }
    Start-Sleep 3
}
function Ours {
    [uint32]$process = 0
    [AzOS.Try]::GetWindowThreadProcessId([AzOS.Try]::GetForegroundWindow(), [ref]$process) | Out-Null
    $process -eq $azos.Id
}
$wrong = @()
function Check($what, $right) {
    Write-Host "${what}: $right"
    if (-not $right) { $script:wrong += $what }
}
function Files { @(Get-ChildItem $folder -Filter *.png -ErrorAction SilentlyContinue | Sort-Object LastWriteTime) }

# A window of another app, at a known place.
$notepad = Start-Process notepad -PassThru
Start-Sleep 4
$other = [AzOS.Try]::GetForegroundWindow()
[AzOS.Try]::SetWindowPos($other, 0, 150, 120, 500, 350, 0x10) | Out-Null
Start-Sleep 2
$size = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$before = New-Object System.Drawing.Bitmap $size.Width, $size.Height
[System.Drawing.Graphics]::FromImage($before).CopyFromScreen($size.Location, [System.Drawing.Point]::Empty, $size.Size)

Key 0x2C
$given = Ours
Write-Host "PrintScreen comes to AzOS: $given"
if (-not $given) { Key 0x11, 0x2C }
Check 'opened with the keys' (Ours)
Move-To 300 200
Save-Screen 'azos-capture.png'
Move-To 100 80
Button 2
Move-To 300 200
Move-To 500 380
Save-Screen 'azos-capture-part.png'
Button 4
Start-Sleep 3
Save-Screen 'azos-capture-taken.png'
$copied = [System.Windows.Forms.Clipboard]::GetImage()
Check "a part in the clipboard ($($copied.Width) x $($copied.Height))" ($copied.Width -eq 400 -and $copied.Height -eq 300)
$files = Files
Check "one file ($($files.Name))" ($files.Count -eq 1)
if ($files) {
    $kept = [System.Drawing.Bitmap]::new($files[0].FullName)
    $same = 0
    for ($i = 0; $i -lt 100; $i++) {
        $x, $y = (($i * 37) % 400), (($i * 53) % 300)
        if ($kept.GetPixel($x, $y).ToArgb() -eq $before.GetPixel(100 + $x, 80 + $y).ToArgb()) { $same++ }
    }
    $right = $kept.Width -eq 400 -and $kept.Height -eq 300
    $kept.Dispose()
    Check "the file is that part, to the pixel ($same of 100)" ($right -and $same -ge 95)
}

Key 0x11, 0x2C
Check 'opened with Ctrl+PrintScreen' (Ours)
Move-To 400 300
Button 2
Button 4
Start-Sleep 3
$frame = [AzOS.Try+RECT]::new()
[AzOS.Try]::DwmGetWindowAttribute($other, 9, [ref]$frame, 16) | Out-Null
$wide, $high = ($frame.right - $frame.left), ($frame.bottom - $frame.top)
$copied = [System.Windows.Forms.Clipboard]::GetImage()
Check "a window ($($copied.Width) x $($copied.Height), not $wide x $high)" ($copied.Width -eq $wide -and $copied.Height -eq $high)

Key 0x11, 0x2C
Key 0x1B
Check 'left with Esc' ((Files).Count -eq 2 -and -not (Ours))
Save-Screen 'azos-capture-after.png'

Get-Content $log
$failed = $azos.HasExited -or (Get-Content $log | Where-Object { $_ -notmatch 'another app already has PrintScreen' })
Stop-Process $azos, $notepad -Force -ErrorAction SilentlyContinue
if ($failed) { throw 'AzOS did not stay open without an error' }
if ($wrong) { throw "The screenshots went wrong: $($wrong -join ', ')" }
