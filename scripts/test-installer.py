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


def registration():
    key = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\ALTRunNext_is1"
    try:
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, key, 0, winreg.KEY_READ | winreg.KEY_WOW64_64KEY) as handle:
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


def startup_name(data):
    value = 0
    for byte in str(data).lower().encode("utf-8"):
        value = (value * 131 + byte) & ((1 << 64) - 1)
    return f"ALTRunNext-{value:016x}"


def check_profile_permissions(directory):
    # Run under a limited token even when the runner's Python is elevated.
    command = r"""
        $ErrorActionPreference = 'Stop'
        . ./installer/user-session.ps1
        exit (Invoke-DesktopUser {
            $ErrorActionPreference = 'Stop'
            $root = (Get-ItemPropertyValue -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\ALTRunNext_is1' -Name InstallLocation)
            $app = Join-Path $root 'ALTRunNext.exe'
            try {
                $file = [IO.File]::OpenWrite($app)
                $file.Dispose()
                exit 5
            } catch [UnauthorizedAccessException] {}
            try {
                $file = [IO.File]::OpenWrite((Join-Path $root 'permissions-test.tmp'))
                $file.Dispose()
                exit 6
            } catch [UnauthorizedAccessException] {}
            $process = Start-Process -FilePath $app -ArgumentList '--safe-mode' -WindowStyle Hidden -PassThru
            try {
                $file = Join-Path $root 'shortcuts.tsv'
                for ($i = 0; $i -lt 80 -and !(Get-Item $file -ErrorAction SilentlyContinue).Length; $i++) {
                    if ($process.HasExited) { exit 7 }
                    Start-Sleep -Milliseconds 100
                }
                if (!(Get-Item $file -ErrorAction SilentlyContinue).Length) { exit 8 }
                foreach ($name in 'shortcuts.tsv','shortcuts.settings.ini','shortcuts.state.tsv') {
                    $opened = [IO.File]::OpenWrite((Join-Path $root $name))
                    $opened.Dispose()
                }
            } finally {
                if (!$process.HasExited) { $process.Kill(); $process.WaitForExit() }
            }
        } 0)
    """
    result = subprocess.run(["pwsh", "-NoProfile", "-Command", command], timeout=60)
    require(result.returncode == 0 and not (directory / "data").exists(),
            "A standard token can write the flat shared profile while the program directory remains protected")


def profile_hashes(directory):
    files = hashes(directory)
    return {name: digest for name, digest in files.items()
            if name.name in ("shortcuts.tsv", "shortcuts.settings.ini", "shortcuts.state.tsv")
            or name.parts[0] == ".altrun-storage" and name.name != "profile.lock"}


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


