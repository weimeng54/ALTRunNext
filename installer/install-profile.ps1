# Copyright (c) 2026 GPT-6.1 Sol
# Licensed under the MIT License. See LICENSE file in the project root for full license information.

# Executed with the desktop user's token, only on a first install.
function Set-InstalledIntegrations {
    param([int]$Options, [string]$Directory)
    $ErrorActionPreference = 'Stop'
    $arp = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\ALTRunNext_is1'
    if (!$Directory) { $Directory = Get-ItemPropertyValue -LiteralPath $arp -Name InstallLocation }
    $app = Join-Path $Directory 'ALTRunNext.exe'
    function Test-PortableTarget([string]$target) {
        if ($target -eq $app -or ![IO.Path]::IsPathRooted($target)) { return $false }
        if ([IO.Path]::GetFileName($target) -notin 'ALTRunNext.exe','ALTRunModern.exe') {
            if (![IO.File]::Exists($target) -or
                [Diagnostics.FileVersionInfo]::GetVersionInfo($target).OriginalFilename -ne 'ALTRunNext.exe') { return $false }
        }
        $directory = [IO.Path]::GetDirectoryName($target)
        return $directory -and ![IO.File]::Exists([IO.Path]::Combine($directory, 'ALTRunNext.installed'))
    }

    $run = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\Microsoft\Windows\CurrentVersion\Run', $true)
    $approved = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run', $true)
    $removedRuns = @{}
    $removedStates = @{}
    $removedLinks = @{}
    try {
        if ($run) {
            foreach ($name in $run.GetValueNames()) {
                if ($name -notmatch '^ALTRun(Next|Modern)-[0-9a-f]{16}$' -or $run.GetValueKind($name) -ne 'String') { continue }
                $command = $run.GetValue($name)
                if ($command -notmatch '^"([^"]+)" --enable-launch --data "[^"]+"$' -or
                    !(Test-PortableTarget $Matches[1])) { continue }
                $run.DeleteValue($name)
                $removedRuns[$name] = $command
                if ($approved -and ($state = $approved.GetValue($name)) -is [byte[]]) {
                    $approved.DeleteValue($name)
                    $removedStates[$name] = $state
                }
            }
        }
        $folder = [Environment]::GetFolderPath('SendTo')
        $shell = New-Object -ComObject WScript.Shell
        $links = if ([IO.Directory]::Exists($folder)) { [IO.Directory]::GetFiles($folder, 'ALTRun*.lnk') }
        foreach ($path in $links) {
            if ([IO.Path]::GetFileName($path) -notmatch '^(ALTRunNext|ALTRunModern-[0-9a-f]{16})\.lnk$') { continue }
            $link = $shell.CreateShortcut($path)
            if ($link.Arguments -notmatch '^--enable-launch --data "[^"]+" --add$' -or
                !(Test-PortableTarget $link.TargetPath)) { continue }
            $original = [IO.File]::ReadAllBytes($path)
            [IO.File]::Delete($path)
            $removedLinks[$path] = $original
        }
        $process = Start-Process -FilePath $app -ArgumentList "--configure-installed-integrations $Options" -Wait -PassThru
        if ($process.ExitCode -ne 0) { throw "Could not register installed integrations: $($process.ExitCode)" }
    } catch {
        foreach ($path in $removedLinks.Keys) { [IO.File]::WriteAllBytes($path, $removedLinks[$path]) }
        foreach ($name in $removedRuns.Keys) { $run.SetValue($name, $removedRuns[$name], 'String') }
        foreach ($name in $removedStates.Keys) { $approved.SetValue($name, $removedStates[$name], 'Binary') }
        throw
    } finally {
        if ($run) { $run.Dispose() }
        if ($approved) { $approved.Dispose() }
    }
}
