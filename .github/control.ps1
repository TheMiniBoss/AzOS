# What the tries do to the machine, without AzOS: pictures in the log, the mouse and the Windows key.
. ([scriptblock]::Create(((Get-Content .github/try-azos.ps1 -Raw) -split '# The machine shows a plain color')[0]))
Start-Process notepad
for ($i = 0; $i -lt 50; $i++) {
    Press-Win
    Start-Sleep 2
    Click 400 400
    Save-Screen "azos-control.png"
    Start-Sleep 2
}
