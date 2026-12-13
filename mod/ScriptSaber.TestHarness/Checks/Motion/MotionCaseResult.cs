using System.Collections.Generic;
using ScriptSaber.TestHarness.Execution.Contracts;

namespace ScriptSaber.TestHarness.Checks.Motion
{
    internal sealed class MotionCaseResult : CaseResult
    {
        internal MotionCaseResult(Dictionary<string, bool> assertions, string screenshot, object observed, object frames,
            IReadOnlyList<string> warnings, object? customTrailFailure)
            : base(assertions, observed, frames)
        {
            Screenshot = screenshot;
            Warnings = warnings;
            CustomTrailFailure = customTrailFailure;
        }

        internal string Screenshot { get; }
        internal IReadOnlyList<string> Warnings { get; }
        internal object? CustomTrailFailure { get; }
    }
}
