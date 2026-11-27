using System;
using System.Globalization;

namespace ScriptSaber.Language
{
    internal sealed class SaberParseException : FormatException
    {
        internal SaberParseException(string message, int line, int column)
            : base($"Line {line}, column {column}: {message}")
        {
            Line = line;
            Column = column;
        }

        internal int Line { get; }
        internal int Column { get; }
    }

    internal sealed class SaberParser
    {
        private const int MaximumNameLength = 64;
        private const int MaximumNumberLength = 28;
        private readonly string text;
        private int offset;
        private int line = 1;
        private int column = 1;

        private SaberParser(string text)
        {
            this.text = text;
        }

        internal static SaberDefinition Parse(string text)
        {
            return new SaberParser(text ?? throw new ArgumentNullException(nameof(text))).ReadSaber();
        }

        private SaberDefinition ReadSaber()
        {
            Expect("saber");
            Token name = ReadToken();
            if (!name.IsQuoted || string.IsNullOrWhiteSpace(name.Text))
                throw name.Error("Expected a non-empty quoted saber name.");

            Expect("version");
            Token version = ReadToken();
            if (version.IsQuoted || version.Text != "0.1")
                throw version.Error("Expected the supported saber language version 0.1.");

            Expect("{");
            Expect("part");
            Expect("blade");
            Expect("{");
            Expect("box");
            float width = ReadDimension("width", 1, 500);
            float depth = ReadDimension("depth", 1, 500);
            float length = ReadDimension("length", 10, 2000);
            Expect("color");
            Expect("=");
            var color = ReadColor();
            Expect("}");
            Expect("}");

            Token end = ReadToken();
            if (end.IsQuoted || end.Text.Length != 0)
                throw end.Error("Expected the end of the file.");

            return new SaberDefinition(name.Text, width, depth, length, color);
        }

        private float ReadDimension(string name, int minimumMm, int maximumMm)
        {
            Expect(name);
            Expect("=");
            Token token = ReadToken();
            int unitStart = 0;
            while (unitStart < token.Text.Length && IsDigit(token.Text[unitStart]))
                unitStart++;

            if (token.IsQuoted || unitStart == 0)
                throw token.Error($"Expected a decimal {name} with a unit of mm, cm, or m.");

            if (unitStart < token.Text.Length && token.Text[unitStart] == '.')
            {
                int fractionStart = ++unitStart;
                while (unitStart < token.Text.Length && IsDigit(token.Text[unitStart]))
                    unitStart++;
                if (unitStart == fractionStart)
                    throw token.Error("Expected at least one digit after the decimal point.");
            }

            if (unitStart > MaximumNumberLength || !decimal.TryParse(token.Text.Substring(0, unitStart),
                NumberStyles.AllowDecimalPoint, CultureInfo.InvariantCulture, out decimal value))
            {
                throw token.Error($"Expected a decimal number of at most {MaximumNumberLength} characters.");
            }

            decimal mmPerUnit = token.Text.Substring(unitStart) switch
            {
                "mm" => 1m,
                "cm" => 10m,
                "m" => 1000m,
                _ => throw token.Error("Expected a unit of mm, cm, or m immediately after the number."),
            };

            if (value < minimumMm / mmPerUnit || value > maximumMm / mmPerUnit)
                throw token.Error($"The {name} must be between {minimumMm} mm and {maximumMm} mm.");

            return (float)(value / (1000m / mmPerUnit));
        }

        private (byte Red, byte Green, byte Blue)? ReadColor()
        {
            Token token = ReadToken();
            if (!token.IsQuoted && token.Text == "player.color")
                return null;

            const string expectedColor = "Expected player.color or a color of the form #RRGGBB.";
            if (token.IsQuoted || token.Text.Length != 7 || token.Text[0] != '#')
                throw token.Error(expectedColor);

            int rgb = 0;
            for (int i = 1; i < token.Text.Length; i++)
            {
                char character = token.Text[i];
                int digit;
                if (IsDigit(character))
                    digit = character - '0';
                else if (character >= 'A' && character <= 'F')
                    digit = character - 'A' + 10;
                else if (character >= 'a' && character <= 'f')
                    digit = character - 'a' + 10;
                else
                    throw token.Error(expectedColor);

                rgb = (rgb << 4) | digit;
            }

            return ((byte)(rgb >> 16), (byte)((rgb >> 8) & 0xFF), (byte)(rgb & 0xFF));
        }

