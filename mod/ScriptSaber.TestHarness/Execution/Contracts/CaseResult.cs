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
