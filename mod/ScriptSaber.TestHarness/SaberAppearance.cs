using Newtonsoft.Json.Linq;

namespace ScriptSaber.TestHarness
{
    internal readonly struct SaberAppearance
    {
        private readonly int thicknessOffset, lengthOffset, trailLengthOffset, trailOpacityOffset;
        private readonly bool hidden;

        internal SaberAppearance(int thickness = 100, int length = 100, int trailLength = 100,
            int trailOpacity = 100, uint? color = null, bool trailsVisible = true)
        {
            thicknessOffset = thickness - 100;
            lengthOffset = length - 100;
            trailLengthOffset = trailLength - 100;
            trailOpacityOffset = trailOpacity - 100;
            TrailColor = color;
            hidden = !trailsVisible;
        }

        internal int Thickness => thicknessOffset + 100;
        internal int Length => lengthOffset + 100;
        internal int TrailLength => trailLengthOffset + 100;
        internal int TrailOpacity => trailOpacityOffset + 100;
        internal uint? TrailColor { get; }
        internal bool TrailsVisible => !hidden;
        internal bool EditsStockTrail => lengthOffset != 0 || trailLengthOffset != 0
            || trailOpacityOffset != 0 || TrailColor.HasValue;

        internal JObject Json(double[]? values) => new JObject
        {
            ["thickness"] = Thickness,
            ["length"] = Length,
            ["trailLength"] = TrailLength,
            ["trailOpacity"] = TrailOpacity,
            ["trailColor"] = TrailColor is uint color
                ? (JToken)new JArray((byte)(color >> 16), (byte)(color >> 8), (byte)color) : JValue.CreateNull(),
            ["trailVisible"] = TrailsVisible,
            ["parameters"] = values?.Length > 0 ? new JObject { ["width"] = values[0] } : new JObject(),
        };
    }
}
