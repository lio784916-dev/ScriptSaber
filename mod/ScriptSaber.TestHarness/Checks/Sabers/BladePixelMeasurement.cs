namespace ScriptSaber.TestHarness.Checks.Sabers
{
    internal sealed class BladePixelMeasurement
    {
        private BladePixelMeasurement(int sampleCount, int whitePixelCount, double red, double green, double blue)
        {
            SampleCount = sampleCount;
            WhitePixelCount = whitePixelCount;
            MeanRgb = new[] { red, green, blue };
            MeanLuma = 0.2126d * red + 0.7152d * green + 0.0722d * blue;
        }

        internal static BladePixelMeasurement? From(
            (int Samples, int Whites, double Red, double Green, double Blue)? pixels) =>
            pixels is { } sample
                ? new BladePixelMeasurement(sample.Samples, sample.Whites, sample.Red, sample.Green, sample.Blue)
                : null;

        public int SampleCount { get; }
        public int WhitePixelCount { get; }
        public double[] MeanRgb { get; }
        public double MeanLuma { get; }
    }
}
