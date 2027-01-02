# Opens the Settings of AzOS, changes the theme of Windows from them and takes pictures.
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
[DllImport("user32.dll")] public static extern bool IsWindow(System.IntPtr window);
[DllImport("user32.dll")] public static extern bool PostMessage(System.IntPtr window, uint message, System.IntPtr a, System.IntPtr b);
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

$log = 'target/azos-settings-log.txt'
# Alone, without its rescue program: an end is a failure.
$azos = Start-Process target/release/azos.exe -PassThru -NoNewWindow -RedirectStandardError $log
Start-Sleep 15

# From the start panel, by their name.
function Open-Settings {
    foreach ($up in 0, 2) { [AzOS.Try]::keybd_event(0x5B, 0, $up, [UIntPtr]::Zero) }
    Start-Sleep 3
    [System.Windows.Forms.SendKeys]::SendWait('settings')
    Start-Sleep 2
    Save-Screen 'azos-settings-search.png'
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    Start-Sleep 5
    $window = [AzOS.Try]::GetForegroundWindow()
    [uint32]$process = 0
    [AzOS.Try]::GetWindowThreadProcessId($window, [ref]$process) | Out-Null
    if ($process -ne $azos.Id) { Save-Screen 'azos-settings-none.png'; Get-Content $log; throw 'The Settings of AzOS did not open' }
    $window
}
$window = Open-Settings
[AzOS.Try]::SetWindowPos($window, 0, 40, 50, 936, 620, 0x14) | Out-Null
Start-Sleep 2
# In the window, whatever its title bar.
$origin = [AzOS.Try+POINT]::new()
[AzOS.Try]::ClientToScreen($window, [ref]$origin) | Out-Null
function Click($x, $y) {
    [AzOS.Try]::SetCursorPos(($origin.x + $x), ($origin.y + $y)) | Out-Null
    Start-Sleep -Milliseconds 300
    foreach ($button in 2, 4) { [AzOS.Try]::mouse_event($button, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 80 }
    Start-Sleep 3
}
function Get-Light { (Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize).AppsUseLightTheme }
Save-Screen 'azos-settings.png'
Click 110 110
Save-Screen 'azos-settings-appearance.png'
# The choice that is not in use, then the other one.
$before = Get-Light
$choices = @(790, 850)
Click $choices[[int]($before -ne 0)] 100
$changed = Get-Light
Save-Screen 'azos-settings-theme.png'
Click $choices[[int]($before -eq 0)] 100
$back = Get-Light
foreach ($page in @{ display = 182 }, @{ input = 218 }, @{ power = 254 }, @{ apps = 326 }, @{ startup = 362 }, @{ storage = 398 }, @{ about = 434 }) {
    Click 110 @($page.Values)[0]
    Save-Screen "azos-settings-$(@($page.Keys)[0]).png"
}
# Closed, AzOS stays, and they open again.
[AzOS.Try]::PostMessage($window, 0x10, 0, 0) | Out-Null
Start-Sleep 3
$closed = -not [AzOS.Try]::IsWindow($window)
$window = Open-Settings
Save-Screen 'azos-settings-again.png'

Get-Content $log
Write-Host "Light: $before, then $changed, then $back. Closed: $closed"
$failed = $azos.HasExited -or (Get-Content $log)
Stop-Process $azos -Force -ErrorAction SilentlyContinue
if ($failed) { throw 'AzOS did not stay open without an error' }
if ($changed -eq $before) { throw 'The theme of Windows did not change' }
if ($back -ne $before) { throw 'The theme of Windows did not come back' }
if (-not $closed) { throw 'The Settings did not close' }
