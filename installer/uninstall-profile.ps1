# Copyright (c) 2026 GPT-6
# Licensed under the MIT License. See LICENSE file in the project root for full license information.

param([bool]$PurgeProfile = $false)
$ErrorActionPreference = 'Stop'
function Remove-Profile {
    param([int]$Purge)
    $ErrorActionPreference = 'Stop'
    $local = [Environment]::GetFolderPath('LocalApplicationData')
    $registration = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\ALTRunNext_is1'
    $installDir = Get-ItemPropertyValue -LiteralPath $registration -Name InstallLocation
    $exe = Join-Path $installDir 'ALTRunNext.exe'
    $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    $profileDir = Join-Path $installDir "data\$sid"
    $legacyDir = Join-Path $local 'ALTRunNext'
    $datasets = @((Join-Path $profileDir 'shortcuts.tsv'), (Join-Path $legacyDir 'shortcuts.tsv'))
    $commands = @($datasets | ForEach-Object { '"{0}" --enable-launch --data "{1}"' -f $exe, $_ })
    $arguments = @($datasets | ForEach-Object { '--enable-launch --data "{0}" --add' -f $_ })

    $run = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey(
        'Software\Microsoft\Windows\CurrentVersion\Run', $true)
    if ($run) {
        try {
            foreach ($name in $run.GetValueNames()) {
                if ($name -match '^ALTRunNext-[0-9a-f]{16}$' -and
                    $run.GetValue($name) -in $commands) {
                    $run.DeleteValue($name)
                }
            }
        } finally { $run.Dispose() }
    }
    foreach ($name in 'ALTRunNext.lnk','ALTRunNext (installed).lnk') {
        $linkPath = Join-Path ([Environment]::GetFolderPath('SendTo')) $name
        if (![IO.File]::Exists($linkPath)) { continue }
        $link = (New-Object -ComObject WScript.Shell).CreateShortcut($linkPath)
        if ($link.TargetPath -eq $exe -and $link.Arguments -in $arguments) {
            [IO.File]::Delete($linkPath)
        }
    }
    if (!$Purge) { return }

    function Remove-OwnedFiles([string]$directory, [string]$files) {
        if ([IO.File]::GetAttributes($directory) -band [IO.FileAttributes]::ReparsePoint) { return }
        foreach ($file in [IO.Directory]::EnumerateFiles($directory)) {
            if ([IO.Path]::GetFileName($file) -match $files) { [IO.File]::Delete($file) }
        }
        if (![IO.Directory]::GetFileSystemEntries($directory).Length) {
            [IO.Directory]::Delete($directory)
        }
    }

    foreach ($profile in $profileDir, $legacyDir) {
        if (![IO.Directory]::Exists($profile) -or
            ([IO.File]::GetAttributes($profile) -band [IO.FileAttributes]::ReparsePoint)) { continue }
        $id = 'item-[0-9a-f]+-[0-9a-f]+-[0-9a-f]+'
        foreach ($directory in [IO.Directory]::GetDirectories($profile)) {
            $name = [IO.Path]::GetFileName($directory)
            if ($name -match "^altrun-media-$id$") {
                Remove-OwnedFiles $directory '^(background\.bin|notify\.wav)$'
            } elseif ($name -eq 'shortcuts.tsv.restore' -or $name -match "^\.altrun-restore-finished-$id$") {
                Remove-OwnedFiles $directory '^((old|absent|pending|next)-[0-2]|prepared|committed|media)$'
            }
        }
        $owned = "^shortcuts\.(tsv|settings\.ini|state\.tsv)(\.bak)?$|^ALTRunNext-before-restore-$id\.zip$"
        Remove-OwnedFiles $profile ($owned + "|^\.altrun-write-$id$|^shortcuts\.(stage-$id|altrun-tmp-\d+-\d+)$")
    }
}

$result = Invoke-DesktopUser ${function:Remove-Profile} ([int]$PurgeProfile)
if ($result -ne 0) { throw "Profile cleanup failed: $result" }
