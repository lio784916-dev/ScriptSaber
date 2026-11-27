using System.IO;
using System.Text;

namespace ScriptSaber.Language
{
    internal static class SaberFileReader
    {
        private const int MaximumBytes = 65_536;
        private static readonly UTF8Encoding Utf8 = new UTF8Encoding(false, true);

        internal static SaberDefinition Read(Stream stream)
        {
            // Read one extra byte to distinguish a full valid file from an oversized file.
            var bytes = new byte[MaximumBytes + 1];
            int count = 0;
            while (count < bytes.Length)
            {
                int read = stream.Read(bytes, count, bytes.Length - count);
                if (read == 0)
                    break;
                count += read;
            }

            if (count > MaximumBytes)
                throw new InvalidDataException($"The saber file exceeds the {MaximumBytes}-byte limit.");

            int offset = count >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF ? 3 : 0;
            string script;
            try
            {
                script = Utf8.GetString(bytes, offset, count - offset);
            }
            catch (DecoderFallbackException error)
            {
                throw new InvalidDataException("The saber file must be encoded as UTF-8.", error);
            }

            return SaberParser.Parse(script);
        }
    }
}
