# Copyright (c) 2026 GPT-6
# Licensed under the MIT License. See LICENSE file in the project root for full license information.

"""Exercise both distributions on a disposable Windows runner."""
import ctypes
from contextlib import contextmanager
from ctypes import wintypes
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time
import winreg
from zipfile import ZipFile
from installer_dialog import start_installer, exercise_wizard


def require(condition, message):
    if not condition:
        raise RuntimeError(message)
    print(message, flush=True)


def registration(current_user=False):
    key = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\ALTRunNext_is1"
    hive = winreg.HKEY_CURRENT_USER if current_user else winreg.HKEY_LOCAL_MACHINE
    try:
        with winreg.OpenKey(hive, key, 0, winreg.KEY_READ | winreg.KEY_WOW64_64KEY) as handle:
            return {field: winreg.QueryValueEx(handle, field)[0] for field in
                    ("InstallLocation", "DisplayName", "DisplayVersion", "UninstallString")}
    except FileNotFoundError:
        return {}


def hashes(directory):
    return {p.relative_to(directory): hashlib.sha256(p.read_bytes()).hexdigest()
            for p in directory.rglob("*") if p.is_file()}


def create_shell_entries(directory, data, name):
    exe = directory / "ALTRunNext.exe"
    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, run_key) as handle:
        winreg.SetValueEx(handle, name, 0, winreg.REG_SZ, f'"{exe}" --enable-launch --data "{data}"')
    command = """
        $ErrorActionPreference = 'Stop'
        $path = Join-Path ([Environment]::GetFolderPath('SendTo')) 'ALTRunNext.lnk'
        $link = (New-Object -ComObject WScript.Shell).CreateShortcut($path)
        $link.TargetPath = $env:TEST_EXE
        $link.Arguments = '--enable-launch --data "' + $env:TEST_DATA + '" --add'
        $link.Save()
        $path
    """
    path = subprocess.check_output(["pwsh", "-NoProfile", "-Command", command],
                                   env={**os.environ, "TEST_EXE": str(exe), "TEST_DATA": str(data)}, text=True)
    return Path(path.strip())


def registered_run(name, key=None):
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key or run_key) as handle:
        try:
            return winreg.QueryValueEx(handle, name)[0]
        except FileNotFoundError:
            return None


def verify_upgrade_rollback(setup, installed):
    before = hashes(installed)
    entry = registration()
    kernel = ctypes.windll.kernel32
    kernel.CreateFileW.restype = wintypes.HANDLE
    file = kernel.CreateFileW(str(installed / "languages/fr.json"), 0x80000000, 1, None, 3, 0, None)
    if file == wintypes.HANDLE(-1).value:
        raise RuntimeError("Could not lock the synthetic language file")
    try:
        install(setup, "locked-resource", expect_failure=True)
    finally:
        kernel.CloseHandle(wintypes.HANDLE(file))
    require(hashes(installed) == before and registration() == entry,
            "A locked resource rolls back the upgrade and retains the previous uninstaller")


def install(exe, log, *options, expect_failure=False, expected_code=None):
    # NSIS parses the entire unquoted tail after /D= as the directory.
    result = start_installer(exe, " ".join(("/S", *options)))
    result.wait(120)
    correct = result.returncode == expected_code if expected_code is not None else (result.returncode != 0) == expect_failure
    if not correct:
        raise RuntimeError(f"{log} returned {result.returncode}")


@contextmanager
def running_launcher(directory, arguments=()):
    user = ctypes.windll.user32
    user.FindWindowExW.restype = wintypes.HWND
    process = subprocess.Popen([directory / "ALTRunNext.exe", *arguments, "--safe-mode", "--show"])
    try:
        for _ in range(150):
            window = wintypes.HWND()
            while window := user.FindWindowExW(None, window, "ALTRun.Native.PerformanceProbe", None):
                window = wintypes.HWND(window)
                owner = wintypes.DWORD()
                user.GetWindowThreadProcessId(window, ctypes.byref(owner))
                if owner.value == process.pid:
                    break
            if window:
                break
            time.sleep(0.1)
        else:
            raise RuntimeError("Launcher did not create its window")
        yield window
        if process.poll() is None:
            user.PostMessageW(window, 0x111, 18002, 0)  # Exit from tray
        require(process.wait(15) == 0, f"{directory.name} launcher started and exited")
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()


