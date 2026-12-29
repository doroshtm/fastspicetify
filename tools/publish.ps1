# makes the zip for a release: both programs with no path of this computer in them, and the licences
param([Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$user = $env:USERPROFILE
# the app compares this with the newest release, so a wrong one would update for ever or never
if((Get-Content "$root\engine\Cargo.toml" -Raw) -notmatch "(?m)^version = `"$([regex]::Escape($Version))`"") {
    throw "engine\Cargo.toml has another version than $Version"
}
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
# the updater looks for exactly these names, whichever compiler was used
$name = "fastspicetify-v$Version-x86_64-pc-windows-msvc"
$folder = "$dist\$name"
if(Test-Path $folder) {
    Remove-Item -Recurse -Force $folder
}
New-Item -ItemType Directory $folder | Out-Null
Copy-Item "$dist\fastspicetify.exe", "$dist\fastspicetify_cli.exe", "$root\LICENSE", "$root\THIRD-PARTY-NOTICES.md" $folder
# with this beside it the app may replace itself
[IO.File]::WriteAllText("$folder\fastspicetify-portable.txt", "fastspicetify-portable-v1`n")
$zip = "$dist\$name.zip"
if(Test-Path $zip) {
    Remove-Item $zip
}
# Compress-Archive writes the folder with backslashes, which the updater would not find
& "$env:SystemRoot\System32\tar.exe" -a -c -f $zip -C $dist $name
if($LASTEXITCODE -ne 0) {
    throw "tar failed with $LASTEXITCODE"
}
Remove-Item -Recurse -Force $folder
"made $zip, now run tools/checksums.sh $Version"
