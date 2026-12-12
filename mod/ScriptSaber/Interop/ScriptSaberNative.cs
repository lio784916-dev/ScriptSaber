using System;
using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;

namespace ScriptSaber.Interop
{
    internal unsafe partial struct StepInfo
    {
        internal uint MeshGeneration(Pane pane) => MeshGenerations[(int)pane];

        internal bool UiChanged(Pane pane)
        {
            StepFlags flag = pane switch
            {
                Pane.Main => StepFlags.MainUi,
                Pane.Left => StepFlags.LeftUi,
                Pane.Right => StepFlags.RightUi,
                _ => throw new ArgumentOutOfRangeException(nameof(pane)),
            };
            return (Flags & flag) != 0;
        }
    }

    internal partial struct PaintInfo
    {
        internal ColorStop Stop(int index) => index switch
        {
            0 => First, 1 => Second, 2 => Third, 3 => Fourth,
            _ => throw new ArgumentOutOfRangeException(nameof(index)),
        };
    }

    internal partial struct FrameEventState
    {
        internal static FrameEventState Missing => new FrameEventState { Elapsed = double.PositiveInfinity };
    }

    internal sealed unsafe partial class NativeMethods : IDisposable
    {
        private IntPtr library;

        internal static NativeMethods Load(string path)
        {
            // The managed plugin and native DLL have the same case-insensitive basename.
            // Load the native module by its explicit path independently of Mono's search path.
            IntPtr library = LoadLibrary(Path.GetFullPath(path));
            if (library == IntPtr.Zero)
                throw new Win32Exception(Marshal.GetLastWin32Error(), $"Could not load {path}.");
            try
            {
                return new NativeMethods(library);
            }
            catch
            {
                FreeLibrary(library);
                throw;
            }
        }

        private T Bind<T>(string name) where T : Delegate
        {
            IntPtr address = GetProcAddress(library, name);
            if (address == IntPtr.Zero)
                throw new EntryPointNotFoundException(name);
            return Marshal.GetDelegateForFunctionPointer<T>(address);
        }

        public void Dispose()
        {
            if (library == IntPtr.Zero)
                return;
            FreeLibrary(library);
            library = IntPtr.Zero;
        }

        [DllImport("kernel32.dll", EntryPoint = "LoadLibraryW", CharSet = CharSet.Unicode, ExactSpelling = true, SetLastError = true)]
        private static extern IntPtr LoadLibrary(string path);

        [DllImport("kernel32.dll", CharSet = CharSet.Ansi, ExactSpelling = true)]
        private static extern IntPtr GetProcAddress(IntPtr library, string name);

        [DllImport("kernel32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool FreeLibrary(IntPtr library);
    }
}
