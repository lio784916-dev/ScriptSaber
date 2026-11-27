namespace ScriptSaber.Language
{
    internal sealed class SaberDefinition
    {
        internal SaberDefinition(
            string name, float width, float depth, float length, (byte Red, byte Green, byte Blue)? fixedColor)
        {
            Name = name;
            Width = width;
            Depth = depth;
            Length = length;
            UsesPlayerColor = !fixedColor.HasValue;
            Red = fixedColor?.Red ?? 0;
            Green = fixedColor?.Green ?? 0;
            Blue = fixedColor?.Blue ?? 0;
        }

        internal string Name { get; }
        internal float Width { get; }
        internal float Depth { get; }
        internal float Length { get; }
        internal bool UsesPlayerColor { get; }
        internal byte Red { get; }
        internal byte Green { get; }
        internal byte Blue { get; }
    }
}
