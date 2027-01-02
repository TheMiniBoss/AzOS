# Starts AzOS under its rescue program, opens its panels and takes pictures of the screen.
$ErrorActionPreference = 'Stop'
Start-Process pwsh -ArgumentList '-NoProfile', '-File', '.github/watch.ps1', $PID -NoNewWindow
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -Name Keys -Namespace AzOS -MemberDefinition @'
[DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, System.UIntPtr extra);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr FindWindow(string name, string title);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(System.IntPtr window);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, uint data, System.UIntPtr extra);
[DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern System.IntPtr WindowFromPoint(long at);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(System.IntPtr window, out uint process);
[DllImport("user32.dll")] public static extern bool SetWindowPos(System.IntPtr window, System.IntPtr after, int x, int y, int w, int h, uint how);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(System.IntPtr window, System.Text.StringBuilder text, int most);
public struct RECT { public int left, top, right, bottom; }
[DllImport("user32.dll")] public static extern bool GetWindowRect(System.IntPtr window, ref RECT at);
[DllImport("user32.dll")] public static extern bool IsZoomed(System.IntPtr window);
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

# A button of the bar by its name, wherever the date puts it; otherwise at this place.
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
function Open-It($name, $x, $y) {
    $ui = [System.Windows.Automation.AutomationElement]
    $it = $null
    foreach ($window in 'AzOS bar', 'AzOS Dock', 'AzOS quick settings', 'AzOS calendar') {
        try {
            $top = $ui::RootElement.FindFirst('Children', [System.Windows.Automation.PropertyCondition]::new($ui::NameProperty, $window))
            $found = if ($top) { $top.FindFirst('Descendants', [System.Windows.Automation.PropertyCondition]::new($ui::NameProperty, $name)) }
            if ($found -and -not $found.Current.IsOffscreen) { $it = $found.Current.BoundingRectangle }
        } catch { Write-Host "No answer from ${window}: $_" }
    }
    if ($it -and $it.Width -gt 0) { $x = $it.X + $it.Width / 2; $y = $it.Y + $it.Height / 2 } else { Write-Host "$name not found" }
    Write-Host "$name at $x,$y"
    Click ([int]$x) ([int]$y)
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
$size = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
Open-It 'Quick settings' ($size.Width - 152) 14
Start-Sleep 5
Save-Screen 'azos-quick.png'
# The calendar takes its place, on the next month.
Open-It 'Calendar' ($size.Width - 60) 14
Start-Sleep 3
Click ($size.Width - 58) 156
Start-Sleep 2
Save-Screen 'azos-calendar.png'
Open-It 'Quick settings' ($size.Width - 152) 14
Start-Sleep 3

# The other styles, from the quick settings, then back to the first one.
Click ($size.Width - 133) 308
Start-Sleep 4
Click 24 14
Start-Sleep 3
Save-Screen 'azos-glass.png'
Open-It 'Quick settings' ($size.Width - 152) 14
Start-Sleep 3
Click ($size.Width - 61) 304
Start-Sleep 4
Press-Win
Start-Sleep 3
Save-Screen 'azos-strip.png'
Open-It 'Quick settings' ($size.Width - 169) ($size.Height - 20)
Start-Sleep 3
Save-Screen 'azos-corner.png'
Click ($size.Width - 206) ($size.Height - 88)
Start-Sleep 4

# A click in Notepad closes them, then the pointer stays on its icon, the fourth of the Dock.
$size = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
Click 300 400
Start-Sleep 2
[AzOS.Keys]::SetCursorPos(($size.Width / 2 + 89), ($size.Height - 47)) | Out-Null
Start-Sleep 4
Save-Screen 'azos-previews.png'
# The cross of the preview closes Notepad.
Click ($size.Width / 2 + 177) ($size.Height - 240)
Start-Sleep 3
$closed = -not (Get-Process notepad -ErrorAction SilentlyContinue)
[AzOS.Keys]::SetCursorPos(300, 400) | Out-Null

# The buttons of AzOS on the other apps, from the power menu of the start panel.
Press-Win
Start-Sleep 3
$start = @(($size.Width / 2 - 320), ($size.Height - 688))
Click ($start[0] + 608) ($start[1] + 568)
Start-Sleep 2
Save-Screen 'azos-menu.png'
# The panel closes by itself.
Click ($start[0] + 501) ($start[1] + 496)
Start-Sleep 3
# Without waiting for the app: neither its order nor the keyboard changes.
function Move-Window($window, $x, $y, $w, $h) { [AzOS.Keys]::SetWindowPos($window, 0, $x, $y, $w, $h, 0x4014) | Out-Null }
# Whether AzOS has the place of the cross of the window in front.
function Test-Buttons($x, $y) {
    [uint32]$process = 0
    [AzOS.Keys]::GetWindowThreadProcessId([AzOS.Keys]::WindowFromPoint(([long]$y -shl 32) -bor [long]$x), [ref]$process) | Out-Null
    $process -eq (Get-Process azos).Id
}
$covered = @{}
$opened = 'notepad', 'WindowsTerminal', 'msedge', 'chrome'
# The machine itself works in a terminal.
$there = (Get-Process $opened -ErrorAction SilentlyContinue).Id
$blank = 'data:text/html,<title>Page</title>'
$browser = "--no-first-run --no-default-browser-check --user-data-dir=$((Resolve-Path target).Path)"
$apps = [ordered]@{
    notepad = { Start-Process notepad }
    explorer = { Start-Process explorer C:\Windows }
    terminal = { Start-Process wt }
    edge = { Start-Process msedge "$browser\edge $blank" }
    chrome = { Start-Process chrome "$browser\chrome $blank" }
}
$at = 40
foreach ($app in $apps.Keys) {
    $before_it = [AzOS.Keys]::GetForegroundWindow()
    try { & $apps[$app] } catch { Write-Host "No ${app}: $_"; continue }
    # The first start of a browser takes its time, and it may open a window after another.
    for ($i = 0; $i -lt 40 -and [AzOS.Keys]::GetForegroundWindow() -in $before_it, 0; $i++) { Start-Sleep 1 }
    Start-Sleep 5
    $window = [AzOS.Keys]::GetForegroundWindow()
    Write-Host "$app is $window"
    Move-Window $window $at ($at + 10) 700 460
    Start-Sleep 2
    $covered[$app] = Test-Buttons ($at + 700 - 30) ($at + 10 + 16)
    $at += 50
}
target/release/azos-probe.exe buttons
$covered | Out-String | Write-Host
Save-Screen 'azos-buttons.png'
# The last one follows its window, then AzOS maximizes it and closes it.
$at -= 50
Move-Window $window 20 60 800 500
[AzOS.Keys]::SetCursorPos(790, 76) | Out-Null
Start-Sleep -Milliseconds 600
Save-Screen 'azos-moved.png'
Click 740 76
Start-Sleep 2
$zoomed = [AzOS.Keys]::IsZoomed($window)
Save-Screen 'azos-zoomed.png'
$corner = [System.Text.StringBuilder]::new(64)
[AzOS.Keys]::GetWindowText([AzOS.Keys]::WindowFromPoint((33L -shl 32) -bor [long]($size.Width - 1)), $corner, 64) | Out-Null
Click ($size.Width - 1) 33
Start-Sleep 3
$left = -not [AzOS.Keys]::IsWindowVisible($window)
Save-Screen 'azos-left.png'
# The buttons on the left, with the whole title bar of Notepad.
Press-Win
Start-Sleep 3
Click ($start[0] + 608) ($start[1] + 568)
Start-Sleep 2
# The panel closes by itself.
Click ($start[0] + 501) ($start[1] + 496)
Start-Sleep 3
function Press($down) { [AzOS.Keys]::mouse_event($(if ($down) { 2 } else { 4 }), 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 120 }
function Get-Left($window) { $at = [AzOS.Keys+RECT]::new(); [AzOS.Keys]::GetWindowRect($window, [ref]$at) | Out-Null; "$($at.left),$($at.top)" }
$notepad = (Get-Process notepad).MainWindowHandle
# Its title bar is above the other windows.
Move-Window $notepad 100 60 700 400
Start-Sleep 2
# A press in the middle of the bar moves the window, and brings it in front.
$from = Get-Left $notepad
[AzOS.Keys]::SetCursorPos(400, 75) | Out-Null
Start-Sleep -Milliseconds 300
Press $true
# Moves that go nowhere are not a second press.
foreach ($i in 1..3) { [AzOS.Keys]::mouse_event(1, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 20 }
for ($i = 1; $i -le 10; $i++) { [AzOS.Keys]::SetCursorPos(400 - 8 * $i, 75 + 10 * $i) | Out-Null; Start-Sleep -Milliseconds 40 }
Press $false
Start-Sleep 1
$to = Get-Left $notepad
$front = [AzOS.Keys]::GetForegroundWindow() -eq $notepad
# A click does not make it follow the pointer.
$title = [System.Windows.Forms.Cursor]::Position
Click $title.X $title.Y
Start-Sleep -Milliseconds 200
[AzOS.Keys]::SetCursorPos(($title.X + 60), ($title.Y + 60)) | Out-Null
Start-Sleep 1
$loose = $to -eq (Get-Left $notepad)
[AzOS.Keys]::SetCursorPos($title.X, $title.Y) | Out-Null
Start-Sleep -Milliseconds 300
Save-Screen 'azos-bar.png'
# A right click opens its menu.
foreach ($button in 8, 16) { [AzOS.Keys]::mouse_event($button, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 120 }
Start-Sleep 1
Save-Screen 'azos-bar-menu.png'
foreach ($up in 0, 2) { [AzOS.Keys]::keybd_event(0x1B, 0, $up, [UIntPtr]::Zero) }
Start-Sleep 1
# A double click maximizes it, then its cross closes it.
foreach ($i in 1, 2) { Press $true; Press $false }
Start-Sleep 2
$wide = [AzOS.Keys]::IsZoomed($notepad)
Save-Screen 'azos-bar-zoomed.png'
Click 20 ($before.Top + 47)
Start-Sleep 2
$shut = -not [AzOS.Keys]::IsWindowVisible($notepad)
# All the windows at once, by the keyboard: the first arrow shows where it starts, Enter goes there. Then the next one.
function Press-Keys($keys) { foreach ($up in 0, 2) { foreach ($key in $keys) { [AzOS.Keys]::keybd_event($key, 0, $up, [UIntPtr]::Zero) } } }
[uint32]$of = 0
$chosen = foreach ($arrows in 1, 2) {
    Press-Keys 0x11, 0x12, 0x57
    Start-Sleep 3
    for ($i = 0; $i -lt $arrows; $i++) { Press-Keys 0x27; Start-Sleep 1 }
    Save-Screen 'azos-overview.png'
    Press-Keys 0x0D
    Start-Sleep 2
    [AzOS.Keys]::GetForegroundWindow()
}
[AzOS.Keys]::GetWindowThreadProcessId($chosen[1], [ref]$of) | Out-Null
$went = $chosen[0] -ne $chosen[1] -and $of -ne (Get-Process azos).Id
Save-Screen 'azos-chosen.png'
# By the bar, then a click between the windows closes it.
Open-It 'All windows' ($size.Width - 191) 14
Start-Sleep 3
[AzOS.Keys]::GetWindowThreadProcessId([AzOS.Keys]::GetForegroundWindow(), [ref]$of) | Out-Null
$opened_again = $of -eq (Get-Process azos).Id
Save-Screen 'azos-overview-bar.png'
Click 6 300
Start-Sleep 2
[AzOS.Keys]::GetWindowThreadProcessId([AzOS.Keys]::GetForegroundWindow(), [ref]$of) | Out-Null
$out = $of -ne (Get-Process azos).Id
# A browser plays: the quick settings show it, and pause it.
Start-Process msedge "$browser\media --autoplay-policy=no-user-gesture-required $((Resolve-Path .github/media.html).Path)"
Start-Sleep 15
$plays = [string](target/release/azos-probe.exe media)
Open-It 'Quick settings' ($size.Width - 152) 14
Start-Sleep 3
Save-Screen 'azos-media.png'
Open-It 'Pause' ($size.Width - 90) 250
Start-Sleep 3
$paused = [string](target/release/azos-probe.exe media)
Save-Screen 'azos-paused.png'
Write-Host "Media: $plays then $paused"
# An app tells something: first Windows keeps it for itself, then the user of this machine allows AzOS to read it.
$not_yet = [string](target/release/azos-probe.exe notes)
$allow = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\userNotificationListener'
foreach ($key in $allow, "$allow\NonPackaged") { New-Item $key -Force | Out-Null; Set-ItemProperty $key Value Allow }
@'
[void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
[void][Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom, ContentType = WindowsRuntime]
$from = [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe')
foreach ($title in 'First note', 'Second note') {
    $toast = New-Object Windows.Data.Xml.Dom.XmlDocument
    $toast.LoadXml("<toast><visual><binding template='ToastGeneric'><text>$title</text><text>From a try of AzOS</text></binding></visual></toast>")
    $from.Show((New-Object Windows.UI.Notifications.ToastNotification $toast))
}
'@ | Set-Content target/note.ps1
powershell -File target/note.ps1
Start-Sleep 12
$told = [string[]](target/release/azos-probe.exe notes)
Save-Screen 'azos-dot.png'
Open-It 'Calendar' ($size.Width - 60) 14
Start-Sleep 3
Save-Screen 'azos-notes.png'
Open-It 'Remove' ($size.Width - 40) 430
Start-Sleep 5
$less = [string[]](target/release/azos-probe.exe notes)
Save-Screen 'azos-removed.png'
Open-It 'Clear all' ($size.Width - 50) 390
Start-Sleep 5
$none = [string[]](target/release/azos-probe.exe notes)
Press-Keys 0x1B
Write-Host "Notifications: first '$not_yet', then $($told.Count), $($less.Count) after one left, $($none.Count) at the end: $told"
Write-Host "All windows: one chosen: $went, opened by the bar: $opened_again, closed by a click: $out"
Write-Host "Title bar: from $from to $to, in front: $front, let go: $loose, maximized: $wide, closed: $shut"
Write-Host "Maximized: $zoomed, in the corner: '$corner', then closed: $left"
Get-Process $opened -ErrorAction SilentlyContinue | Where-Object Id -notin $there | Stop-Process -Force -ErrorAction SilentlyContinue

Get-Content $log
Write-Host "Free area: $before, then $([System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea)"
$azos = Get-Process azos -ErrorAction SilentlyContinue
$failed = $rescue.HasExited -or -not $azos -or (Get-Content $log)
$hidden = -not (Test-Taskbar)

# Another program draws the wallpaper, as Wallpaper Engine does. Veka then captures what is under the bar and the Dock,
# which leave the pictures of the screen.
$live = @'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Name W -Namespace L -MemberDefinition '[DllImport("user32.dll")] public static extern System.IntPtr GetShellWindow(); [DllImport("user32.dll")] public static extern System.IntPtr SetParent(System.IntPtr a, System.IntPtr b);'
$form = New-Object System.Windows.Forms.Form -Property @{ FormBorderStyle = 'None'; StartPosition = 'Manual'; BackColor = 'DeepPink'; ShowInTaskbar = $false }
$form.Bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$form.Add_Shown({ [L.W]::SetParent($form.Handle, [L.W]::GetShellWindow()) | Out-Null })
[System.Windows.Forms.Application]::Run($form)
'@
$live | Set-Content target/live.ps1
$wallpaper = Start-Process powershell -ArgumentList '-File', 'target/live.ps1' -PassThru -WindowStyle Hidden
Start-Sleep 12
Save-Screen 'azos-live.png'
Get-Content $log
$stayed = [bool](Get-Process azos -ErrorAction SilentlyContinue)
Stop-Process $wallpaper
Start-Sleep 4
Save-Screen 'azos-still.png'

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

# An update, from a folder that stands for the releases: the same programs, with the next number.
$folder = New-Item -ItemType Directory -Force target/try-update
Copy-Item target/release/azos*.exe $folder
$releases = (New-Item -ItemType Directory -Force target/try-releases).FullName
$next = [int]$env:AZOS_BUILD + 1
./.github/release.ps1 $next "$releases/latest/download" "$releases/download/build-$next"
$env:AZOS_RELEASES = "file:///$($releases -replace '\\', '/')"
$log = 'target/azos-update-log.txt'
$saved = "$env:APPDATA\AzOS\settings.json"
$options = Get-Content $saved -Raw | ConvertFrom-Json
$options.app | Add-Member dock_hides $true -Force
$options | ConvertTo-Json -Depth 9 | Set-Content $saved
$rescue = Start-Process "$folder/azos-rescue.exe" -ArgumentList "$folder\azos.exe" -PassThru -NoNewWindow -RedirectStandardError $log
for ($i = 0; $i -lt 40 -and -not (Test-Path "$folder/update/new/build"); $i++) { Start-Sleep 1 }
Start-Sleep 5
$old = (Get-Process azos).Id

# The Dock hides: a maximized window goes down to the edge, where the pointer calls the Dock over it.
function Get-Free { [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea.Bottom }
function Test-Dock {
    $at = [int]($size.Width / 2) + ([long]($size.Height - 44) -shl 32)
    [uint32]$of = 0
    [AzOS.Keys]::GetWindowThreadProcessId([AzOS.Keys]::WindowFromPoint($at), [ref]$of) | Out-Null
    $of -eq (Get-Process azos).Id
}
[AzOS.Keys]::SetCursorPos(300, 300) | Out-Null
Start-Process notepad -WindowStyle Maximized
Start-Sleep 5
# The Start menu of Windows is still open.
Press-Keys 0x1B
Start-Sleep 2
$bottom = Get-Free
$away = -not (Test-Dock)
Save-Screen 'azos-hidden.png'
[AzOS.Keys]::SetCursorPos($size.Width / 2, $size.Height - 1) | Out-Null
Start-Sleep 2
$came = Test-Dock
Save-Screen 'azos-called.png'
[AzOS.Keys]::SetCursorPos(300, 300) | Out-Null
Start-Sleep 2
$gone = -not (Test-Dock)
Save-Screen 'azos-left.png'
# The new version must not find itself.
Remove-Item -Recurse $releases
Open-It 'Quick settings' ($size.Width - 152) 14
Start-Sleep 4
Save-Screen 'azos-update.png'
Open-It 'Restart AzOS' ($size.Width - 100) 226
Start-Sleep 12
Save-Screen 'azos-updated.png'
Get-Content $log
$new = Get-Process azos -ErrorAction SilentlyContinue
$updated = $new -and $new.Id -ne $old -and (Test-Path "$folder/update/before-$next/azos.exe") -and -not $rescue.HasExited
Stop-Process $rescue
Get-Process azos -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep 3
$given = Get-Free
Write-Host "Dock: away: $away, called: $came, gone: $gone, free down to $bottom of $($size.Height), then $given, $($before.Bottom) at first"

if ($failed) { throw 'AzOS did not stay open without an error' }
if (-not $closed) { throw 'The cross of the preview did not close Notepad' }
if (-not ($covered.notepad -and $covered.chrome)) { throw 'The buttons of AzOS were not on the windows' }
if (-not ($zoomed -and $left)) { throw 'The buttons of AzOS did nothing' }
if ($from -eq $to -or -not ($front -and $loose -and $wide -and $shut)) { throw 'The title bar of AzOS did not do what the one of the app does' }
if (-not ($went -and $opened_again -and $out)) { throw 'The view of all the windows did not work' }
if (-not ($away -and $came -and $gone)) { throw 'The Dock did not hide and come back' }
if ($bottom -ne $size.Height - 1) { throw 'The Dock that hides kept its place' }
if ($given -ne $before.Bottom) { throw 'Windows did not get the edge of the screen back' }
if ($plays -notlike '*playing: true*' -or $paused -notlike '*playing: false*') { throw 'The quick settings did not pause what played' }
if (-not ($told.Count -ge 2 -and $less.Count -eq $told.Count - 1 -and -not $none)) { throw 'The notifications did not come and leave' }
if (-not $stayed) { throw 'AzOS did not stay open over a live wallpaper' }
if (-not $hidden) { throw 'The taskbar was still there' }
if (-not $back) { throw 'The taskbar did not come back' }

if (-not $updated) { throw 'AzOS did not update itself' }
