# Opens the Files of AzOS, renames, moves, pastes and recycles real files with the mouse and the keyboard, and checks the
# disk after each.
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

$videos = [Environment]::GetFolderPath('MyVideos')
New-Item "$videos/Box" -ItemType Directory -Force | Out-Null
Set-Content "$videos/todo.txt" 'milk'
Set-Content 'target/pasted.txt' 'from elsewhere'
# In dark, which the other tries do not show.
$theme = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
Set-ItemProperty $theme AppsUseLightTheme 0

$log = 'target/azos-files-log.txt'
$azos = Start-Process target/release/azos.exe -PassThru -NoNewWindow -RedirectStandardError $log
Start-Sleep 15
foreach ($up in 0, 2) { [AzOS.Try]::keybd_event(0x5B, 0, $up, [UIntPtr]::Zero) }
Start-Sleep 3
[System.Windows.Forms.SendKeys]::SendWait('files')
Start-Sleep 2
Save-Screen 'azos-files-search.png'
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
Start-Sleep 5
$window = [AzOS.Try]::GetForegroundWindow()
[uint32]$process = 0
[AzOS.Try]::GetWindowThreadProcessId($window, [ref]$process) | Out-Null
if ($process -ne $azos.Id) { Save-Screen 'azos-files-none.png'; Get-Content $log; throw 'The Files of AzOS did not open' }
[AzOS.Try]::SetWindowPos($window, 0, 20, 40, 980, 640, 0x14) | Out-Null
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

Save-Screen 'azos-files-home.png'
# Videos, in the sidebar. The folder comes first, then the file.
Click 110 306
Save-Screen 'azos-files.png'
Click 410 145
Type-Keys '{F2}'
Type-Keys '^a'
Type-Keys 'list.txt'
# The runner draws slowly.
Start-Sleep 3
Save-Screen 'azos-files-rename.png'
Type-Keys '{ENTER}'
Check 'renamed' ((Test-Path "$videos/list.txt") -and -not (Test-Path "$videos/todo.txt"))

Type-Keys '^c'
Check 'copied for the other apps' ([System.Windows.Forms.Clipboard]::GetFileDropList() -contains "$videos\list.txt")

Move-To 410 145
Button 2
foreach ($x in 400, 380, 350, 320, 300, 285) { Move-To $x 145 }
Save-Screen 'azos-files-drag.png'
Button 4
Start-Sleep 3
Check 'moved by a drag' ((Test-Path "$videos/Box/list.txt") -and -not (Test-Path "$videos/list.txt"))

$other = New-Object System.Collections.Specialized.StringCollection
$other.Add((Resolve-Path 'target/pasted.txt').Path) | Out-Null
[System.Windows.Forms.Clipboard]::SetFileDropList($other)
Click 285 145 2
Type-Keys '^v'
Start-Sleep 2
Check 'pasted from another app' ((Test-Path "$videos/Box/pasted.txt") -and (Test-Path 'target/pasted.txt'))
Save-Screen 'azos-files-box.png'

# The list view.
Click 466 22
Save-Screen 'azos-files-list.png'
Type-Keys '^a'
Type-Keys '{DELETE}'
Start-Sleep 2
Check 'recycled' (-not (Get-ChildItem "$videos/Box"))
$bin = (New-Object -ComObject Shell.Application).NameSpace(10).Items() | ForEach-Object { $_.Name }
Write-Host "In the bin: $bin"
Check 'in the bin' (@(@($bin) -match 'list').Count -gt 0)
Save-Screen 'azos-files-empty.png'

Get-Content $log
$failed = $azos.HasExited -or (Get-Content $log)
Stop-Process $azos -Force -ErrorAction SilentlyContinue
Set-ItemProperty $theme AppsUseLightTheme 1
Remove-Item "$videos/Box" -Recurse -Force -ErrorAction SilentlyContinue
if ($failed) { throw 'AzOS did not stay open without an error' }
if ($wrong) { throw "Files went wrong: $($wrong -join ', ')" }