def shell_state(directory, profile):
    command = """
        $shell = New-Object -ComObject WScript.Shell
        $result = @{}
        foreach ($folder in 'CommonPrograms','CommonDesktopDirectory','SendTo') {
            $path = Join-Path ([Environment]::GetFolderPath($folder)) 'ALTRunNext.lnk'
            $result[$folder] = if (Test-Path -LiteralPath $path) {
                $link = $shell.CreateShortcut($path)
                @($link.TargetPath, $link.Arguments, $link.WorkingDirectory)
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
    start, desktop, send = (state[key] or [] for key in ("CommonPrograms", "CommonDesktopDirectory", "SendTo"))
    return (start[:2] == [exe, "--show"], desktop[:2] == [exe, "--show"], run_value in runs,
            send[:2] == [exe, run_value.split('" ', 1)[1] + " --add"] and bool(send[2]) and Path(send[2]).is_dir())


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
        $ErrorActionPreference = 'Stop'
        $until = [DateTime]::UtcNow.AddSeconds(8)
        do {
            $app = Get-Process ALTRunNext -ErrorAction SilentlyContinue | Where-Object Path -eq $env:TEST_EXE
            if ($app -or $env:EXPECT_OPEN -eq '0') { break }
            Start-Sleep -Milliseconds 150
        } while ([DateTime]::UtcNow -lt $until)
        if ($app) {
            try {
                Add-Type -Name ProcessToken -Namespace InstallerTest -MemberDefinition @'
                [DllImport("advapi32.dll", SetLastError = true)]
                public static extern bool OpenProcessToken(IntPtr process, uint access, out IntPtr token);
                [DllImport("advapi32.dll", SetLastError = true)]
                public static extern bool GetTokenInformation(IntPtr token, int info, out uint value, uint length, out uint size);
                [DllImport("kernel32.dll")]
                public static extern bool CloseHandle(IntPtr handle);
'@
                $token = [IntPtr]::Zero
                if (![InstallerTest.ProcessToken]::OpenProcessToken($app.Handle, 8, [ref]$token)) { exit 11 }
                try {
                    [uint32]$elevated = 0
                    [uint32]$size = 0
                    if (![InstallerTest.ProcessToken]::GetTokenInformation($token, 20, [ref]$elevated, 4, [ref]$size)) { exit 11 }
                } finally { [void][InstallerTest.ProcessToken]::CloseHandle($token) }
            } finally { $app | Stop-Process -Force; $app | Wait-Process }
            # Task Scheduler can ignore Limited for built-in Administrator or
            # when UAC is off. Compare with the existing user-session launcher.
            . ./installer/user-session.ps1
            $baseline = Invoke-DesktopUser {
                $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
                $principal = [Security.Principal.WindowsPrincipal]::new($identity)
                exit [int]$principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
            } 0
            Write-Output "Post-install launch token: $elevated; existing user-session token: $baseline"
            if ($elevated -ne $baseline) { exit 12 }
            if (Get-ScheduledTask -TaskName 'ALTRunNext-Open-*' -ErrorAction SilentlyContinue) { exit 13 }
            exit 10
        }
        exit 0
    """
    # Match the installer host. Its user-session helper launches powershell.exe
    # from $PSHOME in the scheduled task.
    result = subprocess.run(["powershell.exe", "-NoProfile", "-Command", command], env={
        **os.environ, "TEST_EXE": str(directory / "ALTRunNext.exe"), "EXPECT_OPEN": str(int(expected)),
    })
    require(result.returncode == (10 if expected else 0),
            f"Post-install launch matched selection ({expected}) and desktop-user privileges (exit {result.returncode})")


