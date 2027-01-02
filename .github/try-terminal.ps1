# Starts AzOS and uses its Terminal with the real keyboard and pointer: a command, a selection, the clipboard, tabs and the end.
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
[DllImport("user32.dll")] public static extern bool IsWindowVisible(System.IntPtr window);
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

$log = 'target/azos-terminal-log.txt'
$told = "$env:TEMP/azos-terminal.txt"
Remove-Item $told -ErrorAction SilentlyContinue
$azos = Start-Process target/release/azos.exe -PassThru -NoNewWindow -RedirectStandardError $log
Start-Sleep 15
foreach ($up in 0, 2) { [AzOS.Try]::keybd_event(0x5B, 0, $up, [UIntPtr]::Zero) }
Start-Sleep 3
[System.Windows.Forms.SendKeys]::SendWait('terminal')
Start-Sleep 2
Save-Screen 'azos-terminal-search.png'
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
Start-Sleep 5
$window = [AzOS.Try]::GetForegroundWindow()
[uint32]$process = 0
[AzOS.Try]::GetWindowThreadProcessId($window, [ref]$process) | Out-Null
if ($process -ne $azos.Id) { Save-Screen 'azos-terminal-none.png'; Get-Content $log; throw 'The Terminal of AzOS did not open' }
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

# The shell takes its time on its first start.
Start-Sleep 10
Save-Screen 'azos-terminal-new.png'
function Told($line) {
    for ($i = 0; $i -lt 40; $i++) {
        $lines = @(Get-Content $told -ErrorAction SilentlyContinue)
        if ($lines.Count -ge $line) { return $lines[$line - 1] }
        Start-Sleep -Milliseconds 500
    }
}
Type-Keys '$Host.UI.RawUI.WindowSize.Width >> $env:TEMP\azos-terminal.txt{ENTER}'
$width = Told 1
Check "as wide as its window ($width columns)" ([int]$width -gt 90 -and [int]$width -lt 140)
Type-Keys 'Write-Host marked -ForegroundColor Green; $PID >> $env:TEMP\azos-terminal.txt{ENTER}'
$first = Told 2
Save-Screen 'azos-terminal.png'
# The last line but one of an empty screen: a triple click on the first line takes all of it.
[System.Windows.Forms.Clipboard]::Clear()
Click 120 70 3
Type-Keys '^c'
$copied = [System.Windows.Forms.Clipboard]::GetText()
Check "copied ($copied)" ($copied.Trim().Length -gt 3)
Set-Clipboard '$PID >> $env:TEMP\azos-terminal.txt'
Type-Keys '^+t'
Start-Sleep 10
Type-Keys '^v'
Type-Keys '{ENTER}'
$second = Told 3
Save-Screen 'azos-terminal-tabs.png'
Check "pasted in another tab ($first, $second)" ($second -and $second -ne $first)
Type-Keys '^+w'
Check 'its shell ended' (-not (Get-Process -Id $second -ErrorAction SilentlyContinue))
Type-Keys 'exit{ENTER}'
for ($i = 0; $i -lt 20 -and [AzOS.Try]::IsWindowVisible($window); $i++) { Start-Sleep -Milliseconds 500 }
Save-Screen 'azos-terminal-closed.png'
Check 'closed after the last one' (-not [AzOS.Try]::IsWindowVisible($window))

Get-Content $log
$failed = $azos.HasExited -or (Get-Content $log)
Stop-Process $azos -Force -ErrorAction SilentlyContinue
Remove-Item $told -ErrorAction SilentlyContinue
if ($failed) { throw 'AzOS did not stay open without an error' }
if ($wrong) { throw "Terminal went wrong: $($wrong -join ', ')" }
