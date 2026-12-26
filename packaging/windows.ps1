# Adapted from JacaPlan's installer build. See NOTICE.
param(
    [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version,
    [switch]$TestInstall
)
$ErrorActionPreference = 'Stop'

$base = "$PSScriptRoot\..\dist\cydervis-$Version-windows-x86_64"
function Test-CyderVisServer([string]$Executable) {
    $expected = @(Get-Content "$PSScriptRoot\cyder-can-utils-versions.txt")[-1]
    $previous = $env:CYDERVIS_CANSERVER
    try {
        $env:CYDERVIS_CANSERVER = $null
        $actual = & $Executable canserver --version | Out-String
        if ($LASTEXITCODE -ne 0 -or $actual.Trim() -ne "canserver $expected") {
            throw "No compatible bundled CAN server in $Executable"
        }
    } finally {
        $env:CYDERVIS_CANSERVER = $previous
    }
}
Test-CyderVisServer -Executable "$base.exe"

$compiler = @(${env:ProgramFiles(x86)}, $env:ProgramFiles) |
    ForEach-Object { Join-Path $_ 'Inno Setup 6\ISCC.exe' } |
    Where-Object { Test-Path $_ -PathType Leaf } | Select-Object -First 1
if (-not $compiler) { $compiler = (Get-Command ISCC.exe -CommandType Application).Source }
# build.rs generates a multi-resolution icon for the executable.
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$PSScriptRoot\..\target" }
$icon = Get-ChildItem "$target\release\build" -Filter 'cydervis.ico' -File -Recurse |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $icon) { throw 'Build the release executable before running Inno Setup.' }
& $compiler "/DAppVersion=$Version" "/DAppIcon=$($icon.FullName)" "$PSScriptRoot\windows.iss"
if ($LASTEXITCODE -ne 0) { throw 'Inno Setup compilation failed' }

if ($TestInstall) {
    # Run only in a fresh Windows CI profile.
    $dir = Join-Path $env:LOCALAPPDATA 'Programs\CyderVis'
    $shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'CyderVis.lnk'
    $commands = 'Project','Workspace' | ForEach-Object { "HKCU:\Software\Classes\CyderVis.$_\shell\open\command" }
    foreach ($path in @($dir, $shortcut) + $commands) {
        if (Test-Path $path) { throw "Test requires a clean profile. Found $path" }
    }
    $flags = '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART'
    $setup = Start-Process "$base-setup.exe" -ArgumentList $flags -PassThru -Wait
    if ($setup.ExitCode -ne 0) { throw 'Install failed' }
    $installed = "$dir\cydervis.exe"
    $link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
    if ($link.TargetPath -ne $installed -or
        (Get-FileHash $installed).Hash -ne (Get-FileHash "$base.exe").Hash) {
        throw 'Invalid installed binary or Start menu shortcut'
    }
    Test-CyderVisServer -Executable $installed
    foreach ($command in $commands) {
        if ((Get-Item $command).GetValue('') -ne ('"{0}" "%1"' -f $installed)) {
            throw "Invalid association at $command"
        }
    }
    $uninstall = Start-Process "$dir\unins000.exe" -ArgumentList $flags -PassThru -Wait
    if ($uninstall.ExitCode -ne 0) { throw 'Uninstall failed' }
    foreach ($path in @($installed, $shortcut) + $commands) {
        if (Test-Path $path) { throw "Uninstall left $path" }
    }
}
