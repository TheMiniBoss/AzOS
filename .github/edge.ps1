Add-Type -AssemblyName System.Windows.Forms
Add-Type -Name K -Namespace E -MemberDefinition @'
public struct RECT { public int left, top, right, bottom; }
[StructLayout(LayoutKind.Sequential)] public struct ABD { public int size; public System.IntPtr window; public uint message; public uint edge; public RECT at; public System.IntPtr param; }
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr FindWindow(string name, string title);
[DllImport("user32.dll")] public static extern bool ShowWindow(System.IntPtr window, int how);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(System.IntPtr window);
[DllImport("user32.dll")] public static extern bool GetWindowRect(System.IntPtr window, ref RECT at);
[DllImport("user32.dll")] public static extern System.IntPtr SendMessage(System.IntPtr window, uint message, System.IntPtr w, System.IntPtr l);
[DllImport("user32.dll", SetLastError = true)] public static extern bool SystemParametersInfo(uint action, uint a, ref RECT b, uint how);
[DllImport("shell32.dll")] public static extern System.IntPtr SHAppBarMessage(uint message, ref ABD data);
'@
$tray = [E.K]::FindWindow('Shell_TrayWnd', [NullString]::Value)
Start-Process notepad -WindowStyle Maximized; Start-Sleep 4
$pad = (Get-Process notepad).MainWindowHandle
function Tell($what) {
    $free = [E.K+RECT]::new(); [E.K]::SystemParametersInfo(0x30, 0, [ref]$free, 0) | Out-Null
    $at = [E.K+RECT]::new(); [E.K]::GetWindowRect($pad, [ref]$at) | Out-Null
    Write-Host "EDGE $what : free $($free.top)-$($free.bottom) notepad $($at.top)-$($at.bottom) taskbar $([E.K]::IsWindowVisible($tray))"
}
function Set-Free($how, $bottom) { $r = [E.K+RECT]::new(); $r.right = 1024; $r.bottom = $bottom; Write-Host "EDGE set $([E.K]::SystemParametersInfo(0x2F, 0, [ref]$r, $how)) $([Runtime.InteropServices.Marshal]::GetLastWin32Error())" }
function Watch($what) { foreach ($ms in 100, 900, 3000) { Start-Sleep -Milliseconds $ms; Tell "$what +$ms" } }
Tell 'start'
[E.K]::ShowWindow($tray, 0) | Out-Null; Watch 'taskbar hidden'
Set-Free 2 767; Watch 'A sent'
Set-Free 0 767; Watch 'B quiet'
[E.K]::SendMessage($pad, 0x1A, 0x2F, 0) | Out-Null; Watch 'B told notepad'
[E.K]::ShowWindow($pad, 9) | Out-Null; [E.K]::ShowWindow($pad, 3) | Out-Null; Watch 'B maximized again'
Start-Process charmap; Watch 'B another app'
$d = [E.K+ABD]::new(); $d.size = [Runtime.InteropServices.Marshal]::SizeOf($d); $d.window = $tray
Write-Host "EDGE state $([E.K]::SHAppBarMessage(4, [ref]$d))"
$d.param = 1; [E.K]::SHAppBarMessage(10, [ref]$d) | Out-Null; Watch 'C autohide'
[E.K]::ShowWindow($tray, 0) | Out-Null; Watch 'C autohide, hidden'
$d.param = 0; [E.K]::SHAppBarMessage(10, [ref]$d) | Out-Null; Watch 'C back'
