using System.Runtime.InteropServices;
using System.Runtime.Versioning;
using static Goggles3.Core.MediaFoundation;

namespace Goggles3.Core;

[SupportedOSPlatform("windows")]
internal static class CaptureSource
{
    private const int FirstVideo = -4, AllStreams = -2;
    private const int ReaderError = 1, EndOfStream = 2, CurrentTypeChanged = 0x20;

    // Discovery fetches device metadata only, without turning any camera on.
    internal static CaptureDevice[] Enumerate()
    {
        using var platform = new Platform();
        MFCreateAttributes(out var attributes, 1);
        try
        {
            attributes.SetGuid(SourceType, VideoCapture);
            MFEnumDeviceSources(attributes, out var pointers, out int count);
            try
            {
                var devices = new List<(string, string)>();
                for (int i = 0; i < count; i++)
                {
                    var item = Marshal.GetObjectForIUnknown(Marshal.ReadIntPtr(pointers, i * IntPtr.Size));
                    try
                    {
                        var properties = (IMFAttributes)item;
                        devices.Add((Text(properties, SymbolicLink), Text(properties, FriendlyName)));
                    }
                    catch (COMException) { /* A device may disappear during enumeration. */ }
                    finally { Marshal.ReleaseComObject(item); }
                }
                return CaptureDevice.Describe(devices);
            }
            finally
            {
                for (int i = 0; i < count; i++) Marshal.Release(Marshal.ReadIntPtr(pointers, i * IntPtr.Size));
                Marshal.FreeCoTaskMem(pointers);
            }
        }
        finally { Marshal.ReleaseComObject(attributes); }
    }

    private static string Text(IMFAttributes properties, Guid key)
    {
        properties.GetAllocatedString(key, out nint pointer, out int length);
        try { return Marshal.PtrToStringUni(pointer, length); }
        finally { Marshal.FreeCoTaskMem(pointer); }
    }

    // One source, reader and MTA worker per selected input. No frame queue
    // is shared between cameras, including cameras with identical names.
    internal static void Run(string id, Action<VideoFrame> deliver, CancellationToken token)
    {
        token.ThrowIfCancellationRequested();
        using var platform = new Platform();
        MFCreateAttributes(out var attributes, 2);
        IMFMediaSource source;
        try
        {
            attributes.SetGuid(SourceType, VideoCapture);
            attributes.SetString(SymbolicLink, id[CaptureDevice.Prefix.Length..]);
            MFCreateDeviceSource(attributes, out source);
        }
        finally { Marshal.ReleaseComObject(attributes); }

        try
        {
            token.ThrowIfCancellationRequested();
            MFCreateAttributes(out var options, 2);
            IMFSourceReader reader;
            try
            {
                options.SetUInt32(AdvancedProcessing, 1);
                options.SetUInt32(LowLatency, 1);
                MFCreateSourceReaderFromMediaSource(source, options, out reader);
            }
            finally { Marshal.ReleaseComObject(options); }
            try
            {
                // A disconnected or silent card may be blocking ReadSample.
                using var registration = token.Register(() => source.Shutdown());
                token.ThrowIfCancellationRequested();
                reader.SetStreamSelection(AllStreams, false);
                reader.SetStreamSelection(FirstVideo, true);
                var frame = Configure(reader, token);
                var pool = new VideoFramePool();
                while (!token.IsCancellationRequested)
                {
                    reader.ReadSample(FirstVideo, 0, out _, out int flags, out _, out var sample);
                    try
                    {
                        if (token.IsCancellationRequested) return;
                        if ((flags & (ReaderError | EndOfStream)) != 0)
                            throw new IOException("USB video capture stopped.");
                        if ((flags & CurrentTypeChanged) != 0) frame = CurrentFrame(reader);
                        if (sample != null)
                        {
                            using var output = pool.Rent();
                            ReadFrame(sample, frame, output.Pixels);
                            deliver(output);
                        }
                    }
                    finally { if (sample != null) Marshal.ReleaseComObject(sample); }
                }
            }
            finally { Marshal.ReleaseComObject(reader); }
        }
        finally
        {
            source.Shutdown();
            Marshal.ReleaseComObject(source);
        }
    }

    private static (int High, int Low) Pair(IMFAttributes attributes, Guid key)
        => attributes.GetUInt64(key, out long value) >= 0 ? ((int)(value >> 32), (int)value) : default;

