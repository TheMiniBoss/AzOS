# Publishes the programs of this run, in `target/release`, where AzOS looks for its updates.
$ErrorActionPreference = 'Stop'
$folder = 'target/publish'
./.github/release.ps1 $env:AZOS_BUILD $folder $folder
# For the first time, by hand.
Compress-Archive -Force "$folder/*.exe" "$folder/AzOS.zip"
$version = (Select-String '^version = "(.+)"' Cargo.toml).Matches[0].Groups[1].Value
$notes = "Windows 11. The first time: unpack ``AzOS.zip`` and start ``azos-rescue azos.exe``. AzOS then updates itself."
# A draft until every file is there.
gh release create "build-$env:AZOS_BUILD" --target $env:GITHUB_SHA --latest --title "AzOS $version ($env:AZOS_BUILD)" --notes $notes (Get-ChildItem $folder).FullName
if ($LASTEXITCODE) { throw 'The release was not published' }
