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
                    return (AbiConstants.IO_SUCCESS, Encoding.UTF8.GetBytes(GUIUtility.systemCopyBuffer ?? ""));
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