    private static CaptureFrame Configure(IMFSourceReader reader, CancellationToken token)
    {
        var formats = new List<(int Index, int Width, int Height, double Fps, bool Compressed)>();
        for (int i = 0; i < 1024; i++)
        {
            token.ThrowIfCancellationRequested();
            int hr = reader.GetNativeMediaType(FirstVideo, i, out var type);
            if (hr == unchecked((int)0xc00d36b9)) break; // MF_E_NO_MORE_TYPES
            Marshal.ThrowExceptionForHR(hr);
            try
            {
                var attributes = (IMFAttributes)type;
                var (width, height) = Pair(attributes, FrameSize);
                var (rate, scale) = Pair(attributes, FrameRate);
                if (width <= 0 || height <= 0 || width > 8192 || height > 4320) continue;
                attributes.GetGuid(Subtype, out Guid subtype);
                formats.Add((i, width, height, scale > 0 ? (double)rate / scale : 0, subtype == Mjpeg));
            }
            finally { Marshal.ReleaseComObject(type); }
        }

        // Prefer live frame rates, then the best resolution up to 1080p.
        // MJPEG avoids saturating a shared USB bus with uncompressed YUV.
        foreach (var mode in formats.OrderByDescending(f => f.Fps >= 24)
            .ThenByDescending(f => f.Width <= 1920 && f.Height <= 1080)
            .ThenByDescending(f => f.Width >= 1280 && f.Height >= 720)
            .ThenByDescending(f => Math.Min(60, f.Fps))
            .ThenBy(f => f.Fps > 61)
            .ThenByDescending(f => f.Width * f.Height)
            .ThenByDescending(f => f.Compressed))
        {
            token.ThrowIfCancellationRequested();
            try
            {
                Marshal.ThrowExceptionForHR(reader.GetNativeMediaType(FirstVideo, mode.Index, out var native));
                try { reader.SetCurrentMediaType(FirstVideo, 0, native); }
                finally { Marshal.ReleaseComObject(native); }
                MFCreateMediaType(out var output);
                try
                {
                    var attributes = (IMFAttributes)output;
                    attributes.SetGuid(MajorType, Video);
                    attributes.SetGuid(Subtype, Rgb32);
                    attributes.SetUInt64(FrameSize, ((long)mode.Width << 32) | (uint)mode.Height);
                    attributes.SetUInt32(Interlace, 2);
                    reader.SetCurrentMediaType(FirstVideo, 0, output);
                    return CurrentFrame(reader);
                }
                finally { Marshal.ReleaseComObject(output); }
            }
            catch (Exception e) when (e is COMException or ArgumentException or NotSupportedException)
            {
                // Some drivers advertise formats without a usable converter.
            }
        }
        throw new NotSupportedException("No compatible USB video mode was found.");
    }

    private static CaptureFrame CurrentFrame(IMFSourceReader reader)
    {
        reader.GetCurrentMediaType(FirstVideo, out var type);
        try
        {
            var attributes = (IMFAttributes)type;
            attributes.GetGuid(Subtype, out Guid format);
            if (format != Rgb32) throw new NotSupportedException("Expected RGB32.");
            var (width, height) = Pair(attributes, FrameSize);
            var (horizontal, vertical) = Pair(attributes, PixelAspectRatio);
            int stride = attributes.GetUInt32(DefaultStride, out int pitch) >= 0 ? pitch : 0;
            return new CaptureFrame(width, height, stride, horizontal, vertical);
        }
        finally { Marshal.ReleaseComObject(type); }
    }

    private static void ReadFrame(IMFSample sample, CaptureFrame frame, byte[] pixels)
    {
        sample.ConvertToContiguousBuffer(out var buffer);
        try
        {
            if (buffer is IMF2DBuffer2 twoDimensional)
            {
                twoDimensional.Lock2DSize(1, out var first, out int pitch, out var start, out int size);
                try { frame.Copy(start, size, first - start, pitch, pixels); return; }
                finally { twoDimensional.Unlock2D(); }
            }
            buffer.Lock(out var address, out _, out int length);
            try { frame.CopyPacked(address, length, pixels); }
            finally { buffer.Unlock(); }
        }
        finally { Marshal.ReleaseComObject(buffer); }
    }

    private sealed class Platform : IDisposable
    {
        public Platform()
        {
            CoInitializeEx(0, 0);
            try { MFStartup(0x00020070, 0); }
            catch { CoUninitialize(); throw; }
        }

        public void Dispose()
        {
            try { MFShutdown(); }
            finally { CoUninitialize(); }
        }
    }
}
