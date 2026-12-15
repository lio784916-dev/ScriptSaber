using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using Microsoft.Win32.SafeHandles;

namespace ScriptSaber.TestHarness.Execution
{
    public static class LocalPathGuard
    {
        private const uint InvalidFileAttributes = 0xFFFFFFFF;
        private const int ErrorFileNotFound = 2;
        private const int ErrorPathNotFound = 3;
        private const uint ShareReadWriteDelete = 0x00000007;
        private const uint OpenExisting = 3;
        private const uint BackupSemantics = 0x02000000;
        private const uint OpenReparsePoint = 0x00200000;
        private const uint VolumeNameDos = 0x0;
        private const uint VolumeNameNt = 0x2;
        private const uint DriveRemote = 4;

        public static void AssertLocalPathNoFollow(string path)
        {
            ResolveDosPath(path);
        }

        public static string ResolveDosPath(string path)
        {
            return ResolveFinalPathTopDown(path, VolumeNameDos);
        }

        public static string ResolveNtPath(string path)
        {
            return ResolveFinalPathTopDown(path, VolumeNameNt);
        }

        public static bool PathsOverlap(string firstPath, string secondPath)
        {
            if (string.IsNullOrWhiteSpace(firstPath) || string.IsNullOrWhiteSpace(secondPath))
                return false;
            string a = ResolveNtPath(firstPath);
            string b = ResolveNtPath(secondPath);
            return a.Equals(b, StringComparison.OrdinalIgnoreCase)
                || a.StartsWith(b + "\\", StringComparison.OrdinalIgnoreCase)
                || b.StartsWith(a + "\\", StringComparison.OrdinalIgnoreCase);
        }

        public static void AssertSafeDirectoryTree(string dirPath)
        {
            if (string.IsNullOrWhiteSpace(dirPath))
                throw new ArgumentException("Directory path must not be empty.", "dirPath");
            uint dirAttrs = GetFileAttributes(dirPath);
            if (dirAttrs == InvalidFileAttributes)
                throw new Win32Exception(Marshal.GetLastWin32Error());
            if ((dirAttrs & (uint)FileAttributes.ReparsePoint) != 0)
                throw new IOException("Isolated directory must not be a link or junction: " + dirPath);
            if ((dirAttrs & (uint)FileAttributes.Directory) == 0)
                throw new IOException("Isolated path is not a directory: " + dirPath);

            foreach (string entry in Directory.GetFileSystemEntries(dirPath))
            {
                uint attrs = GetFileAttributes(entry);
                if (attrs == InvalidFileAttributes)
                    throw new Win32Exception(Marshal.GetLastWin32Error());
                if ((attrs & (uint)FileAttributes.ReparsePoint) != 0)
                    throw new IOException("Isolated directory contains a link or junction: " + entry);
                if ((attrs & (uint)FileAttributes.Directory) != 0)
                {
                    AssertSafeDirectoryTree(entry);
                    continue;
                }
                using (SafeFileHandle handle = CreateFile(entry, 0, ShareReadWriteDelete, IntPtr.Zero, OpenExisting,
                    OpenReparsePoint, IntPtr.Zero))
                {
                    if (handle.IsInvalid)
                        throw new Win32Exception(Marshal.GetLastWin32Error());
                    ByHandleFileInformation info;
                    if (!GetFileInformationByHandle(handle, out info))
                        throw new Win32Exception(Marshal.GetLastWin32Error());
                    if ((info.FileAttributes & (uint)FileAttributes.ReparsePoint) != 0)
                        throw new IOException("Isolated file is a reparse point: " + entry);
                    if (info.NumberOfLinks > 1)
                        throw new IOException("Isolated file has multiple hard links: " + entry);
                }
            }
        }

        public static string NormalizeDir(string path)
        {
            return path.Replace('/', '\\').TrimEnd('\\');
        }