        private void Expect(string expected)
        {
            Token token = ReadToken();
            if (token.IsQuoted || token.Text != expected)
                throw token.Error($"Expected '{expected}'.");
        }

        private Token ReadToken()
        {
            SkipTrivia();
            int start = offset;
            int startLine = line;
            int startColumn = column;
            if (offset == text.Length)
                return new Token("", startLine, startColumn);

            char first = text[offset];
            if (first == '"')
                return ReadQuotedName(startLine, startColumn);

            Advance();
            if (!IsPunctuation(first))
            {
                while (offset < text.Length && !IsWhitespace(text[offset]) && !IsPunctuation(text[offset])
                    && text[offset] != '"' && !StartsComment())
                {
                    Advance();
                }
            }

            return new Token(text.Substring(start, offset - start), startLine, startColumn);
        }

        private Token ReadQuotedName(int startLine, int startColumn)
        {
            Advance();
            int start = offset;
            while (offset < text.Length && text[offset] != '"')
            {
                var category = CharUnicodeInfo.GetUnicodeCategory(text, offset);
                if (category == UnicodeCategory.Control || category == UnicodeCategory.Format
                    || category == UnicodeCategory.LineSeparator || category == UnicodeCategory.ParagraphSeparator
                    || category == UnicodeCategory.Surrogate)
                {
                    throw new SaberParseException("A saber name must stay on one line and contain printable characters.", line, column);
                }

                bool isPair = char.IsSurrogatePair(text, offset);
                Advance();
                if (isPair)
                    Advance();

                if (offset - start > MaximumNameLength)
                    throw new SaberParseException($"A saber name is limited to {MaximumNameLength} UTF-16 code units.", startLine, startColumn);
            }

            if (offset == text.Length)
                throw new SaberParseException("Unterminated saber name.", startLine, startColumn);

            string name = text.Substring(start, offset - start);
            Advance();
            return new Token(name, startLine, startColumn, isQuoted: true);
        }

        private void SkipTrivia()
        {
            while (offset < text.Length)
            {
                if (IsWhitespace(text[offset]))
                {
                    Advance();
                }
                else if (StartsComment())
                {
                    while (offset < text.Length && text[offset] != '\r' && text[offset] != '\n')
                        Advance();
                }
                else
                {
                    break;
                }
            }
        }

        private void Advance()
        {
            char current = text[offset++];
            if (current == '\r')
            {
                if (offset < text.Length && text[offset] == '\n')
                    offset++;
                line++;
                column = 1;
            }
            else if (current == '\n')
            {
                line++;
                column = 1;
            }
            else
            {
                column++;
            }
        }

        private bool StartsComment()
        {
            return offset + 1 < text.Length && text[offset] == '/' && text[offset + 1] == '/';
        }

        private static bool IsDigit(char character) => character >= '0' && character <= '9';
        private static bool IsWhitespace(char character) => character == ' ' || character == '\t' || character == '\r' || character == '\n';
        private static bool IsPunctuation(char character) => character == '{' || character == '}' || character == '=';

        private readonly struct Token
        {
            internal Token(string text, int line, int column, bool isQuoted = false)
            {
                Text = text;
                Line = line;
                Column = column;
                IsQuoted = isQuoted;
            }

            internal string Text { get; }
            internal int Line { get; }
            internal int Column { get; }
            internal bool IsQuoted { get; }

            internal SaberParseException Error(string message) => new SaberParseException(message, Line, Column);
        }
    }
}
