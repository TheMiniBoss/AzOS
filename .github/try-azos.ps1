# Starts AzOS under its rescue program, opens its panels and takes pictures of the screen.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -Name Keys -Namespace AzOS -MemberDefinition @'
[DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, System.UIntPtr extra);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr FindWindow(string name, string title);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(System.IntPtr window);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, uint data, System.UIntPtr extra);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool SystemParametersInfo(uint action, uint a, string b, uint how);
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

function Click($x, $y) {
    [AzOS.Keys]::SetCursorPos($x, $y) | Out-Null
    foreach ($button in 2, 4) { [AzOS.Keys]::mouse_event($button, 0, 0, 0, [UIntPtr]::Zero) }
}

function Press-Win { foreach ($up in 0, 2) { [AzOS.Keys]::keybd_event(0x5B, 0, $up, [UIntPtr]::Zero) } }

function Test-Taskbar { [AzOS.Keys]::IsWindowVisible([AzOS.Keys]::FindWindow('Shell_TrayWnd', [NullString]::Value)) }

# The machine shows a plain color: a picture of Windows shows what the matter does to it.
$wallpaper = Get-ChildItem C:\Windows\Web -Recurse -Include *.jpg | Sort-Object Length -Descending | Select-Object -First 1
if ($wallpaper) { [AzOS.Keys]::SystemParametersInfo(20, 0, $wallpaper.FullName, 3) | Out-Null }

$before = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
Start-Process notepad
$log = 'target/azos-log.txt'
$rescue = Start-Process target/release/azos-rescue.exe -ArgumentList target\release\azos.exe -PassThru -NoNewWindow -RedirectStandardError $log
Start-Sleep 20
Save-Screen 'azos-desktop.png'

Press-Win
Start-Sleep 5
Save-Screen 'azos-start.png'

# The corner of the bar: the quick settings take the place of the start panel.
Click ([System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width - 60) 12
Start-Sleep 5
Save-Screen 'azos-quick.png'

# A click in Notepad closes them, then the pointer stays on its icon, the fourth of the Dock.
$size = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
Click 300 400
Start-Sleep 2
[AzOS.Keys]::SetCursorPos(($size.Width / 2 + 89), ($size.Height - 47)) | Out-Null
Start-Sleep 4
Save-Screen 'azos-previews.png'
[AzOS.Keys]::SetCursorPos(300, 400) | Out-Null

Get-Content $log
Write-Host "Free area: $before, then $([System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea)"
$azos = Get-Process azos -ErrorAction SilentlyContinue
$failed = $rescue.HasExited -or -not $azos -or (Get-Content $log)
$hidden = -not (Test-Taskbar)

# It crashes until the rescue program gives up: the taskbar must be back.
for ($i = 0; $i -lt 60 -and -not $rescue.HasExited; $i++) {
    Get-Process azos -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep 1
}
Start-Sleep 2
$back = Test-Taskbar
# The key of Windows opens its own Start menu again.
Press-Win
Start-Sleep 3
Save-Screen 'azos-after.png'
Get-Content $log
if (-not $rescue.HasExited) { $rescue.Kill() }
Get-Process azos -ErrorAction SilentlyContinue | Stop-Process -Force
if ($failed) { throw 'AzOS did not stay open without an error' }
if (-not $hidden) { throw 'The taskbar was still there' }
if (-not $back) { throw 'The taskbar did not come back' }
