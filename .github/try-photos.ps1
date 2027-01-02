# Opens the Photos of AzOS on real pictures, goes from one to the next, zooms and recycles one, and checks the screen and the
# disk.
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
[DllImport("user32.dll")] public static extern bool SetWindowPos(System.IntPtr window, System.IntPtr after, int x, int y, int w, int h, uint how);
[DllImport("user32.dll")] public static extern bool ClientToScreen(System.IntPtr window, ref POINT at);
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

# Windows Server shows icons instead of the pictures; the other ones do not.
$explorer = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
Write-Host "Icons only: $((Get-ItemProperty $explorer).IconsOnly)"
Set-ItemProperty $explorer IconsOnly 0
$pictures = [Environment]::GetFolderPath('MyPictures')
# Each of one color, with a square of another in a corner.
function New-Picture($name, $w, $h, $color, $format) {
    $picture = New-Object System.Drawing.Bitmap $w, $h
    $on = [System.Drawing.Graphics]::FromImage($picture)
    $on.Clear($color)
    $on.FillRectangle([System.Drawing.Brushes]::White, 0, 0, [int]($w / 4), [int]($h / 4))
    $picture.Save("$pictures/$name", $format)
}
New-Picture 'a red.jpg' 3000 2000 ([System.Drawing.Color]::Red) ([System.Drawing.Imaging.ImageFormat]::Jpeg)
New-Picture 'b green.png' 1200 1800 ([System.Drawing.Color]::Lime) ([System.Drawing.Imaging.ImageFormat]::Png)
New-Picture 'c blue.bmp' 300 200 ([System.Drawing.Color]::Blue) ([System.Drawing.Imaging.ImageFormat]::Bmp)

$log = 'target/azos-photos-log.txt'
$azos = Start-Process target/release/azos.exe -PassThru -NoNewWindow -RedirectStandardError $log
Start-Sleep 15
foreach ($up in 0, 2) { [AzOS.Try]::keybd_event(0x5B, 0, $up, [UIntPtr]::Zero) }
Start-Sleep 3
[System.Windows.Forms.SendKeys]::SendWait('photos')
Start-Sleep 2
Save-Screen 'azos-photos-search.png'
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
Start-Sleep 5
$window = [AzOS.Try]::GetForegroundWindow()
[uint32]$process = 0
[AzOS.Try]::GetWindowThreadProcessId($window, [ref]$process) | Out-Null
if ($process -ne $azos.Id) { Save-Screen 'azos-photos-none.png'; Get-Content $log; throw 'The Photos of AzOS did not open' }
[AzOS.Try]::SetWindowPos($window, 0, 20, 40, 900, 620, 0x14) | Out-Null
Start-Sleep 2
$origin = [AzOS.Try+POINT]::new()
[AzOS.Try]::ClientToScreen($window, [ref]$origin) | Out-Null
function Move-To($x, $y) {
    [AzOS.Try]::SetCursorPos(($origin.x + $x), ($origin.y + $y)) | Out-Null
    Start-Sleep -Milliseconds 120
}
function Button($how) { [AzOS.Try]::mouse_event($how, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60 }
function Click($x, $y, $times = 1) {
    Move-To $x $y
    for ($i = 0; $i -lt $times; $i++) { Button 2; Button 4 }
    Start-Sleep 2
}
function Type-Keys($keys) { [System.Windows.Forms.SendKeys]::SendWait($keys); Start-Sleep 2 }
$wrong = @()
function Check($what, $right) {
    Write-Host "${what}: $right"
    if (-not $right) { $script:wrong += $what }
}

# The color on the screen, at a place of the window.
function Color-At($x, $y) {
    $dot = New-Object System.Drawing.Bitmap 1, 1
    $from = [System.Drawing.Point]::new($origin.x + $x, $origin.y + $y)
    [System.Drawing.Graphics]::FromImage($dot).CopyFromScreen($from, [System.Drawing.Point]::Empty, $dot.Size)
    $c = $dot.GetPixel(0, 0)
    if ($c.R -gt 200 -and $c.G -gt 200 -and $c.B -gt 200) { 'white' }
    elseif ($c.R -gt 200 -and $c.G -lt 90) { 'red' }
    elseif ($c.G -gt 200 -and $c.R -lt 90) { 'green' }
    elseif ($c.B -gt 200 -and $c.R -lt 90) { 'blue' }
    else { "$c" }
}

# Waits for a color: a busy machine, without a graphics card, can take seconds to draw a large picture.
function Becomes($x, $y, $color) {
    for ($i = 0; $i -lt 40; $i++) {
        if ((Color-At $x $y) -eq $color) { return $true }
        Start-Sleep -Milliseconds 250
    }
    Write-Host "still $(Color-At $x $y)"
    $false
}

Save-Screen 'azos-photos-all.png'
Check 'shown in the grid' (Becomes 90 190 'red')
Click 90 160
Start-Sleep 2
Save-Screen 'azos-photos.png'
Check 'opened' (Becomes 440 400 'red')
# In the white corner, on its own size: the white takes more room, and the middle of the window stays red.
Check 'whole' (Becomes 300 250 'red')
Click 150 120 2
Save-Screen 'azos-photos-zoomed.png'
Check 'zoomed' (Becomes 300 250 'white')
Type-Keys '{RIGHT}'
Check 'next' (Becomes 440 400 'green')
Type-Keys '{RIGHT}'
Save-Screen 'azos-photos-small.png'
Check 'the last, in another format' (Becomes 440 330 'blue')
Type-Keys '{DELETE}'
Start-Sleep 2
Check 'recycled' (-not (Test-Path "$pictures/c blue.bmp"))
Check 'the one before instead' (Becomes 440 400 'green')
Type-Keys '{ESC}'
Save-Screen 'azos-photos-left.png'

Get-Content $log
$failed = $azos.HasExited -or (Get-Content $log)
Stop-Process $azos -Force -ErrorAction SilentlyContinue
Remove-Item "$pictures/a red.jpg", "$pictures/b green.png" -ErrorAction SilentlyContinue
if ($failed) { throw 'AzOS did not stay open without an error' }
if ($wrong) { throw "Photos went wrong: $($wrong -join ', ')" }
