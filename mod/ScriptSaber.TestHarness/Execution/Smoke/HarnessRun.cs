using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Newtonsoft.Json.Linq;
using ScriptSaber.TestHarness.Checks.Events;
using ScriptSaber.TestHarness.Checks.Smoke;
using ScriptSaber.TestHarness.Checks.Sabers;
using ScriptSaber.TestHarness.Execution.Contracts;
using ScriptSaber.TestHarness.Game;
using ScriptSaber.TestHarness.Observation;

namespace ScriptSaber.TestHarness.Execution
{
    internal sealed partial class HarnessRun
    {
        private void PublishError(string failurePhase, Exception failure) =>
            WriteJson("error.json", new
            {
                runId,
                caseId = CaseId,
                sessionId,
                processId,
                inputSha256,
                phase = failurePhase,
                error = failure.ToString(),
                gameplayEvents = eventDiagnostics?.Invoke(),
                gameErrors = FinishGameErrors(),
            });

        private IEnumerable<string> ImageNames => GameplayEventProbe.ImageNames;

        private static IEnumerable PrepareChecks(JObject request, byte[] input, CaseContext context, string? eventCheck) =>
            Enumerable.Empty<object>();

        private static void ValidateChecks(JObject request, string? eventCheck)
        {
            if (eventCheck == null || (bool?)request["reflectionCheck"] == true
                || (bool?)request["surfaceReflectionCheck"] == true || (bool?)request["measureSurface"] == true
                || (bool?)request["colorOverride"] == true)
                throw new InvalidDataException("The smoke harness only supports standalone Smoke, Cuts and FullCombo checks.");
            SaberExpectation.ReadRequirePixels(request["requirePixels"]);
        }

        private static SaberExpectation? OpenSaber(byte[] input) =>
            SaberExpectation.Open(input, Array.Empty<RequiredPartPixels>());

        private IEnumerable StartChecks(MenuTransitionsHelper transitions, GameFlow flow, CaseContext context,
            SoloFixture fixture, GameplayModifiers modifiers, string? eventCheck, string expectedInputSha256,
            SaberExpectation? expectedSaber)
        {
            using var smoke = eventCheck == "Smoke" ? new SmokeInputs() : null;
            SoloGameplay solo = null!;
            foreach (object? step in StartSolo(flow, transitions, fixture, modifiers, null, null, value => solo = value))
                yield return step;

            var steps = GameplayEventProbe.RunCase(eventCheck!, expectedInputSha256, expectedSaber != null, flow, fixture,
                solo, context, null, null, smoke);
            foreach (object? step in Forward(steps))
                yield return step;
        }

        private void PublishChecks(CaseResult completed, GameError[] errors, string resultOutcome) =>
            PublishEvents((EventCaseResult)completed, errors, resultOutcome, null);
    }
}
