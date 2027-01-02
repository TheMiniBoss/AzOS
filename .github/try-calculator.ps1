# Calculates in the Calculator of AzOS, with the keyboard then the mouse, and reads the results in the clipboard.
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
[DllImport("user32.dll")] public static extern bool GetClientRect(System.IntPtr window, out RECT area);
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

$log = 'target/azos-calculator-log.txt'
$azos = Start-Process target/release/azos.exe -PassThru -NoNewWindow -RedirectStandardError $log
Start-Sleep 15
foreach ($up in 0, 2) { [AzOS.Try]::keybd_event(0x5B, 0, $up, [UIntPtr]::Zero) }
Start-Sleep 3
[System.Windows.Forms.SendKeys]::SendWait('calculator')
Start-Sleep 2
Save-Screen 'azos-calculator-search.png'
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
Start-Sleep 5
$window = [AzOS.Try]::GetForegroundWindow()
[uint32]$process = 0
[AzOS.Try]::GetWindowThreadProcessId($window, [ref]$process) | Out-Null
if ($process -ne $azos.Id) { Save-Screen 'azos-calculator-none.png'; Get-Content $log; throw 'The Calculator of AzOS did not open' }
[AzOS.Try]::SetWindowPos($window, 0, 20, 40, 0, 0, 0x15) | Out-Null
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

function Result {
    Type-Keys '^a'
    Type-Keys '^c'
    [System.Windows.Forms.Clipboard]::GetText()
}

Type-Keys '12*3,5{+}1'
Save-Screen 'azos-calculator.png'
Type-Keys '{ENTER}'
$made = Result
Check "the keyboard ($made)" ($made -eq '43')
Type-Keys '{ESC}'

# The keys are at the bottom of the window, 54 points apart.
$area = [AzOS.Try+RECT]::new()
[AzOS.Try]::GetClientRect($window, [ref]$area) | Out-Null
function Press($column, $row) { Click (48 + 81 * $column) ($area.bottom - 35 - 54 * $row) }
Press 0 3
Press 3 3
Press 1 3
Press 3 0
Save-Screen 'azos-calculator-keys.png'
$made = Result
Check "the keys, 7 x 8 ($made)" ($made -eq '56')

Get-Content $log
$failed = $azos.HasExited -or (Get-Content $log)
Stop-Process $azos -Force -ErrorAction SilentlyContinue
if ($failed) { throw 'AzOS did not stay open without an error' }
if ($wrong) { throw "The calculator went wrong: $($wrong -join ', ')" }