if __name__ == "__main__":
    require(os.getenv("GITHUB_ACTIONS") == "true" and os.getenv("RUNNER_ENVIRONMENT") == "github-hosted",
            "Running on a disposable hosted runner")
    setup, version = Path(sys.argv[1]).resolve(), sys.argv[2]
    run_key = r"Software\Microsoft\Windows\CurrentVersion\Run"
    work = Path(os.environ["RUNNER_TEMP"]) / "ALTRunNext installation test"
    installed, portable, old = (work / n for n in ("Custom installation", "Portable", "Previous payload"))
    legacy_profile = Path(os.environ["LOCALAPPDATA"]) / "ALTRunNext"
    profile = installed
    require(not registration() and not legacy_profile.exists(), "Clean machine profile")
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
    install(setup, "blocked-takeover", expect_failure=True)
    require(not registration() and registered_run(portable_run) == old_command
            and registered_run(portable_run, approved_key) == disabled
            and registered_run(legacy_run) == old_command and legacy_link.read_bytes() == old_link
            and portable_link.read_bytes() == old_link and alternate.read_bytes() == old_link,
            "Failed registration restored portable Run values and exact shortcut files")
    alternate.unlink()
    install(setup, "fresh-silent")
    default_dir = Path(registration()["InstallLocation"])
    default_profile = default_dir
    require(default_dir == Path(os.environ["ProgramFiles"]) / "ALTRunNext", "First install uses Program Files")
    require(shell_state(default_dir, default_profile) == (False, False, True, True), "Fresh install enabled sign-in and Send to without creating shortcuts")
    check_profile_permissions(default_dir)
    require(not registered_run(portable_run) and not registered_run(legacy_run)
            and registered_run(portable_run, approved_key) is None and registered_run(unrelated_run, approved_key) == disabled
            and not legacy_link.exists() and not alternate.exists() and registered_run(unrelated_run) == "notepad.exe"
            and hashes(portable) == portable_before, "First install took over portable integrations and kept portable data")
    check_post_install_launch(default_dir, False)
    launch(default_dir, arguments=("--enable-launch", "--data", str(default_profile / "shortcuts.tsv")))
    require((default_profile / "shortcuts.tsv").stat().st_size > 0 and not legacy_profile.exists(),
            "First sign-in launch initialized the installation directory profile")
    install(default_dir / "Uninstall.exe", "default-uninstall")
    require(not registration(), "Default installation unregistered")
    require(shell_state(default_dir, default_profile) == (False,) * 4, "Uninstall removed all selected integrations")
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
    require(shell_state(default_dir, default_profile) == (True, True, False, False), "Custom first-install choices took effect")
    require(not portable_link.exists() and not registered_run(portable_run),
            "Deselected integrations removed the portable registrations without replacements")
    launch(default_dir, lambda launcher: check_settings_after_takeover(launcher, default_dir, default_profile))
    require(not registered_run(portable_run) and not alternate.exists() and hashes(portable) == portable_before,
            "Both switches can be enabled and disabled independently in installed Settings after opting out")
    create_shell_entries(portable, portable_data, portable_run)
    before_upgrade_link = portable_link.read_bytes()
    custom_profile = profile_hashes(default_profile)
    with running_launcher(default_dir, ("--data", str(work / "upgrade-test.tsv"))) as active:
        def exit_installed(paths):
            require(str(default_dir / "ALTRunNext.exe") in paths, "Upgrade listed the running installed executable")
            ctypes.windll.user32.PostMessageW(active, 0x111, 18002, 0)
        exercise_wizard(setup, upgrade=True, on_wait=exit_installed)
    check_post_install_launch(default_dir, True)
    require(profile_hashes(default_profile) == custom_profile, "Interactive upgrade preserved every existing profile file")
    require(shell_state(default_dir, default_profile) == (True, True, False, False), "Interactive upgrade preserved custom integrations")
    require(registered_run(portable_run) == old_command and portable_link.read_bytes() == before_upgrade_link,
            "Upgrade skipped takeover of independently re-enabled portable integrations")
    install(default_dir / "Uninstall.exe", "custom-uninstall")
    install(old_setup, "protect-portable", f"/D={portable}", expect_failure=True)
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

    launch(installed, lambda _: install(setup, "busy-upgrade", expected_code=32),
           arguments=("--data", str(work / "upgrade-test.tsv")))
    legacy_profile.mkdir()
    legacy_items = legacy_profile / "shortcuts.tsv"
    legacy_items.write_text("trial\tTrial item\tnotepad.exe\t0\tnone\n", encoding="utf-8")
    (legacy_profile / "shortcuts.settings.ini").write_text("Lang=en\n", encoding="utf-8")
    (legacy_profile / "shortcuts.state.tsv").write_bytes(b"R\ttrial\nF\ttrial\t7\nH\ttrial\ttest argument\n")
    for file in (legacy_items, legacy_profile / "shortcuts.settings.ini", legacy_profile / "shortcuts.state.tsv"):
        shutil.copyfile(file, file.with_suffix(file.suffix + ".bak"))
    media = legacy_profile / "altrun-media-item-1-2-3"
    media.mkdir()
    (media / "notify.wav").write_bytes(b"fixture")
    (media / "background.bin").write_bytes(b"synthetic background")
    notes = legacy_profile / "my-notes.txt"
    notes.write_bytes(b"unrelated file")
    legacy_before = hashes(legacy_profile)
    legacy_name = startup_name(legacy_items)
    legacy_send_to = create_shell_entries(installed, legacy_items, legacy_name)
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, approved_key, 0, winreg.KEY_SET_VALUE) as key:
        winreg.SetValueEx(key, legacy_name, 0, winreg.REG_BINARY, disabled)
    install(old_setup, "upgrade-from-inno")
    launch(installed, arguments=("--enable-launch", "--data", str(legacy_items)))
    before = profile_hashes(profile)
    require(all(before.get(name) == legacy_before[name]
                for name in map(Path, ("shortcuts.tsv", "shortcuts.settings.ini", "shortcuts.state.tsv")))
            and all(before.get(Path(".altrun-storage") / name) == digest
                    for name, digest in legacy_before.items() if name.parts[0].startswith("altrun-media-"))
            and hashes(legacy_profile) == legacy_before,
            "A legacy sign-in command migrates all three files beside the executable without altering the source")
    require(registered_run(legacy_name, approved_key) == disabled and legacy_send_to.exists(),
            "Migration preserved the user's disabled Startup Apps state and Send to registration")
    items = profile / "shortcuts.tsv"
    require(not list(installed.glob("unins000.*")), "Migration retired the Inno uninstaller")
    require(Path(registration()["UninstallString"].strip('"')).name == "Uninstall.exe", "NSIS owns the existing registration")
    verify_upgrade_rollback(setup, installed)
    require(profile_hashes(profile) == before, "Failed upgrade preserved every profile file byte for byte")
    install(setup, "native-upgrade")
    entry = registration()
    require(Path(entry["InstallLocation"]) == installed and entry["DisplayVersion"] == version
            and entry["DisplayName"].startswith("ALTRunNext") and Path(entry["UninstallString"].strip('"')).is_file(),
            "Upgrade reused the previous directory and updated the Installed apps entry")
    require(profile_hashes(profile) == before, "All profile files match byte for byte after upgrading")
    actual = hashes(installed)
    require(all(actual.get(name) == digest for name, digest in payload.items()), "All installed payload hashes match ZIP")
    uninstall = Path(entry["UninstallString"].strip('"'))
    with running_launcher(installed) as window:
        exercise_wizard(uninstall, uninstall=True, busy_uninstall=True)
        # Check the worker's result directly since the NSIS stub detaches it.
        install(uninstall, "busy-uninstall", f"_?={installed}", expected_code=32)
        require(ctypes.windll.user32.IsWindow(window) and registration() == entry and hashes(installed) == actual,
                "Uninstall reported occupancy before changing the running app, files or registration")
    own_run = "ALTRunNext-0000000000000001"
    link = create_shell_entries(installed, items, own_run)
    install(uninstall, "keep")
    require(not registered_run(own_run) and not link.exists(), "Installed startup and Send to entries were removed")
    require(not registration() and not (installed / "ALTRunNext.exe").exists() and profile_hashes(profile) == before,
            "Default uninstall removed program and kept all user data")
    require(not registered_run(legacy_name), "Uninstall also removed the legacy installed Run value")
    items.write_bytes(b"")
    install(setup, "reinstall", f"/D={installed}")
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
    require(list(legacy_profile.iterdir()) == [notes] and notes.read_bytes() == b"unrelated file",
            "Only owned user files were cleared, including migrated legacy copies")
    require(hashes(portable) == portable_before, "Portable data survived uninstall")
    require(registered_run(other_run) == original_run and link.read_bytes() == original_link,
            "The portable copy retained its own startup and Send to entries")
    launch(portable)
    # Hand a clean Send to menu and sign-in list to the next desktop test.
    link.unlink(missing_ok=True)
    for key, names in ((run_key, (other_run, portable_run, unrelated_run)), (approved_key, (unrelated_run,))):
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key, 0, winreg.KEY_SET_VALUE) as handle:
            for name in names:
                if registered_run(name, key) is not None:
                    winreg.DeleteValue(handle, name)
