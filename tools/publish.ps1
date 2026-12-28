# makes the zip for a release: both programs with no path of this computer in them, and the licences
param([Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$user = $env:USERPROFILE
[Diagnostics.Process]::GetCurrentProcess().PriorityClass = 'BelowNormal'
# these last as long as the window, and would change what is built in it later
$names = 'CARGO_ENCODED_RUSTFLAGS', 'CFLAGS', 'CXXFLAGS', 'CARGO_PROFILE_RELEASE_STRIP', 'CARGO_TARGET_DIR'
$before = @{}
foreach($name in $names) {
    $before[$name] = [Environment]::GetEnvironmentVariable($name)
}
$built = "$root\spotifast\target\publish"
try {
    # rust and the c compiler each write where a file was into what they build. the last match wins, so the widest goes first
    $env:CARGO_ENCODED_RUSTFLAGS = @("--remap-path-prefix=$user=home", "--remap-path-prefix=$user\.cargo=cargo", "--remap-path-prefix=$root=fastspicetify") -join [char]0x1f
    $env:CFLAGS = $env:CXXFLAGS = "-ffile-prefix-map=$user=home -ffile-prefix-map=$root=fastspicetify"
    $env:CARGO_PROFILE_RELEASE_STRIP = 'symbols'
    $env:CARGO_TARGET_DIR = $built
    foreach($build in @(@("$root\spotifast", @('--no-default-features')), @("$root\engine", @()))) {
        Push-Location $build[0]
        $ErrorActionPreference = 'Continue'
        & "$user\.cargo\bin\cargo.exe" build --release @($build[1])
        $ErrorActionPreference = 'Stop'
        Pop-Location
        if($LASTEXITCODE -ne 0) {
            throw "cargo failed with $LASTEXITCODE"
        }
    }
} finally {
    foreach($name in $names) {
        [Environment]::SetEnvironmentVariable($name, $before[$name])
    }
}
$dist = "$root\dist"
New-Item -ItemType Directory -Force $dist | Out-Null
Copy-Item "$built\release\spotifast.exe" "$dist\fastspicetify.exe"
Copy-Item "$built\release\fastspicetify_cli.exe" $dist
foreach($program in 'fastspicetify.exe', 'fastspicetify_cli.exe') {
    $text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes("$dist\$program"))
    if($text.Contains((Split-Path $user -Leaf) + '\') -or $text.Contains($user)) {
        throw "$program still names a folder of this computer"
    }
}
$zip = "$dist\fastspicetify-$Version-windows-x64.zip"
Compress-Archive -Force -DestinationPath $zip -Path "$dist\fastspicetify.exe", "$dist\fastspicetify_cli.exe", "$root\LICENSE", "$root\THIRD-PARTY-NOTICES.md"
Get-FileHash $zip | Select-Object Hash, Path | Format-List
