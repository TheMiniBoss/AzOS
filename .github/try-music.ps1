# Starts AzOS and plays songs made here in its Music: what their files say, the next one, the keys of the keyboard.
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
[DllImport("user32.dll")] public static extern bool ClientToScreen(System.IntPtr window, ref POINT point);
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


# A silent song, with its title, its artist, its album and a red cover.
function New-Song($name, $title, $track, $seconds) {
    $picture = New-Object System.Drawing.Bitmap 200, 200
    [System.Drawing.Graphics]::FromImage($picture).Clear([System.Drawing.Color]::Red)
    $cover = New-Object System.IO.MemoryStream
    $picture.Save($cover, [System.Drawing.Imaging.ImageFormat]::Jpeg)
    $latin = [System.Text.Encoding]::Latin1
    $tags = [System.Collections.Generic.List[byte]]::new()
    function Add-Tag($id, [byte[]]$data) {
        $tags.AddRange($latin.GetBytes($id))
        $size = [BitConverter]::GetBytes([uint32]$data.Length); [Array]::Reverse($size)
        $tags.AddRange([byte[]]$size); $tags.AddRange([byte[]](0, 0)); $tags.AddRange($data)
    }
    Add-Tag 'TIT2' ([byte[]](, 0) + $latin.GetBytes($title))
    Add-Tag 'TPE1' ([byte[]](, 0) + $latin.GetBytes('Somebody'))
    Add-Tag 'TALB' ([byte[]](, 0) + $latin.GetBytes('Silence'))
    Add-Tag 'TRCK' ([byte[]](, 0) + $latin.GetBytes("$track"))
    Add-Tag 'APIC' ([byte[]](, 0) + $latin.GetBytes('image/jpeg') + [byte[]](0, 3, 0) + $cover.ToArray())
    $size = $tags.Count
    $file = [System.IO.File]::Create("$songs/$name")
    $file.Write([byte[]](0x49, 0x44, 0x33, 3, 0, 0, (($size -shr 21) -band 127), (($size -shr 14) -band 127), (($size -shr 7) -band 127), ($size -band 127)))
    $file.Write($tags.ToArray())
    # MPEG 1 layer 3, 128 kb/s, 44100 Hz: 417 bytes for 1152 samples.
    $frame = [byte[]]::new(417); $frame[0] = 0xFF; $frame[1] = 0xFB; $frame[2] = 0x90
    for ($i = 0; $i -lt $seconds * 38; $i++) { $file.Write($frame) }
    $file.Close()
}
$songs = "$([Environment]::GetFolderPath('MyMusic'))/Silence"
New-Item -ItemType Directory -Force $songs | Out-Null
New-Song '1.mp3' 'First silence' 1 20
New-Song '2.mp3' 'Second silence' 2 300
Set-Content "$songs/3.mp3" 'not a song'

$wrong = @()
function Check($what, $right) {
    Write-Host "${what}: $right"
    if (-not $right) { $script:wrong += $what }
}
# What Windows says an app plays.
function Plays { "$(target/release/azos-probe.exe media)" -replace 'rgba: \[.*?\]', 'rgba' }
function Comes($what, $seconds) {
    for ($i = 0; $i -lt $seconds; $i++) {
        $now = Plays
        if ($now -match $what) { return $true }
        Start-Sleep 1
    }
    Write-Host "still $now"
    $false
}
function Press($key) { foreach ($up in 0, 2) { [AzOS.Try]::keybd_event($key, 0, $up, [UIntPtr]::Zero) } }

$log = 'target/azos-music-log.txt'
$azos = Start-Process target/release/azos.exe -PassThru -NoNewWindow -RedirectStandardError $log
Start-Sleep 15
Press 0x5B
Start-Sleep 3
[System.Windows.Forms.SendKeys]::SendWait('music')
Start-Sleep 2
Save-Screen 'azos-music-search.png'
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
Start-Sleep 6
$window = [AzOS.Try]::GetForegroundWindow()
[uint32]$process = 0
[AzOS.Try]::GetWindowThreadProcessId($window, [ref]$process) | Out-Null
Save-Screen 'azos-music-all.png'
Check 'opened' ($process -eq $azos.Id)
$origin = [AzOS.Try+POINT]::new()
[AzOS.Try]::ClientToScreen($window, [ref]$origin) | Out-Null
# The first song.
[AzOS.Try]::SetCursorPos(($origin.x + 150), ($origin.y + 120)) | Out-Null
Start-Sleep -Milliseconds 300
foreach ($how in 2, 4) { [AzOS.Try]::mouse_event($how, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 100 }
if (Get-PnpDevice -Class AudioEndpoint -Status OK -ErrorAction SilentlyContinue) {
    Check 'the first one plays' (Comes 'First silence.*Somebody.*Some\(Icon.*playing: true' 15)
    Save-Screen 'azos-music.png'
    Check 'the next one by itself' (Comes 'Second silence.*playing: true' 60)
    Press 0xB3
    Check 'paused by the keyboard' (Comes 'Second silence.*playing: false' 15)
    Press 0xB1
    Check 'back by the keyboard' (Comes 'First silence.*playing: true' 15)
    Save-Screen 'azos-music-back.png'
} else {
    # Windows plays nothing without a loudspeaker, not even silence: only the words of AzOS are left to look at.
    Write-Host 'no loudspeaker here'
    Start-Sleep 5
    Save-Screen 'azos-music.png'
}

Get-Content $log
$failed = $azos.HasExited -or (Get-Content $log)
Stop-Process $azos -Force -ErrorAction SilentlyContinue
Remove-Item $songs -Recurse -ErrorAction SilentlyContinue
if ($failed) { throw 'AzOS did not stay open without an error' }
if ($wrong) { throw "Music went wrong: $($wrong -join ', ')" }
