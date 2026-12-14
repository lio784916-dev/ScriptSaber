using System;
using System.Collections;
using System.IO;
using System.Linq;
using Newtonsoft.Json.Linq;
using ScriptSaber.TestHarness.Checks.Events;
using ScriptSaber.TestHarness.Checks.Sabers;
using ScriptSaber.TestHarness.Execution.Contracts;
using ScriptSaber.TestHarness.Game;
using ScriptSaber.TestHarness.Observation;

namespace ScriptSaber.TestHarness.Execution
{
    internal sealed partial class HarnessRun
    {
        private static bool ReadingDiagnosticCube => false;

        private void PublishError(string failurePhase, Exception failure) =>
            WriteJson("error.json", new
            {
                runId,
                caseId = CaseId,
                sessionId,
                processId,
                inputSha256,
                sourceHashes,
                phase = failurePhase,
                error = failure.ToString(),
                gameplayEvents = eventDiagnostics?.Invoke(),
                gameErrors = FinishGameErrors(),
            });

        private static IEnumerable PrepareChecks(JObject request, byte[] input, CaseContext context, string? eventCheck) =>
            Enumerable.Empty<object>();

        private static IDisposable? SetUpChecks(JObject request, string? eventCheck)
        {
            if (eventCheck == null || (bool?)request["reflectionCheck"] == true
                || (bool?)request["surfaceReflectionCheck"] == true || (bool?)request["measureSurface"] == true
                || (bool?)request["colorOverride"] == true)
                throw new InvalidDataException("The smoke harness only supports standalone Smoke, Cuts and FullCombo checks.");
            SaberExpectation.ReadRequirePixels(request["requirePixels"]);
            return null;
        }

        private static SaberExpectation? OpenSaber(byte[] input) =>
            SaberExpectation.Open(input, Array.Empty<RequiredPartPixels>());

        private IEnumerable StartChecks(MenuTransitionsHelper transitions, GameFlow flow, CaseContext context,
            SoloFixture fixture, GameplayModifiers modifiers, string? eventCheck, string expectedInputSha256,
            SaberExpectation? expectedSaber) =>
            GameplayEventProbe.RunCase(eventCheck!, expectedInputSha256, expectedSaber != null, flow, fixture,
                transitions, modifiers, context, null, null);

        private void PublishChecks(CaseResult completed, GameError[] errors, string resultOutcome) =>
            PublishEvents((EventCaseResult)completed, errors, resultOutcome, null);
    }
}
