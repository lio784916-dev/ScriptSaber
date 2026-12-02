using System;
using System.Collections.Generic;

namespace ScriptSaber.Interop
{
    internal static unsafe class TrailSampling
    {
        internal static NativeMethods.TrailColorSample[] Sample(
            IReadOnlyList<TrailStop> gradient,
            float[] ages,
            uint playerColorSrgb,
            float emission)
        {
            var stops = new NativeMethods.TrailGradientStop[gradient.Count];
            for (int index = 0; index < gradient.Count; index++)
            {
                TrailStop stop = gradient[index];
                stops[index] = new NativeMethods.TrailGradientStop
                {
                    Position = stop.Position,
                    ColorSrgb = stop.ColorSource == BladeColorSource.PlayerColor
                        ? 0x01000000
                        : ((uint)stop.Red << 16) | ((uint)stop.Green << 8) | stop.Blue,
                };
            }
            var samples = new NativeMethods.TrailColorSample[ages.Length];
            NativeMethods.Status status;
            UIntPtr count;
            fixed (NativeMethods.TrailGradientStop* stopPtr = stops)
            fixed (float* agePtr = ages)
            fixed (NativeMethods.TrailColorSample* samplePtr = samples)
            {
                status = NativeMethods.TrailColors(stopPtr, (uint)stops.Length,
                    agePtr, new UIntPtr((uint)ages.Length), playerColorSrgb, emission,
                    samplePtr, new UIntPtr((uint)samples.Length), out count);
            }
            if (status != NativeMethods.Status.Ok || count != new UIntPtr((uint)ages.Length))
                throw new InvalidOperationException($"Native TrailColors returned an unexpected result: {status}.");
            return samples;
        }
    }
}