        private static string ResolveFinalPathTopDown(string path, uint flags)
        {
            if (string.IsNullOrWhiteSpace(path))
                throw new ArgumentException("Path must not be empty.", "path");
            if (path.StartsWith(@"\\", StringComparison.Ordinal) || path.StartsWith("//", StringComparison.Ordinal))
                throw new IOException("UNC paths are not supported for harness isolation: " + path);
            string full = NormalizeDir(Path.GetFullPath(path));
            if (full.Length < 2 || !char.IsLetter(full[0]) || full[1] != ':'
                || (full.Length > 2 && full[2] != '\\'))
                throw new IOException("Expected a local drive absolute path, got: " + full);

            string root = full.Substring(0, 2) + "\\";
            if (GetDriveType(root) == DriveRemote)
                throw new IOException("Network drive paths are not supported for harness isolation: " + full);
            uint rootAttrs = GetFileAttributes(root);
            if (rootAttrs == InvalidFileAttributes)
                throw new Win32Exception(Marshal.GetLastWin32Error());
            if ((rootAttrs & (uint)FileAttributes.ReparsePoint) != 0)
                throw new IOException("Drive root traverses a reparse point: " + root);

            string deepestExisting = root;
            var tail = new List<string>();
            if (full.Length > 3)
            {
                string[] segments = full.Substring(3).Split('\\');
                string cursor = full.Substring(0, 2);
                bool missing = false;
                foreach (string segment in segments)
                {
                    if (missing)
                    {
                        tail.Add(segment);
                        continue;
                    }
                    cursor = cursor + "\\" + segment;
                    uint attrs = GetFileAttributes(cursor);
                    if (attrs == InvalidFileAttributes)
                    {
                        int error = Marshal.GetLastWin32Error();
                        if (error == ErrorFileNotFound || error == ErrorPathNotFound)
                        {
                            missing = true;
                            tail.Add(segment);
                            continue;
                        }
                        throw new Win32Exception(error);
                    }
                    if ((attrs & (uint)FileAttributes.ReparsePoint) != 0)
                        throw new IOException("A game or deployment path traverses a reparse point: " + cursor);
                    deepestExisting = cursor;
                }
            }

            string resolvedBase;
            using (SafeFileHandle handle = CreateFile(deepestExisting, 0, ShareReadWriteDelete, IntPtr.Zero, OpenExisting,
                BackupSemantics | OpenReparsePoint, IntPtr.Zero))
            {
                if (handle.IsInvalid)
                    throw new Win32Exception(Marshal.GetLastWin32Error());
                var buffer = new StringBuilder(1024);
                uint length = GetFinalPathNameByHandle(handle, buffer, (uint)buffer.Capacity, flags);
                if (length == 0)
                    throw new Win32Exception(Marshal.GetLastWin32Error());
                if (length >= buffer.Capacity)
                {
                    buffer = new StringBuilder((int)length + 1);
                    length = GetFinalPathNameByHandle(handle, buffer, (uint)buffer.Capacity, flags);
                    if (length == 0 || length >= buffer.Capacity)
                        throw new Win32Exception(Marshal.GetLastWin32Error());
                }
                resolvedBase = buffer.ToString();
            }

            if (flags == VolumeNameDos)
            {
                if (resolvedBase.StartsWith(@"\\?\UNC\", StringComparison.OrdinalIgnoreCase))
                    throw new IOException("UNC paths are not supported for harness isolation: " + resolvedBase);
                if (resolvedBase.StartsWith(@"\\?\", StringComparison.Ordinal))
                    resolvedBase = resolvedBase.Substring(4);
                if (resolvedBase.Length < 2 || !char.IsLetter(resolvedBase[0]) || resolvedBase[1] != ':'
                    || (resolvedBase.Length > 2 && resolvedBase[2] != '\\'))
                    throw new IOException("Expected a local drive absolute path, got: " + resolvedBase);
            }
            else if (flags == VolumeNameNt && resolvedBase.StartsWith(@"\Device\Mup\", StringComparison.OrdinalIgnoreCase))
            {
                throw new IOException("Network/UNC NT paths are not supported for harness isolation: " + resolvedBase);
            }

            resolvedBase = NormalizeDir(resolvedBase);
            foreach (string segment in tail)
                resolvedBase = resolvedBase + "\\" + segment;
            return resolvedBase;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct ByHandleFileInformation
        {
            public uint FileAttributes;
            public uint CreationTimeLow;
            public uint CreationTimeHigh;
            public uint LastAccessTimeLow;
            public uint LastAccessTimeHigh;
            public uint LastWriteTimeLow;
            public uint LastWriteTimeHigh;
            public uint VolumeSerialNumber;
            public uint FileSizeHigh;
            public uint FileSizeLow;
            public uint NumberOfLinks;
            public uint FileIndexHigh;
            public uint FileIndexLow;
        }

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern uint GetFileAttributes(string fileName);

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
        private static extern uint GetDriveType(string rootPathName);

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern SafeFileHandle CreateFile(string fileName, uint access, uint shareMode,
            IntPtr security, uint disposition, uint flags, IntPtr template);

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern bool GetFileInformationByHandle(SafeFileHandle file, out ByHandleFileInformation info);

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern uint GetFinalPathNameByHandle(SafeFileHandle file, StringBuilder filePath,
            uint filePathSize, uint flags);
    }
}
