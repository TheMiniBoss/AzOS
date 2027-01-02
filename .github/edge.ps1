Add-Type -AssemblyName System.Runtime.WindowsRuntime
[void][Windows.UI.Notifications.Management.UserNotificationListener, Windows.UI.Notifications, ContentType = WindowsRuntime]
[void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
[void][Windows.UI.Notifications.UserNotification, Windows.UI.Notifications, ContentType = WindowsRuntime]
[void][Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom, ContentType = WindowsRuntime]
$asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' } | Select-Object -First 1
function Wait-It($op, $type) { $t = $asTask.MakeGenericMethod($type).Invoke($null, @($op)); if (-not $t.Wait(15000)) { throw 'no answer' }; $t.Result }
function Say($t) { Write-Host "EDGE $t" }
Say (Get-CimInstance Win32_OperatingSystem).Caption
foreach ($root in 'HKLM:', 'HKCU:') { $k = "$root\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\userNotificationListener"; Get-ChildItem $k -ErrorAction SilentlyContinue | ForEach-Object { Say "$root sub $($_.PSChildName)" }; Say "$root was $((Get-ItemProperty $k -ErrorAction SilentlyContinue).Value)"; New-Item $k -Force | Out-Null; Set-ItemProperty $k Value Allow; New-Item "$k\NonPackaged" -Force | Out-Null; Set-ItemProperty "$k\NonPackaged" Value Allow }
Start-Sleep 2
$l = [Windows.UI.Notifications.Management.UserNotificationListener]::Current
try { Say "status $($l.GetAccessStatus())" } catch { Say "status: $_" }
try { Say "asked $(Wait-It $l.RequestAccessAsync() ([Windows.UI.Notifications.Management.UserNotificationListenerAccessStatus]))" } catch { Say "ask: $_" }
try { Say "status $($l.GetAccessStatus())" } catch { Say "status: $_" }
$list = [System.Collections.Generic.IReadOnlyList[Windows.UI.Notifications.UserNotification]]
function Show-All($when) {
  try { $all = Wait-It $l.GetNotificationsAsync(1) $list; Say "$when count $($all.Count)"
    foreach ($n in $all) { $b = $n.Notification.Visual.GetBinding('ToastGeneric'); Say "  $($n.Id) $($n.AppInfo.DisplayInfo.DisplayName) [$($n.AppInfo.AppUserModelId)] $($n.CreationTime) : $(($b.GetTextElements() | ForEach-Object { $_.Text }) -join ' | ')" } ; $script:all = $all } catch { Say "$when list: $($_.Exception.InnerException.InnerException)" } }
Show-All 'before'
$x = New-Object Windows.Data.Xml.Dom.XmlDocument
$x.LoadXml('<toast><visual><binding template="ToastGeneric"><text>Hello</text><text>From a try</text></binding></visual></toast>')
$id = '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe'; Say "as $id"
try { [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($id).Show((New-Object Windows.UI.Notifications.ToastNotification $x)) } catch { Say "toast: $_" }
Start-Sleep 3; Show-All 'after'
try { Register-ObjectEvent $l NotificationChanged -Action {} -ErrorAction Stop | Out-Null; Say 'event ok' } catch { Say "event: $_" }
if ($all) { try { $l.RemoveNotification($all[0].Id); Start-Sleep 1; Show-All 'removed' } catch { Say "remove: $_" } }
Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\userNotificationListener' -ErrorAction SilentlyContinue | Out-String | Write-Host
