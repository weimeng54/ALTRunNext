# Copyright (c) 2026 GPT-6
# Licensed under the MIT License. See LICENSE file in the project root for full license information.

"""Exercise the visible install and uninstall choices on the hosted test desktop."""
import ctypes
from ctypes import wintypes
import os
from pathlib import Path
import subprocess
import time


def start_installer(executable, arguments):
    # The uninstaller leaves its original executable before the temporary
    # worker deletes it. Start-Process -Wait monitors the whole process tree.
    return subprocess.Popen(
        ["pwsh", "-NoProfile", "-Command",
         "$ErrorActionPreference='Stop'; $options=@{}; if ($env:TEST_INSTALLER_ARGS) {"
         "$options.ArgumentList=$env:TEST_INSTALLER_ARGS }; $p=Start-Process -FilePath $env:TEST_INSTALLER "
         "@options -PassThru -Wait; exit $p.ExitCode"],
        env={**os.environ, "TEST_INSTALLER": str(executable), "TEST_INSTALLER_ARGS": arguments if isinstance(arguments, str) else subprocess.list2cmdline(arguments)},
    )


def capture_wizard(dialog, filename):
    bounds = wintypes.RECT()
    if not ctypes.windll.user32.GetWindowRect(dialog, ctypes.byref(bounds)):
        raise RuntimeError("Could not measure the installer window")
    output = Path("target/ui") / filename
    output.parent.mkdir(parents=True, exist_ok=True)
    command = """
        $ErrorActionPreference='Stop'
        Add-Type -AssemblyName System.Drawing
        Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr w, IntPtr dc, uint flags);' -Name Capture -Namespace Native
        $image=[Drawing.Bitmap]::new([int]$env:SHOT_WIDTH,[int]$env:SHOT_HEIGHT)
        $g=[Drawing.Graphics]::FromImage($image)
        $dc=$g.GetHdc()
        try {
            if (![Native.Capture]::PrintWindow([IntPtr]::new([long]$env:SHOT_HWND),$dc,2)) { throw 'PrintWindow failed' }
        } finally { $g.ReleaseHdc($dc); $g.Dispose() }
        try { $image.Save($env:SHOT_PATH,[Drawing.Imaging.ImageFormat]::Png) } finally { $image.Dispose() }
    """
    subprocess.run(["pwsh", "-NoProfile", "-Command", command], check=True, env={
        **os.environ, "SHOT_WIDTH": str(bounds.right - bounds.left), "SHOT_HEIGHT": str(bounds.bottom - bounds.top),
        "SHOT_HWND": str(dialog.value), "SHOT_PATH": str(output.resolve()),
    })


OPTION_LABELS = (
    "Create a Start menu shortcut", "Create a desktop shortcut",
    "Start ALTRunNext when I sign in to Windows", "Add ALTRunNext to the Send to menu",
    "Open ALTRunNext after installation",
)


