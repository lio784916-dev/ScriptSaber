using System;
using System.Text;
using ScriptSaber.Interop;
using UnityEngine;

namespace ScriptSaber.Viewer
{
    internal static class ViewerIo
    {
        internal static (uint Result, byte[]? Response) Respond(ActionKind kind, byte[] payload)
        {
            switch (kind)
            {
                case ActionKind.ReadClipboard:
                    string text = GUIUtility.systemCopyBuffer ?? "";
                    if (Encoding.UTF8.GetByteCount(text) > AbiConstants.MAX_IO_BYTES)
                        return (AbiConstants.IO_FAILED, Encoding.UTF8.GetBytes("Clipboard text exceeds 2 MiB"));
                    return (AbiConstants.IO_SUCCESS, Encoding.UTF8.GetBytes(text));
                case ActionKind.WriteClipboard:
                    GUIUtility.systemCopyBuffer = Encoding.UTF8.GetString(payload);
                    return (AbiConstants.IO_SUCCESS, null);
                case ActionKind.CapturePreview:
                    return (AbiConstants.IO_FAILED, Encoding.UTF8.GetBytes("Preview capture is unsupported in VR"));
                default:
                    throw new ArgumentOutOfRangeException(nameof(kind));
            }
        }
    }
}
