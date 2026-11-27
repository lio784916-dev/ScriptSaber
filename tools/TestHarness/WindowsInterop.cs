using System;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using Microsoft.Win32.SafeHandles;

namespace ScriptSaber.TestHarness
{
    public static class DetachedProcess
    {
        private const uint CreateNoWindow = 0x08000000;
        private const uint ExtendedStartupInfoPresent = 0x00080000;
        private const uint WaitTimeout = 0x00000102;
        private const int UseStandardHandles = 0x00000100;
        private static readonly IntPtr HandleList = new IntPtr(0x00020002);

        public static Process Start(string executable, string arguments, string workingDirectory, string logDirectory)
        {
            // Open files for the child's standard streams, including an empty input to prevent reads from the caller.
            string input = Path.Combine(logDirectory, "game.stdin");
            using (var stdin = new FileStream(input, FileMode.CreateNew, FileAccess.ReadWrite,
                FileShare.Read | FileShare.Inheritable, 1, FileOptions.DeleteOnClose))
            using (var stdout = new FileStream(Path.Combine(logDirectory, "game.stdout.log"), FileMode.CreateNew,
                FileAccess.Write, FileShare.Read | FileShare.Inheritable))
            using (var stderr = new FileStream(Path.Combine(logDirectory, "game.stderr.log"), FileMode.CreateNew,
                FileAccess.Write, FileShare.Read | FileShare.Inheritable))
            {
                IntPtr size = IntPtr.Zero;
                InitializeProcThreadAttributeList(IntPtr.Zero, 1, 0, ref size);
                if (size == IntPtr.Zero)
                    throw new Win32Exception(Marshal.GetLastWin32Error());
                IntPtr attributes = Marshal.AllocHGlobal(size);
                IntPtr handles = IntPtr.Zero;
                bool initialized = false;
                try
                {
                    if (!InitializeProcThreadAttributeList(attributes, 1, 0, ref size))
                        throw new Win32Exception(Marshal.GetLastWin32Error());
                    initialized = true;

                    // Without a handle list, the child can inherit the parent's pipe handles even with redirected streams.
                    var startup = new StartupInfoEx
                    {
                        Info = new StartupInfo
                        {
                            Size = Marshal.SizeOf(typeof(StartupInfoEx)),
                            Flags = UseStandardHandles,
                            StdInput = stdin.SafeFileHandle.DangerousGetHandle(),
                            StdOutput = stdout.SafeFileHandle.DangerousGetHandle(),
                            StdError = stderr.SafeFileHandle.DangerousGetHandle(),
                        },
                        Attributes = attributes,
                    };
                    handles = Marshal.AllocHGlobal(IntPtr.Size * 3);
                    Marshal.WriteIntPtr(handles, 0, startup.Info.StdInput);
                    Marshal.WriteIntPtr(handles, IntPtr.Size, startup.Info.StdOutput);
                    Marshal.WriteIntPtr(handles, IntPtr.Size * 2, startup.Info.StdError);
                    if (!UpdateProcThreadAttribute(attributes, 0, HandleList, handles, new IntPtr(IntPtr.Size * 3),
                        IntPtr.Zero, IntPtr.Zero))
                        throw new Win32Exception(Marshal.GetLastWin32Error());

                    var commandLine = new StringBuilder("\"" + executable + "\" " + arguments);
                    ProcessInfo child;
                    if (!CreateProcess(executable, commandLine, IntPtr.Zero, IntPtr.Zero, true,
                        CreateNoWindow | ExtendedStartupInfoPresent, IntPtr.Zero, workingDirectory, ref startup, out child))
                        throw new Win32Exception(Marshal.GetLastWin32Error());
                    try
                    {
                        var process = Process.GetProcessById(child.ProcessId);
                        try
                        {
                            // Pin the Process object's handle before checking that the process created above still lives.
                            if (process.Handle == IntPtr.Zero || WaitForSingleObject(child.Process, 0) != WaitTimeout)
                                throw new InvalidOperationException("The launched process exited before initialization.");
                            return process;
                        }
                        catch
                        {
                            process.Dispose();
                            throw;
                        }
                    }
                    finally
                    {
                        CloseHandle(child.Process);
                        CloseHandle(child.Thread);
                    }
                }
                finally
                {
                    if (initialized)
                        DeleteProcThreadAttributeList(attributes);
                    Marshal.FreeHGlobal(handles);
                    Marshal.FreeHGlobal(attributes);
                }
            }
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct StartupInfo
        {
            public int Size;
            public IntPtr Reserved;
            public IntPtr Desktop;
            public IntPtr Title;
            public int X;
            public int Y;
            public int XSize;
            public int YSize;
            public int XCountChars;
            public int YCountChars;
            public int FillAttribute;
            public int Flags;
            public short ShowWindow;
            public short ReservedSize;
            public IntPtr ReservedData;
            public IntPtr StdInput;
            public IntPtr StdOutput;
            public IntPtr StdError;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct StartupInfoEx
        {
            public StartupInfo Info;
            public IntPtr Attributes;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct ProcessInfo
        {
            public IntPtr Process;
            public IntPtr Thread;
            public int ProcessId;
            public int ThreadId;
        }

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern bool InitializeProcThreadAttributeList(IntPtr list, int count, int flags, ref IntPtr size);

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern bool UpdateProcThreadAttribute(IntPtr list, int flags, IntPtr attribute, IntPtr value,
            IntPtr size, IntPtr previousValue, IntPtr returnSize);

        [DllImport("kernel32.dll")]
        private static extern void DeleteProcThreadAttributeList(IntPtr list);

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern bool CreateProcess(string applicationName, StringBuilder commandLine,
            IntPtr processSecurity, IntPtr threadSecurity, bool inheritHandles, uint flags, IntPtr environment,
            string currentDirectory, ref StartupInfoEx startup, out ProcessInfo child);

        [DllImport("kernel32.dll")]
        private static extern uint WaitForSingleObject(IntPtr handle, uint milliseconds);

        [DllImport("kernel32.dll")]
        private static extern bool CloseHandle(IntPtr handle);
    }

    public static class PathIdentity
    {
        private const uint ShareReadWriteDelete = 0x00000007;
        private const uint OpenExisting = 3;
        private const uint BackupSemantics = 0x02000000;
        private const int FileIdInfo = 18;

        public static bool AreSame(string first, string second)
        {
            using (var left = OpenPath(first))
            using (var right = OpenPath(second))
            {
                if (left == null || right == null)
                    return false;

                FileIdentity firstIdentity = ReadIdentity(left);
                FileIdentity secondIdentity = ReadIdentity(right);
                return firstIdentity.VolumeSerialNumber == secondIdentity.VolumeSerialNumber
                    && firstIdentity.FileIdLow == secondIdentity.FileIdLow
                    && firstIdentity.FileIdHigh == secondIdentity.FileIdHigh;
            }
        }

        private static SafeFileHandle OpenPath(string path)
        {
            // Zero desired access permits metadata queries while an editor holds the file open.
            // Backup semantics permits directories, and omitting OPEN_REPARSE_POINT follows links.
            var handle = CreateFile(path, 0, ShareReadWriteDelete, IntPtr.Zero, OpenExisting,
                BackupSemantics, IntPtr.Zero);
            if (!handle.IsInvalid)
                return handle;

            int error = Marshal.GetLastWin32Error();
            handle.Dispose();
            if (error == 2 || error == 3)
                return null;
            throw new Win32Exception(error);
        }

        private static FileIdentity ReadIdentity(SafeFileHandle handle)
        {
            FileIdentity identity;
            if (!GetFileInformationByHandleEx(handle, FileIdInfo, out identity, Marshal.SizeOf(typeof(FileIdentity))))
                throw new Win32Exception(Marshal.GetLastWin32Error());
            return identity;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct FileIdentity
        {
            public ulong VolumeSerialNumber;
            public ulong FileIdLow;
            public ulong FileIdHigh;
        }

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern SafeFileHandle CreateFile(string fileName, uint access, uint shareMode,
            IntPtr security, uint disposition, uint flags, IntPtr template);

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern bool GetFileInformationByHandleEx(SafeFileHandle file, int informationClass,
            out FileIdentity information, int informationSize);
    }
}
