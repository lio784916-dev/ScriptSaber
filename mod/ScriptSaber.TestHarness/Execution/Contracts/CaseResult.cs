using System;
using System.Collections.Generic;

namespace ScriptSaber.TestHarness.Execution.Contracts
{
    internal abstract class CaseResult
    {
        protected CaseResult(Dictionary<string, bool> assertions, object observed, object frames)
        {
            Assertions = assertions;
            Observed = observed;
            Frames = frames;
        }

        internal Dictionary<string, bool> Assertions { get; }
        internal object Observed { get; }
        internal object Frames { get; }
    }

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

    internal sealed class EventCaseResult : CaseResult
    {
        internal EventCaseResult(string check, Dictionary<string, bool> assertions, Func<string> screenshot, object observed,
            object frames)
            : base(assertions, observed, frames)
        {
            Check = check;
            Screenshot = screenshot;
        }

        internal string Check { get; }
        internal Func<string> Screenshot { get; }
    }
}
