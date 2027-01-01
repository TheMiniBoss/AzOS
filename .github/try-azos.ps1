# Starts AzOS under its rescue program, opens the launcher and takes pictures of the screen.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -Name Keys -Namespace AzOS -MemberDefinition @'
[DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, System.UIntPtr extra);
'@

function Save-Screen($file) {
    $size = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = New-Object System.Drawing.Bitmap $size.Width, $size.Height
    [System.Drawing.Graphics]::FromImage($picture).CopyFromScreen($size.Location, [System.Drawing.Point]::Empty, $size.Size)
    $picture.Save((Join-Path (Resolve-Path target) $file))
}

$before = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
Start-Process notepad
$log = 'target/azos-log.txt'
$rescue = Start-Process target/release/azos-rescue.exe -ArgumentList target\release\azos.exe -PassThru -NoNewWindow -RedirectStandardError $log
Start-Sleep 20
Save-Screen 'azos-desktop.png'

foreach ($key in 0x11, 0x12, 0x20) { [AzOS.Keys]::keybd_event($key, 0, 0, [UIntPtr]::Zero) }
foreach ($key in 0x20, 0x12, 0x11) { [AzOS.Keys]::keybd_event($key, 0, 2, [UIntPtr]::Zero) }
Start-Sleep 5
Save-Screen 'azos-launcher.png'

Get-Content $log
Write-Host "Free area: $before, then $([System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea)"
$azos = Get-Process azos -ErrorAction SilentlyContinue
$failed = $rescue.HasExited -or -not $azos -or (Get-Content $log)
if (-not $rescue.HasExited) { $rescue.Kill() }
if ($azos) { $azos | Stop-Process }
if ($failed) { throw 'AzOS did not stay open without an error' }
