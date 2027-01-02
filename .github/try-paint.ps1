# Starts AzOS and draws in its Paint with the real pointer: a line, a fill, undo, the clipboard, and what stays for the next start.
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

$log = 'target/azos-paint-log.txt'
$kept = "$env:APPDATA/AzOS/paint.png"
Remove-Item $kept -ErrorAction SilentlyContinue
$azos = Start-Process target/release/azos.exe -PassThru -NoNewWindow -RedirectStandardError $log
Start-Sleep 15
foreach ($up in 0, 2) { [AzOS.Try]::keybd_event(0x5B, 0, $up, [UIntPtr]::Zero) }
Start-Sleep 3
[System.Windows.Forms.SendKeys]::SendWait('paint')
Start-Sleep 2
Save-Screen 'azos-paint-search.png'
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
Start-Sleep 5
$window = [AzOS.Try]::GetForegroundWindow()
[uint32]$process = 0
[AzOS.Try]::GetWindowThreadProcessId($window, [ref]$process) | Out-Null
if ($process -ne $azos.Id) { Save-Screen 'azos-paint-none.png'; Get-Content $log; throw 'The Paint of AzOS did not open' }
[AzOS.Try]::SetWindowPos($window, 0, 20, 40, 940, 640, 0x14) | Out-Null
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
    if ($c.R -lt 60 -and $c.G -lt 60 -and $c.B -lt 60) { 'black' }
    elseif ($c.R -gt 200 -and $c.G -gt 200 -and $c.B -gt 200) { 'white' }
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

Save-Screen 'azos-paint-new.png'
Check 'a white page' (Becomes 450 300 'white')
Move-To 300 300
Button 2
foreach ($x in 350, 420, 500, 600) { Move-To $x 300 }
Button 4
Check 'a line' (Becomes 450 300 'black')
# The fill, in red, all around it.
Click 208 69
Click 401 69
Click 450 200
Check 'filled' (Becomes 200 500 'red')
Check 'the line is still there' (Becomes 450 300 'black')
Save-Screen 'azos-paint.png'
Type-Keys '^c'
for ($i = 0; $i -lt 20 -and -not [System.Windows.Forms.Clipboard]::ContainsImage(); $i++) { Start-Sleep -Milliseconds 500 }
$copied = [System.Windows.Forms.Clipboard]::GetImage()
Check "copied ($($copied.Width) x $($copied.Height))" ($copied.Width -eq 1280 -and $copied.Height -eq 800)
Type-Keys '^z'
Check 'undone' (Becomes 200 500 'white')
Check 'only the last one' (Becomes 450 300 'black')
function Kept {
    if (-not (Test-Path $kept)) { return 'nothing' }
    $picture = [System.Drawing.Bitmap]::new([System.IO.MemoryStream]::new([IO.File]::ReadAllBytes($kept)))
    "$($picture.Width) x $($picture.Height), $($picture.GetPixel(100, 700).Name)"
}
for ($i = 0; $i -lt 20 -and (Kept) -ne '1280 x 800, ffffffff'; $i++) { Start-Sleep -Milliseconds 500 }
Check "kept ($(Kept))" ((Kept) -eq '1280 x 800, ffffffff')

Get-Content $log
$failed = $azos.HasExited -or (Get-Content $log)
Stop-Process $azos -Force -ErrorAction SilentlyContinue
Remove-Item $kept -ErrorAction SilentlyContinue
if ($failed) { throw 'AzOS did not stay open without an error' }
if ($wrong) { throw "Paint went wrong: $($wrong -join ', ')" }
