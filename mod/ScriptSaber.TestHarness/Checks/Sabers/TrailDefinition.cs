using System;
using System.Collections.Generic;
using ScriptSaber.Interop;

namespace ScriptSaber.TestHarness.Checks.Sabers
{
    internal readonly struct TrailDefinition
    {
        private readonly TrailInfo info;

        internal TrailDefinition(uint index, string name, TrailInfo info)
        {
            Index = index;
            Name = name;
            this.info = info;
        }

        internal uint Index { get; }
        internal string Name { get; }
        internal TrailKind Kind => info.Kind;
        internal TrailBlend Blend => info.Blend;
        internal float Bottom => info.Bottom;
        internal float Top => info.Top;
        internal float Z => info.Z;
        internal float Width => info.Width;
        internal float Duration => info.Duration;
        internal float Opacity => info.Opacity;
        internal TrailMaterial Material => new TrailMaterial(info.Paint.First, info.Emission);
        internal IReadOnlyList<ColorStop>? Gradient => Stops(info.Paint);

        internal MaterialExpectation MaterialAt(PaintInfo? update) =>
            new MaterialExpectation(update is PaintInfo paint ? new TrailMaterial(paint.First, info.Emission) : Material);

        internal static IReadOnlyList<ColorStop>? Stops(PaintInfo paint)
        {
            if (paint.StopCount < 2) return null;
            var stops = new ColorStop[paint.StopCount];
            for (int index = 0; index < stops.Length; index++)
                stops[index] = paint.Stop(index);
            return stops;
        }
    }

    internal readonly struct TrailMaterial
    {
        internal TrailMaterial(ColorStop stop, float emission)
        {
            Stop = stop;
            Emission = emission;
        }

        internal ColorStop Stop { get; }
        internal float Emission { get; }
        internal BladeColorSource ColorSource => Stop.Source;
        internal byte Red => (byte)Stop.Color;
        internal byte Green => (byte)(Stop.Color >> 8);
        internal byte Blue => (byte)(Stop.Color >> 16);
    }
}
