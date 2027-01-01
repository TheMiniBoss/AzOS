# Publishes the build where AzOS looks for its updates. Only the programs leave this repository.
$ErrorActionPreference = 'Stop'
$repository = 'TheMiniBoss/AzOS-Releases'
if (-not $env:GH_TOKEN) {
    Write-Host "::warning::No RELEASES_TOKEN secret: this build is not published."
    exit 0
}
$folder = 'target/publish'
./.github/release.ps1 $env:AZOS_BUILD $folder $folder
# For the first time, by hand.
Compress-Archive -Force "$folder/*.exe" "$folder/AzOS.zip"
$version = (Select-String '^version = "(.+)"' Cargo.toml).Matches[0].Groups[1].Value
$notes = "Windows 11. The first time: unpack ``AzOS.zip`` and start ``azos-rescue azos.exe``. AzOS then updates itself."
# A draft until every file is there.
gh release create "build-$env:AZOS_BUILD" -R $repository --latest --title "AzOS $version ($env:AZOS_BUILD)" --notes $notes (Get-ChildItem $folder).FullName
if ($LASTEXITCODE) { throw 'The release was not published' }