def launch(directory, while_running=None, arguments=()):
    with running_launcher(directory, arguments) as window:
        if while_running:
            while_running(window)


def shell_state(directory, profile, current_user=False):
    command = """
        $shell = New-Object -ComObject WScript.Shell
        $result = @{}
        foreach ($folder in 'CommonPrograms','CommonDesktopDirectory','Programs','DesktopDirectory','SendTo') {
            $path = Join-Path ([Environment]::GetFolderPath($folder)) 'ALTRunNext.lnk'
            $result[$folder] = if (Test-Path -LiteralPath $path) {
                $link = $shell.CreateShortcut($path)
                @($link.TargetPath, $link.Arguments)
            }
        }
        $result | ConvertTo-Json -Compress
    """
    state = json.loads(subprocess.check_output(["pwsh", "-NoProfile", "-Command", command], text=True))
    exe = str(directory / "ALTRunNext.exe")
    data = profile / "shortcuts.tsv"
    run_value = f'"{exe}" --enable-launch --data "{data}"'
    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, run_key) as key:
        runs = [winreg.EnumValue(key, i)[1] for i in range(winreg.QueryInfoKey(key)[1])]
    programs = "Programs" if current_user else "CommonPrograms"
    desktop = "DesktopDirectory" if current_user else "CommonDesktopDirectory"
    return (state[programs] == [exe, "--show"], state[desktop] == [exe, "--show"],
            run_value in runs, state["SendTo"] == [exe, run_value.split('" ', 1)[1] + " --add"])


def check_settings_after_takeover(launcher, directory, profile):
    user = ctypes.windll.user32
    user.GetDlgItem.restype = wintypes.HWND
    user.SendMessageW(launcher, 0x111, 18005, 0)  # Open Settings
    for _ in range(150):
        settings = wintypes.HWND(user.FindWindowW("ALTRun.Native.Settings", None))
        if settings and user.IsWindowVisible(settings) and user.GetDlgItem(settings, 2401):
            break
        time.sleep(0.1)
    else:
        raise RuntimeError("Installed Settings did not open")
    for field, expected in [(2400, (True, False)), (2401, (True, True)),
                            (2400, (False, True)), (2401, (False, False))]:
        user.SendMessageW(wintypes.HWND(user.GetDlgItem(settings, field)), 0xF5, 0, 0)  # BM_CLICK
        deadline = time.monotonic() + 10
        while shell_state(directory, profile)[2:] != expected:
            if time.monotonic() >= deadline:
                raise RuntimeError(f"Installed Settings did not apply integrations {expected}")
            time.sleep(0.1)
    user.SendMessageW(settings, 0x10, 0, 0)  # WM_CLOSE


def check_post_install_launch(directory, expected):
    # A hosted service session may not expose the desktop user's HWND. Verify
    # the actual launched image by full path and stop only the test instance.
    command = """
        $until = [DateTime]::UtcNow.AddSeconds(8)
        do {
            $app = Get-Process ALTRunNext -ErrorAction SilentlyContinue | Where-Object Path -eq $env:TEST_EXE
            if ($app -or $env:EXPECT_OPEN -eq '0') { break }
            Start-Sleep -Milliseconds 150
        } while ([DateTime]::UtcNow -lt $until)
        if ($app) { $app | Stop-Process -Force; $app | Wait-Process; exit 10 }
        exit 0
    """
    result = subprocess.run(["pwsh", "-NoProfile", "-Command", command], env={
        **os.environ, "TEST_EXE": str(directory / "ALTRunNext.exe"), "EXPECT_OPEN": str(int(expected)),
    })
    require(result.returncode == (10 if expected else 0), f"Post-install launch matched selection ({expected})")


