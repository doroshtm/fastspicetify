# makes dist\fastspicetify.exe (with Spicetify themes) and dist\fastspicetify_cli.exe from a clean spotifast
param([switch]$Demo)
$ErrorActionPreference = 'Stop'
$version = '0.19.0'
$root = $PSScriptRoot
$cargo = "$env:USERPROFILE\.cargo\bin\cargo.exe"

function Invoke-Checked([string]$program, [string[]]$arguments) {
    # cargo and git report progress as errors, only the exit code counts
    $ErrorActionPreference = 'Continue'
    & $program @arguments
    if($LASTEXITCODE -ne 0) {
        throw "$program $($arguments -join ' ') failed with $LASTEXITCODE"
    }
}

if(-not (Test-Path "$root\spotifast")) {
    # the patch has unix line endings, so the checkout needs them too
    Invoke-Checked git @('clone', '--depth', '1', '--branch', "v$version", '-c', 'core.autocrlf=false', 'https://github.com/crmne/spotifast.git', "$root\spotifast")
    try {
        Invoke-Checked git @('-C', "$root\spotifast", 'apply', "$root\patches\spotifast-$version.patch")
    } catch {
        # without the patch it would build the original app the next time
        Remove-Item -Recurse -Force "$root\spotifast"
        throw
    }
}

# milkdrop needs clang and vcpkg, and the Soloist adapter is only tested with Microsoft's compiler
$features = @('--no-default-features')
if($Demo) {
    $features += @('--features', 'demo')
}
Push-Location "$root\spotifast"
try {
    Invoke-Checked $cargo (@('build', '--release', '--target-dir', "$root\spotifast\target") + $features)
} finally {
    Pop-Location
}
Push-Location "$root\engine"
try {
    Invoke-Checked $cargo @('build', '--release', '--target-dir', "$root\engine\target")
} finally {
    Pop-Location
}
New-Item -ItemType Directory -Force "$root\dist" | Out-Null
# spotifast's updater only replaces a file named spotifast.exe
Copy-Item "$root\spotifast\target\release\spotifast.exe" "$root\dist\fastspicetify.exe"
Copy-Item "$root\engine\target\release\fastspicetify_cli.exe" "$root\dist"
"done: $root\dist"
