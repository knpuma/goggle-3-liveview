using System.Runtime.InteropServices;
using System.Runtime.Versioning;
using static Goggles3.Core.MediaFoundation;

namespace Goggles3.Core;

[SupportedOSPlatform("windows")]
internal sealed class MediaFoundationSink : IVideoSink
{
    private const int Width = FfmpegVideoSession.Width, Height = FfmpegVideoSession.Height;
    private readonly byte[] converted = new byte[Width * Height * 3 / 2];
    private IMFSinkWriter? writer;
    private int stream;
    private bool started, initialized;

    internal MediaFoundationSink(string path, int fps, RecordingProfile profile)
    {
        try
        {
            CoInitializeEx(0, 0); // COINIT_MULTITHREADED
            initialized = true;
            MFStartup(0x00020070, 0);
            started = true;
            try { Configure(path, fps, profile, hardware: true); }
            catch (Exception error) when (error is COMException or ArgumentException or NotSupportedException)
            {
                // A GPU can run out of concurrent sessions during Multi.
                // Retry using the software transform for the same codec.
                ReleaseWriter();
                File.Delete(path);
                Configure(path, fps, profile, hardware: false);
            }
        }
        catch
        {
            Dispose();
            throw;
        }
    }

    private void Configure(string path, int fps, RecordingProfile profile, bool hardware)
    {
        MFCreateAttributes(out var options, 1);
        try
        {
            options.SetUInt32(EnableHardwareTransforms, hardware ? 1 : 0);
            MFCreateSinkWriterFromURL(path, 0, options, out writer);
        }
        finally { Marshal.ReleaseComObject(options); }

        MFCreateMediaType(out var output);
        try
        {
            bool hevc = profile.Codec == RecordingCodec.Hevc;
            var attributes = (IMFAttributes)output;
            SetVideoType(attributes, hevc ? Hevc : H264, fps);
            attributes.SetUInt32(AverageBitrate, profile.Mbps * 1_000_000);
            attributes.SetUInt32(VideoProfile, hevc ? 1 : 100); // HEVC Main / AVC High
            writer.AddStream(output, out stream);
        }
        finally { Marshal.ReleaseComObject(output); }

        MFCreateMediaType(out var input);
        try
        {
            var attributes = (IMFAttributes)input;
            SetVideoType(attributes, Nv12Format, fps);
            attributes.SetUInt32(DefaultStride, Width);
            writer.SetInputMediaType(stream, input, 0);
        }
        finally { Marshal.ReleaseComObject(input); }
        writer.BeginWriting();
    }

    private static void SetVideoType(IMFAttributes attributes, Guid format, int fps)
    {
        attributes.SetGuid(MajorType, Video);
        attributes.SetGuid(Subtype, format);
        attributes.SetUInt64(FrameSize, ((long)Width << 32) | Height);
        attributes.SetUInt64(FrameRate, ((long)fps << 32) | 1);
        attributes.SetUInt64(PixelAspectRatio, (1L << 32) | 1);
        attributes.SetUInt32(Interlace, 2); // Progressive
        attributes.SetUInt32(Matrix, 1); // BT.709
        attributes.SetUInt32(Primaries, 2);
        attributes.SetUInt32(TransferFunction, 5);
        attributes.SetUInt32(NominalRange, 2); // 16…235
    }

    public void Write(byte[] pixels, long timestamp, long duration)
    {
        Nv12.Convert(pixels, converted, Width, Height);
        MFCreateMemoryBuffer(converted.Length, out var buffer);
        try
        {
            buffer.Lock(out var address, out _, out _);
            try { Marshal.Copy(converted, 0, address, converted.Length); }
            finally { buffer.Unlock(); }
            buffer.SetCurrentLength(converted.Length);

            MFCreateSample(out var sample);
            try
            {
                sample.AddBuffer(buffer);
                sample.SetSampleTime(timestamp);
                sample.SetSampleDuration(duration);
                writer!.WriteSample(stream, sample);
            }
            finally { Marshal.ReleaseComObject(sample); }
        }
        finally { Marshal.ReleaseComObject(buffer); }
    }

    public void Finish() => writer!.FinalizeFile();

    private void ReleaseWriter()
    {
        if (writer == null) return;
        Marshal.ReleaseComObject(writer);
        writer = null;
    }

    public void Dispose()
    {
        try
        {
            ReleaseWriter();
            if (started) { started = false; MFShutdown(); }
        }
        finally
        {
            if (initialized) { initialized = false; CoUninitialize(); }
        }
    }
}