def verify_standard_user(setup):
    command = r"""
        $ErrorActionPreference = 'Stop'
        $id = [Guid]::NewGuid().ToString('N').Substring(0, 12)
        $account = "ALTRun-$id"
        $work = Join-Path $env:PUBLIC "ALTRunNext-$id"
        $null = New-Item -ItemType Directory -Path $work
        $testSetup = Join-Path $work 'TestSetup.exe'
        $testScript = Join-Path $work 'Verify.ps1'
        $output = Join-Path $work 'output.txt'
        $errors = Join-Path $work 'errors.txt'
        $user = $null
        try {
            Copy-Item -LiteralPath $env:TEST_EXE -Destination $testSetup
            Add-Type -Name UserProfile -Namespace SmokeTest -MemberDefinition @'
                [DllImport("userenv.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
                public static extern int CreateProfile(string sid, string user, System.Text.StringBuilder path, uint size);
'@
            @'
$ErrorActionPreference = 'Stop'
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = [Security.Principal.WindowsPrincipal]::new($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { exit 61 }
# Credentialed logon loads the profile without starting Explorer. Initialize
# the known folders that a first desktop logon normally creates.
foreach ($folder in 'LocalApplicationData','Programs','DesktopDirectory','SendTo') {
    $folderPath = [Environment]::GetFolderPath($folder, 'Create')
    if (!$folderPath) { throw "Could not initialize the standard user's $folder folder" }
}
$null = New-Item -ItemType Directory -Force -Path $env:TEMP
$location = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Programs\ALTRunNext'
$key = 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\ALTRunNext_is1'
Write-Output "Standard-user install location: $location"
$setup = Start-Process -FilePath "$PSScriptRoot\TestSetup.exe" -ArgumentList '/S' -WindowStyle Hidden -PassThru -Wait
if ($setup.ExitCode) { throw "Setup exited $($setup.ExitCode)" }
if ((Get-ItemPropertyValue -LiteralPath $key -Name InstallLocation) -ne $location) { exit 62 }
if (!(Test-Path -LiteralPath "$location\ALTRunNext.exe")) { exit 63 }
$uninstall = Start-Process -FilePath "$location\Uninstall.exe" -ArgumentList '/S' -WindowStyle Hidden -PassThru -Wait
if ($uninstall.ExitCode -or (Test-Path -LiteralPath $key) -or (Test-Path -LiteralPath $location)) { exit 64 }
'@ | Set-Content -LiteralPath $testScript -Encoding ascii
            $password = ConvertTo-SecureString ($id + '!Aa9' + [Guid]::NewGuid()) -AsPlainText -Force
            $user = New-LocalUser -Name $account -Password $password
            Add-LocalGroupMember -SID 'S-1-5-32-545' -Member $user
            $profilePath = [Text.StringBuilder]::new(1024)
            $result = [SmokeTest.UserProfile]::CreateProfile($user.SID.Value, $account, $profilePath, $profilePath.Capacity)
            if ($result -ne 0) { throw "Could not create the synthetic Windows profile: $result" }
            # Start-Process with alternate credentials still inherits the caller's environment.
            $local = Join-Path $profilePath.ToString() 'AppData\Local'
            $temporary = Join-Path $local 'Temp'
            $environment = @{
                USERPROFILE=$profilePath.ToString()
                LOCALAPPDATA=$local
                APPDATA=(Join-Path $profilePath.ToString() 'AppData\Roaming')
                TEMP=$temporary
                TMP=$temporary
            }
            $credential = [PSCredential]::new(".\$account", $password)
            $arguments = '-NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -WindowStyle Hidden -File "' + $testScript + '"'
            $test = Start-Process -FilePath "$env:WINDIR\System32\WindowsPowerShell\v1.0\powershell.exe" -ArgumentList $arguments -Credential $credential -LoadUserProfile -Environment $environment -WorkingDirectory $work -RedirectStandardOutput $output -RedirectStandardError $errors -PassThru -Wait
            Get-Content -LiteralPath $output,$errors
            exit $test.ExitCode
        } finally {
            if ($user) { Remove-LocalUser -SID $user.SID }
            Remove-Item -LiteralPath $testSetup,$testScript,$output,$errors -ErrorAction SilentlyContinue
            [IO.Directory]::Delete($work)
        }
    """
    result = subprocess.run(["pwsh", "-NoProfile", "-Command", command],
                            env={**os.environ, "TEST_EXE": str(setup)})
    require(result.returncode == 0, f"Standard user installed and uninstalled without elevation (exit {result.returncode})")