def exercise_wizard(executable, *, uninstall=False, upgrade=False, current_user=False,
                    choices=None, on_wait=None, cancel_wait=False, busy_uninstall=False):
    user = ctypes.windll.user32
    user.GetDlgItem.restype = wintypes.HWND
    enumerate_proc = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

    def windows(parent=None):
        found = []

        @enumerate_proc
        def collect(handle, _):
            found.append(wintypes.HWND(handle))
            return True

        if parent:
            user.EnumChildWindows(parent, collect, 0)
        else:
            user.EnumWindows(collect, 0)
        return found

    def caption(handle):
        buffer = ctypes.create_unicode_buffer(512)
        result = ctypes.c_size_t()
        user.SendMessageTimeoutW(handle, 0x000D, len(buffer), ctypes.byref(buffer), 2, 250, ctypes.byref(result))
        return buffer.value

    process = start_installer(executable, [])
    deadline = time.monotonic() + 65
    clicked = set()
    verified = False
    options_seen = False
    waited = False
    scope_seen = False
    last_screen = None
    expected_dir = (Path(os.environ["LOCALAPPDATA"]) / "Programs" if current_user
                    else Path(os.environ["ProgramFiles"])) / "ALTRunNext"
    while process.poll() is None:
        if time.monotonic() > deadline:
            raise RuntimeError(f"Wizard timed out after clicking {clicked}; last visible controls: {last_screen}")
        for dialog in windows():
            window_class = ctypes.create_unicode_buffer(64)
            user.GetClassNameW(dialog, window_class, len(window_class))
            if window_class.value != "#32770":
                continue
            title = caption(dialog)
            if "altrunnext" not in title.lower():
                continue
            if not user.IsWindowVisible(dialog):
                continue
            controls = {caption(child).replace("&", ""): child for child in windows(dialog) if user.IsWindowVisible(child)}
            visible = tuple(sorted(text for text in controls if text))
            if visible != last_screen:
                print(f"Wizard: {visible}", flush=True)
                last_screen = visible
            if busy_uninstall:
                if "Uninstalling" in controls:
                    raise RuntimeError("Uninstaller started progress for an occupied installation")
                if "Exit ALTRunNext and try again." in controls and "OK" in controls:
                    if not user.PostMessageW(dialog, 0x10, 0, 0):  # WM_CLOSE on the single-button message box
                        raise ctypes.WinError()
                    verified = True
                continue
            if "Install for me only" in controls:
                if upgrade or uninstall:
                    raise RuntimeError("Installation scope is already recorded and should be reused")
                if not scope_seen:
                    selected = controls["Install for me only"]
                    if user.SendMessageW(selected, 0xF0, 0, 0) != 1:
                        raise RuntimeError("Setup did not default to the current user")
                    capture_wizard(dialog, "nsis-scope.png")
                    if not current_user:
                        selected = controls["Install for all users (requires administrator permission)"]
                        user.SendMessageW(selected, 0xF5, 0, 0)
                        if user.SendMessageW(selected, 0xF0, 0, 0) != 1:
                            raise RuntimeError("Could not select all users")
                    next_button = controls["Next >"]
                    user.PostMessageW(dialog, 0x111, user.GetDlgCtrlID(next_button), next_button)
                    scope_seen = True
                continue
            if "ALTRunNext is running" in controls:
                if not on_wait:
                    raise RuntimeError(f"Unexpected running instance: {visible}")
                paths = next((value.splitlines() for value in visible if ".exe" in value.lower()), [])
                if not paths:
                    continue
                waited = True
                on_wait(paths)
                if cancel_wait:
                    user.PostMessageW(dialog, 0x111, 2, controls["Cancel"])
                continue
            if "OK" in controls and "Cancel" not in controls and len(visible) <= 4:
                raise RuntimeError(f"Installer reported: {visible}")
            if not uninstall and not verified and (upgrade or str(expected_dir) in controls):
                if upgrade and "Next >" not in controls:
                    continue
                capture_wizard(dialog, "nsis-install.png")
                verified = True
            if OPTION_LABELS[-1] in controls and not options_seen:
                labels = OPTION_LABELS[-1:] if upgrade else OPTION_LABELS
                if upgrade and any(name in controls for name in OPTION_LABELS[:-1]):
                    raise RuntimeError("Upgrade offered to overwrite existing integration preferences")
                defaults = (True,) if upgrade else (False, False, True, True, True)
                for name, default, desired in zip(labels, defaults, choices or defaults, strict=True):
                    box = controls[name]
                    if user.SendMessageW(box, 0xF0, 0, 0) != default:
                        raise RuntimeError(f"Incorrect initial checkbox state: {name}")
                    if desired != default:
                        user.SendMessageW(box, 0xF5, 0, 0)
                    if user.SendMessageW(box, 0xF0, 0, 0) != desired:
                        raise RuntimeError(f"Could not set checkbox: {name}")
                if choices is None:
                    capture_wizard(dialog, "nsis-upgrade.png" if upgrade else "nsis-options.png")
                options_seen = True
            check = controls.get("Also delete this user's installed launch items, settings and history")
            if check and not verified:
                if user.SendMessageW(check, 0xF0, 0, 0) != 0:  # BM_GETCHECK
                    raise RuntimeError("Purge checkbox was selected by default")
                capture_wizard(dialog, "nsis-uninstall.png")
                user.SendMessageW(check, 0xF5, 0, 0)  # BM_CLICK
                if user.SendMessageW(check, 0xF0, 0, 0) != 1:
                    raise RuntimeError("Could not select purge checkbox")
                verified = True
            for label in ("Install", "Uninstall", "Next >", "Close", "OK"):
                button = controls.get(label)
                page = "options" if OPTION_LABELS[-1] in controls else "wizard"
                click = (dialog.value, page, label)
                if button and user.IsWindowEnabled(button) and click not in clicked:
                    if not verified:
                        continue
                    clicked.add(click)
                    # CI has no foreground desktop. Deliver the same BN_CLICKED
                    # notification the native button sends to its parent.
                    if not user.PostMessageW(dialog, 0x111, user.GetDlgCtrlID(button), button):
                        raise ctypes.WinError()
                    break
        time.sleep(0.12)
    if busy_uninstall:
        if process.returncode != 32 or not verified:
            raise RuntimeError(f"Uninstall did not report occupancy before progress (exit {process.returncode})")
        return
    if not uninstall and not upgrade and not scope_seen:
        raise RuntimeError("Fresh interactive setup did not offer installation scope")
    if bool(process.returncode) != cancel_wait or not verified or (not uninstall and not options_seen) or bool(on_wait) != waited:
        raise RuntimeError(f"Interactive wizard failed (exit {process.returncode}, selection verified {verified})")
