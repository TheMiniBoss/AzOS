# Starts AzOS under its rescue program, opens its panels and takes pictures of the screen.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -Name Keys -Namespace AzOS -MemberDefinition @'
[DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, System.UIntPtr extra);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, uint data, System.UIntPtr extra);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool SystemParametersInfo(uint action, uint a, string b, uint how);
'@

function Save-Screen($file) {
    $size = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = New-Object System.Drawing.Bitmap $size.Width, $size.Height
    [System.Drawing.Graphics]::FromImage($picture).CopyFromScreen($size.Location, [System.Drawing.Point]::Empty, $size.Size)
    $picture.Save((Join-Path (Resolve-Path target) $file))
}

function Click($x, $y) {
    [AzOS.Keys]::SetCursorPos($x, $y) | Out-Null
    foreach ($button in 2, 4) { [AzOS.Keys]::mouse_event($button, 0, 0, 0, [UIntPtr]::Zero) }
}

# The machine shows a plain color: a picture of Windows shows what the matter does to it.
$wallpaper = Get-ChildItem C:\Windows\Web -Recurse -Include *.jpg | Sort-Object Length -Descending | Select-Object -First 1
if ($wallpaper) { [AzOS.Keys]::SystemParametersInfo(20, 0, $wallpaper.FullName, 3) | Out-Null }

$before = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
Start-Process notepad
$log = 'target/azos-log.txt'
$rescue = Start-Process target/release/azos-rescue.exe -ArgumentList target\release\azos.exe -PassThru -NoNewWindow -RedirectStandardError $log
Start-Sleep 20
Save-Screen 'azos-desktop.png'

foreach ($key in 0x11, 0x12, 0x20) { [AzOS.Keys]::keybd_event($key, 0, 0, [UIntPtr]::Zero) }
foreach ($key in 0x20, 0x12, 0x11) { [AzOS.Keys]::keybd_event($key, 0, 2, [UIntPtr]::Zero) }
Start-Sleep 5
Save-Screen 'azos-start.png'

# The corner of the bar: the quick settings take the place of the start panel.
Click ([System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width - 60) 12
Start-Sleep 5
Save-Screen 'azos-quick.png'

Get-Content $log
Write-Host "Free area: $before, then $([System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea)"
$azos = Get-Process azos -ErrorAction SilentlyContinue
$failed = $rescue.HasExited -or -not $azos -or (Get-Content $log)
if (-not $rescue.HasExited) { $rescue.Kill() }
if ($azos) { $azos | Stop-Process }
if ($failed) { throw 'AzOS did not stay open without an error' }
