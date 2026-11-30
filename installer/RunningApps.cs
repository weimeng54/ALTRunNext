// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Security.Principal;
using System.Text;
using Microsoft.Win32.SafeHandles;

// Read-only probe. The NSIS page and the final installation transaction use the same exit codes.
internal static class RunningApps {
    private const int Busy = 32;
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string className, string title);
    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr window, out int pid);
    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern SafeProcessHandle OpenProcess(int access, bool inherit, int pid);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool QueryFullProcessImageName(SafeProcessHandle process, int flags, StringBuilder path, ref int size);
    [DllImport("advapi32.dll", SetLastError = true)]
    private static extern bool OpenProcessToken(SafeProcessHandle process, int access, out SafeAccessTokenHandle token);
    [DllImport("wtsapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool WTSQuerySessionInformation(IntPtr server, int session, int field, out IntPtr text, out int bytes);
    [DllImport("wtsapi32.dll")]
    private static extern void WTSFreeMemory(IntPtr text);

    private static string SessionField(int session, int field) {
        IntPtr text;
        int size;
        if (!WTSQuerySessionInformation(IntPtr.Zero, session, field, out text, out size))
            throw new Win32Exception();
        try { return Marshal.PtrToStringUni(text); }
        finally { WTSFreeMemory(text); }
    }

    private static SecurityIdentifier DesktopUser(int session) {
        if (session == 0) {
            using (var self = WindowsIdentity.GetCurrent()) return self.User;
        }
        var account = new NTAccount(SessionField(session, 7), SessionField(session, 5));
        return (SecurityIdentifier)account.Translate(typeof(SecurityIdentifier));
    }

    private static IEnumerable<string> Blockers(string target) {
        // The hidden launcher window also identifies portable copies renamed by their owner.
        var windows = new HashSet<int>();
        var hwnd = IntPtr.Zero;
        while ((hwnd = FindWindowEx(IntPtr.Zero, hwnd, "ALTRun.Native.PerformanceProbe", null)) != IntPtr.Zero) {
            int pid;
            GetWindowThreadProcessId(hwnd, out pid);
            windows.Add(pid);
        }
        var candidates = new HashSet<int>(windows);
        foreach (var name in new[] { "ALTRunNext", "ALTRunModern" })
            foreach (var process in Process.GetProcessesByName(name))
                using (process) candidates.Add(process.Id);

        int session;
        using (var self = Process.GetCurrentProcess()) session = self.SessionId;
        SecurityIdentifier owner = null;
        var paths = new SortedSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (int pid in candidates) {
            using (var process = OpenProcess(0x1000, false, pid)) { // PROCESS_QUERY_LIMITED_INFORMATION
                if (process.IsInvalid) continue;
                var buffer = new StringBuilder(32768);
                int length = buffer.Capacity;
                if (!QueryFullProcessImageName(process, 0, buffer, ref length)) continue;
                var path = buffer.ToString();
                if (!String.Equals(path, target, StringComparison.OrdinalIgnoreCase)) {
                    SafeAccessTokenHandle token;
                    if (!OpenProcessToken(process, 8, out token)) continue; // TOKEN_QUERY
                    using (token)
                    using (var identity = new WindowsIdentity(token.DangerousGetHandle())) {
                        if (owner == null) owner = DesktopUser(session);
                        if (!owner.Equals(identity.User)) continue;
                    }
                    if (!windows.Contains(pid)) {
                        if (!File.Exists(path)) continue;
                        var product = FileVersionInfo.GetVersionInfo(path).ProductName;
                        if (product != "ALTRunNext" && product != "ALTRunModern") continue;
                    }
                }
                paths.Add(path);
            }
        }
        // Includes locks from another session or a process we could not inspect.
        if (IsLocked(target)) paths.Add(target);
        return paths;
    }

    private static bool IsLocked(string target) {
        try {
            using (File.Open(target, FileMode.Open, FileAccess.ReadWrite, FileShare.None)) {}
            return false;
        } catch (FileNotFoundException) {
            return false;
        } catch (DirectoryNotFoundException) {
            return false;
        } catch (IOException e) {
            int code = e.HResult & 0xffff;
            if (code == 32 || code == 33) return true;
            throw;
        }
    }

    private static int Elevate(string executable, string arguments) {
        try {
            var start = new ProcessStartInfo(executable, arguments) {
                UseShellExecute = true,
                Verb = "runas"
            };
            using (var process = Process.Start(start)) {
                process.WaitForExit();
                return process.ExitCode;
            }
        } catch (Win32Exception e) {
            if (e.NativeErrorCode == 1223) return 1223; // UAC cancelled
            throw;
        }
    }

    [STAThread]
    private static int Main(string[] args) {
        try {
            if (args[0] == "--elevate") return Elevate(args[1], args[2]);
            if (args[0] == "--check-target") return IsLocked(args[1]) ? Busy : 0;
            var paths = new List<string>(Blockers(Path.GetFullPath(args[0])));
            if (args.Length == 2 && paths.Count > 0) {
                string list = String.Join(Environment.NewLine, paths);
                if (File.Exists(args[1]) && File.ReadAllText(args[1], Encoding.Unicode) == list)
                    Console.Write("unchanged");
                else File.WriteAllText(args[1], list, Encoding.Unicode);
            }
            return paths.Count == 0 ? 0 : Busy;
        } catch (Exception e) {
            Console.Error.WriteLine(e.Message);
            return 1;
        }
    }
}