def verify_current_user_scope(setup, profile, payload):
    directory = Path(os.environ["LOCALAPPDATA"]) / "Programs" / "ALTRunNext"
    exercise_wizard(setup, current_user=True, choices=(True, True, True, True, False))
    entry = registration(current_user=True)
    require(entry and Path(entry["InstallLocation"]) == directory and not registration(),
            "The default wizard installed in LocalAppData with only an HKCU registration")
    require(shell_state(directory, profile, current_user=True) == (True,) * 4
            and shell_state(directory, profile)[:2] == (False, False),
            "Current-user installation only created personal shortcuts and integrations")
    actual = hashes(directory)
    require(all(actual.get(name) == digest for name, digest in payload.items()),
            "The current-user installation matches the portable payload")
    uninstall = directory / "Uninstall.exe"
    with running_launcher(directory) as window:
        before = hashes(directory)
        exercise_wizard(uninstall, uninstall=True, busy_uninstall=True)
        # Observe the worker's exit code directly. The NSIS stub detaches it
        # when run via the Windows Installed apps entry.
        install(uninstall, "busy-current-user-uninstall", f"_?={directory}", expected_code=32)
        require(ctypes.windll.user32.IsWindow(window) and hashes(directory) == before
                and registration(current_user=True) == entry,
                "Uninstall occupancy left the app, files and registration intact")
    before_profile = hashes(profile)
    install(setup, "current-user-upgrade")
    require(registration(current_user=True) == entry and hashes(profile) == before_profile,
            "Upgrade reused the current-user scope and preserved its profile")
    install(uninstall, "current-user-keep")
    require(not registration(current_user=True) and not directory.exists()
            and hashes(profile) == before_profile and shell_state(directory, profile, current_user=True) == (False,) * 4,
            "Current-user uninstall removed personal integrations and kept the profile")
    install(setup, "fresh-current-user-silent")
    require(registration(current_user=True) and not registration(),
            "A fresh silent install defaulted to current user")
    install(uninstall, "current-user-purge", "/PURGEUSERDATA")
    require(not registration(current_user=True) and not profile.exists(),
            "Opt-in current-user uninstall removed the synthetic profile")


