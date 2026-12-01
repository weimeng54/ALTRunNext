// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

using System;
using System.Diagnostics;
using System.IO;
using System.Security.Principal;
using System.Threading;

internal static class DesktopLaunch {
    private const int CreateTask = 2;
    private const int S4ULogon = 2;
    private const int InteractiveToken = 3;
    private const int UseSessionId = 4;
    private const int ExecuteAction = 0;
    private const int Limited = 0;
    private const int Ready = 3;
    private const int Running = 4;

    internal static void Open(string executable, int session, SecurityIdentifier user) {
        if (session == 0 && (user.IsWellKnown(WellKnownSidType.LocalSystemSid) ||
            user.IsWellKnown(WellKnownSidType.LocalServiceSid) ||
            user.IsWellKnown(WellKnownSidType.NetworkServiceSid))) return;

        dynamic scheduler = Activator.CreateInstance(Type.GetTypeFromProgID("Schedule.Service", true));
        scheduler.Connect();
        dynamic folder = scheduler.GetFolder("\\");
        dynamic definition = scheduler.NewTask(0);
        int logon = session == 0 ? S4ULogon : InteractiveToken;
        definition.Principal.UserId = user.Value;
        definition.Principal.LogonType = logon;
        definition.Principal.RunLevel = Limited;
        definition.Settings.DisallowStartIfOnBatteries = false;
        definition.Settings.StopIfGoingOnBatteries = false;
        definition.Settings.ExecutionTimeLimit = "PT0S";
        dynamic action = definition.Actions.Create(ExecuteAction);
        action.Path = executable;
        action.Arguments = "--show";
        action.WorkingDirectory = Path.GetDirectoryName(executable);

        string name = "ALTRunNext-Open-" + Guid.NewGuid().ToString("N");
        dynamic task = folder.RegisterTaskDefinition(name, definition, CreateTask, user.Value, null, logon);
        try {
            task.RunEx(null, session == 0 ? 0 : UseSessionId, session, null);
            var clock = Stopwatch.StartNew();
            while (clock.ElapsedMilliseconds < 5000) {
                int state = task.State;
                if (state == Running) return;
                if (state == Ready && ((DateTime)task.LastRunTime).Year > 2000) {
                    int status = task.LastTaskResult;
                    if (status == 0) return;
                    throw new InvalidOperationException("ALTRunNext startup returned " + status);
                }
                Thread.Sleep(25);
            }
            throw new TimeoutException("ALTRunNext startup timed out");
        } finally {
            folder.DeleteTask(name, 0);
        }
    }
}
