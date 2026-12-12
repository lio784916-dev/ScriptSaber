using System;

namespace ScriptSaber.TestHarness.Execution.Contracts
{
    internal sealed class CaseContext
    {
        internal CaseContext(float deadline, int processId, Action<string> setPhase, Action<string> writeLog,
            Action<string, byte[]> writeImage, Func<(int Count, string? Sha256)> finishSourceRead,
            Action<Func<object>> reportDiagnostics, Action<CaseResult> complete)
        {
            Deadline = deadline;
            ProcessId = processId;
            SetPhase = setPhase;
            WriteLog = writeLog;
            WriteImage = writeImage;
            FinishSourceRead = finishSourceRead;
            ReportDiagnostics = reportDiagnostics;
            Complete = complete;
        }

        internal float Deadline { get; }
        internal int ProcessId { get; }
        internal Action<string> SetPhase { get; }
        internal Action<string> WriteLog { get; }
        internal Action<string, byte[]> WriteImage { get; }
        internal Func<(int Count, string? Sha256)> FinishSourceRead { get; }
        internal Action<Func<object>> ReportDiagnostics { get; }
        internal Action<CaseResult> Complete { get; }
    }
}