if __name__ == "__main__":
    require(os.getenv("GITHUB_ACTIONS") == "true" and os.getenv("RUNNER_ENVIRONMENT") == "github-hosted",
            "Running on a disposable hosted runner")
    setup, version = Path(sys.argv[1]).resolve(), sys.argv[2]
    run_key = r"Software\Microsoft\Windows\CurrentVersion\Run"
    work = Path(os.environ["RUNNER_TEMP"]) / "ALTRunNext installation test"
    installed, portable, old = (work / n for n in ("Custom installation", "Portable", "Previous payload"))
    profile = Path(os.environ["LOCALAPPDATA"]) / "ALTRunNext"
    require(not registration() and not profile.exists(), "Clean machine profile")
    work.mkdir()
    with ZipFile("target/ALTRunNext-Win11-x64.zip") as archive:
        archive.extractall(portable)
    payload = hashes(portable)
    shutil.copytree(portable, old)
    # The previous fixture is still a valid PE, with a different hash and changelog.
    with (old / "ALTRunNext.exe").open("ab") as exe:
        exe.write(b"previous fixture")
    (old / "CHANGELOG.md").write_text("Previous test build", encoding="utf-8")
    old_setup = work / "Previous.exe"
    subprocess.run(["pwsh", "-NoProfile", "-File", "scripts/build-installer.ps1",
                    "-Payload", old, "-Version", "0.0.1", "-Output", old_setup], check=True)
    verify_current_user_scope(setup, profile, payload)
    portable_data = portable / "shortcuts.tsv"
    portable_data.write_bytes(b"portable\tPortable test\tnotepad.exe\t0\n")
    portable_settings = portable / "shortcuts.settings.ini"
    portable_settings.write_bytes(b"[Config]\r\nAutoRun=1\r\nAddToSendTo=1\r\n")
    portable_before = hashes(portable)
    portable_run = "ALTRunNext-0000000000000003"
    portable_link = create_shell_entries(portable, portable_data, portable_run)
    old_command, old_link = registered_run(portable_run), portable_link.read_bytes()
    legacy_run = "ALTRunModern-0000000000000004"
    legacy_link = portable_link.with_name(legacy_run + ".lnk")
    legacy_link.write_bytes(old_link)
    unrelated_run = "ALTRunNext-0000000000000005"
    approved_key = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
    disabled = bytes([3]) + bytes(11)
    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, approved_key) as key:
        winreg.SetValueEx(key, portable_run, 0, winreg.REG_BINARY, disabled)
        winreg.SetValueEx(key, unrelated_run, 0, winreg.REG_BINARY, disabled)
    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, run_key) as key:
        winreg.SetValueEx(key, legacy_run, 0, winreg.REG_SZ, old_command)
        winreg.SetValueEx(key, unrelated_run, 0, winreg.REG_SZ, "notepad.exe")
    alternate = portable_link.with_name("ALTRunNext (installed).lnk")
    alternate.write_bytes(old_link)  # Block installed registration after portable cleanup.
    install(setup, "blocked-takeover", "/ALLUSERS", expect_failure=True)
    require(not registration() and registered_run(portable_run) == old_command
            and registered_run(portable_run, approved_key) == disabled
            and registered_run(legacy_run) == old_command and legacy_link.read_bytes() == old_link
            and portable_link.read_bytes() == old_link and alternate.read_bytes() == old_link,
            "Failed registration restored portable Run values and exact shortcut files")
    alternate.unlink()
    install(setup, "fresh-silent", "/ALLUSERS")
    default_dir = Path(registration()["InstallLocation"])
    require(default_dir == Path(os.environ["ProgramFiles"]) / "ALTRunNext", "First install uses Program Files")
    require(shell_state(default_dir, profile) == (False, False, True, True), "Fresh install enabled sign-in and Send to without creating shortcuts")
    require(not registered_run(portable_run) and not registered_run(legacy_run)
            and registered_run(portable_run, approved_key) is None and registered_run(unrelated_run, approved_key) == disabled
            and not legacy_link.exists() and not alternate.exists() and registered_run(unrelated_run) == "notepad.exe"
            and hashes(portable) == portable_before, "First install took over portable integrations and kept portable data")
    check_post_install_launch(default_dir, False)
    launch(default_dir, arguments=("--enable-launch", "--data", str(profile / "shortcuts.tsv")))
    require((profile / "shortcuts.tsv").stat().st_size > 0, "First sign-in launch initialized the installed profile")
    install(default_dir / "Uninstall.exe", "default-uninstall")
    require(not registration(), "Default installation unregistered")
    require(shell_state(default_dir, profile) == (False,) * 4, "Uninstall removed all selected integrations")
    exercise_wizard(setup)
    check_post_install_launch(default_dir, True)
    install(default_dir / "Uninstall.exe", "default-wizard-uninstall")
    create_shell_entries(portable, portable_data, portable_run)
    choices = (True, True, False, False, False)
    # Explicit --data paths must already exist. Give the simultaneous copies distinct hotkeys.
    for fixture, hotkey in [("first-test", "F9"), ("second-test", "F10"), ("upgrade-test", "F11")]:
        shutil.copyfile(portable_data, work / f"{fixture}.tsv")
        (work / f"{fixture}.settings.ini").write_text(
            f"[Config]\nHotKey1=Ctrl+Alt+Shift+{hotkey}\nLastItemHotKey=\n", encoding="utf-8")
    with running_launcher(portable, ("--data", str(work / "first-test.tsv"))) as first:
        install(setup, "busy-portable-silent", expected_code=32)
        portable_exe = str(portable / "ALTRunNext.exe")
        def check_cancel(paths):
            require(paths == [portable_exe] and not registration() and registered_run(portable_run) == old_command,
                    "Waiting for portable leaves installation and integration untouched")
        exercise_wizard(setup, choices=choices, on_wait=check_cancel, cancel_wait=True)
        require(ctypes.windll.user32.IsWindow(first) and not registration(), "Cancel kept the portable process running")
        with running_launcher(old, ("--data", str(work / "second-test.tsv"))) as second:
            remaining = {portable_exe, str(old / "ALTRunNext.exe")}
            def exit_in_order(paths):
                if set(paths) == remaining and len(remaining) == 2:
                    ctypes.windll.user32.PostMessageW(first, 0x111, 18002, 0)
                    remaining.remove(portable_exe)
                elif set(paths) == remaining and len(remaining) == 1:
                    require(not registration() and registered_run(portable_run) == old_command,
                            "Setup continued waiting for the remaining copy")
                    ctypes.windll.user32.PostMessageW(second, 0x111, 18002, 0)
                    remaining.clear()
            exercise_wizard(setup, choices=choices, on_wait=exit_in_order)
            require(not remaining, "First install resumed automatically after both copies exited")
    check_post_install_launch(default_dir, False)
    require(shell_state(default_dir, profile) == (True, True, False, False), "Custom first-install choices took effect")
    require(not portable_link.exists() and not registered_run(portable_run),
            "Deselected integrations removed the portable registrations without replacements")
    launch(default_dir, lambda launcher: check_settings_after_takeover(launcher, default_dir, profile))
    require(not registered_run(portable_run) and not alternate.exists() and hashes(portable) == portable_before,
            "Both switches can be enabled and disabled independently in installed Settings after opting out")
    create_shell_entries(portable, portable_data, portable_run)
    before_upgrade_link = portable_link.read_bytes()
    custom_profile = hashes(profile)
    with running_launcher(default_dir, ("--data", str(work / "upgrade-test.tsv"))) as active:
        def exit_installed(paths):
            require(str(default_dir / "ALTRunNext.exe") in paths, "Upgrade listed the running installed executable")
            ctypes.windll.user32.PostMessageW(active, 0x111, 18002, 0)
        exercise_wizard(setup, upgrade=True, on_wait=exit_installed)
    check_post_install_launch(default_dir, True)
    require(hashes(profile) == custom_profile, "Interactive upgrade preserved every existing profile file")
    require(shell_state(default_dir, profile) == (True, True, False, False), "Interactive upgrade preserved custom integrations")
    require(registered_run(portable_run) == old_command and portable_link.read_bytes() == before_upgrade_link,
            "Upgrade skipped takeover of independently re-enabled portable integrations")
    install(default_dir / "Uninstall.exe", "custom-uninstall")
    install(old_setup, "protect-portable", "/ALLUSERS", f"/D={portable}", expect_failure=True)
    # Build the legacy trial from its immutable source so migration remains
    # reproducible after its short-lived CI artifact expires.
    legacy_commit = "5cc43c4a83ed2923330a657a86ff773359390065"
    subprocess.run(["git", "fetch", "--depth=1", "origin", legacy_commit], check=True)
    legacy_root = work / "Legacy installer sources"
    archive = subprocess.check_output(["git", "archive", "--format=zip", legacy_commit,
                                      "installer", "scripts/build-installer.ps1", "assets/app.ico"])
    with ZipFile(io.BytesIO(archive)) as sources:
        sources.extractall(legacy_root)
    legacy_setup = work / "Legacy.exe"
    subprocess.run(["pwsh", "-NoProfile", "-File", legacy_root / "scripts/build-installer.ps1",
                    "-Payload", old, "-Version", "0.0.1", "-Output", legacy_setup], check=True)
    legacy = start_installer(legacy_setup, ["/VERYSILENT", "/SUPPRESSMSGBOXES", f"/DIR={installed}"])
    require(legacy.wait(120) == 0 and (installed / "unins000.exe").exists(), "Installed the actual legacy Inno package")

    launch(installed, lambda _: install(setup, "busy-upgrade", expected_code=32))
    items = profile / "shortcuts.tsv"
    require(items.is_file() and not (installed / items.name).exists(), "First run seeded the installed profile")
    items.write_text("trial\tTrial item\tnotepad.exe\t0\tnone\n", encoding="utf-8")
    (profile / "shortcuts.settings.ini").write_text("Lang=en\n", encoding="utf-8")
    (profile / "shortcuts.state.tsv").write_bytes(b"R\ttrial\nF\ttrial\t7\nH\ttrial\ttest argument\n")
    for file in (items, profile / "shortcuts.settings.ini", profile / "shortcuts.state.tsv"):
        shutil.copyfile(file, file.with_suffix(file.suffix + ".bak"))
    media = profile / "altrun-media-item-1-2-3"
    media.mkdir()
    (media / "notify.wav").write_bytes(b"fixture")
    (media / "background.bin").write_bytes(b"synthetic background")
    notes = profile / "my-notes.txt"
    notes.write_bytes(b"unrelated file")
    before = hashes(profile)
    install(old_setup, "upgrade-from-inno")
    require(hashes(profile) == before, "Inno migration preserved every profile file byte for byte")
    require(not list(installed.glob("unins000.*")), "Migration retired the Inno uninstaller")
    require(Path(registration()["UninstallString"].strip('"')).name == "Uninstall.exe", "NSIS owns the existing registration")
    verify_upgrade_rollback(setup, installed)
    require(hashes(profile) == before, "Failed upgrade preserved every profile file byte for byte")
    install(setup, "native-upgrade")
    entry = registration()
    require(Path(entry["InstallLocation"]) == installed and entry["DisplayVersion"] == version
            and entry["DisplayName"].startswith("ALTRunNext") and Path(entry["UninstallString"].strip('"')).is_file(),
            "Upgrade reused the previous directory and updated the Installed apps entry")
    require(hashes(profile) == before, "All profile files match byte for byte after upgrading")
    actual = hashes(installed)
    require(all(actual.get(name) == digest for name, digest in payload.items()), "All installed payload hashes match ZIP")
    uninstall = Path(entry["UninstallString"].strip('"'))
    with running_launcher(installed) as window:
        exercise_wizard(uninstall, uninstall=True, busy_uninstall=True)
        require(ctypes.windll.user32.IsWindow(window) and registration() == entry,
                "Machine-wide uninstall reported occupancy before changing the installation")
    own_run = "ALTRunNext-0000000000000001"
    link = create_shell_entries(installed, items, own_run)
    install(uninstall, "keep")
    require(not registered_run(own_run) and not link.exists(), "Installed startup and Send to entries were removed")
    require(not registration() and not installed.exists() and hashes(profile) == before,
            "Default uninstall removed program and kept all user data")
    items.write_bytes(b"")
    install(setup, "reinstall", "/ALLUSERS", f"/D={installed}")
    launch(installed)
    require(items.read_bytes() == b"", "Reinstall respected an intentionally empty list")
    launch(portable)
    require((portable / "shortcuts.tsv").stat().st_size > 0, "Portable launcher seeded its independent list")
    portable_before = hashes(portable)
    other_run = "ALTRunNext-0000000000000002"
    create_shell_entries(portable, portable / "shortcuts.tsv", other_run)
    original_link = link.read_bytes()
    original_run = registered_run(other_run)
    exercise_wizard(uninstall, uninstall=True)
    require(not registration() and not installed.exists(), "Opt-in uninstall removed program and registration")
    require(list(profile.iterdir()) == [notes] and notes.read_bytes() == b"unrelated file", "Only owned user files were cleared")
    require(hashes(portable) == portable_before, "Portable data survived uninstall")
    require(registered_run(other_run) == original_run and link.read_bytes() == original_link,
            "The portable copy retained its own startup and Send to entries")
    launch(portable)
    verify_standard_user(setup)
    # Hand a clean Send to menu and sign-in list to the next desktop test.
    link.unlink(missing_ok=True)
    for key, names in ((run_key, (other_run, portable_run, unrelated_run)), (approved_key, (unrelated_run,))):
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key, 0, winreg.KEY_SET_VALUE) as handle:
            for name in names:
                if registered_run(name, key) is not None:
                    winreg.DeleteValue(handle, name)
