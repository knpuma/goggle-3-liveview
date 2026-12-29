using System.Diagnostics;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Threading.Channels;

[assembly: InternalsVisibleTo("Goggles3.Multi.Tests")]

namespace Goggles3.Core;

public enum RecordingCodec { Avc, Hevc }
public enum RecordingQuality { Standard, Compact, High }

public readonly record struct RecordingProfile(RecordingCodec Codec, RecordingQuality Quality, int SegmentMinutes = 0)
{
    public int Mbps => (Codec, Quality) switch
    {
        (RecordingCodec.Avc, RecordingQuality.Compact) => 6,
        (RecordingCodec.Avc, RecordingQuality.Standard) => 12,
        (RecordingCodec.Avc, RecordingQuality.High) => 24,
        (RecordingCodec.Hevc, RecordingQuality.Compact) => 4,
        (RecordingCodec.Hevc, RecordingQuality.Standard) => 8,
        (RecordingCodec.Hevc, RecordingQuality.High) => 16,
        _ => throw new ArgumentOutOfRangeException(nameof(Quality))
    };
}

public sealed record RecordingResult(string Path, long Frames, long Dropped, string? Error)
{
    public string? ErrorSpanish { get; init; }
    public int Segments { get; init; }
}

internal interface IVideoSink : IDisposable
{
    void Write(byte[] pixels, long timestamp, long duration);
    void Finish();
}

// Single-consumer, bounded and non-blocking for the decoder. Each recording
// gets its own MTA thread. COM startup, writes and release stay on that thread.
internal sealed class Mp4Recorder
{
    private readonly record struct Frame(VideoFrame Image, long Captured);
    private readonly Channel<Frame> pending = Channel.CreateBounded<Frame>(new BoundedChannelOptions(4)
    { SingleReader = true, FullMode = BoundedChannelFullMode.Wait });
    private readonly Task worker;
    private long dropped;

    internal Mp4Recorder(string path, int fps, RecordingProfile profile, Action<RecordingResult> finished,
        Func<string, int, RecordingProfile, IVideoSink>? openSink = null)
    {
        ArgumentOutOfRangeException.ThrowIfNegativeOrZero(fps);
        worker = Task.Factory.StartNew(() =>
        {
            long frames = 0;
            string? error = null, spanish = null;
            long limit = profile.SegmentMinutes is 5 or 10 ? TimeSpan.FromMinutes(profile.SegmentMinutes).Ticks : long.MaxValue;
            int completed = 0;
            string temp = "", target = path;
            bool opening = true;
            IVideoSink? active = null;
            VideoFrame? previous = null;

            void OpenSegment()
            {
                opening = true;
                string folder = Path.GetDirectoryName(path)!;
                if (completed > 0) target = Path.Combine(folder, $"{Path.GetFileNameWithoutExtension(path)}-part-{completed + 1:D3}.mp4");
                if (File.Exists(target)) throw new IOException("Destination file already exists.");
                temp = Path.Combine(folder, $".{Guid.NewGuid():N}.partial.mp4");
                active = (openSink ?? OpenNative)(temp, fps, profile);
                opening = false;
            }

            void CloseSegment()
            {
                active!.Finish();
                active.Dispose();
                active = null;
                // Publish only finalized files. Later failures never remove a previous segment.
                File.Move(temp, target);
                completed++;
            }

            try
            {
                OpenSegment();
                try
                {
                    long origin = 0, timestamp = 0;
                    while (pending.Reader.WaitToReadAsync().AsTask().GetAwaiter().GetResult())
                    {
                        while (pending.Reader.TryRead(out var frame))
                        {
                            using var ready = previous;
                            previous = frame.Image;
                            if (ready == null) origin = frame.Captured;
                            else
                            {
                                // Arrival timestamps, not encode times or a fixed 60 fps.
                                long elapsed = Stopwatch.GetElapsedTime(origin, frame.Captured).Ticks;
                                long next = Math.Max(timestamp + 1, elapsed);
                                active!.Write(ready.Pixels, timestamp, Math.Min(next, limit) - timestamp);
                                frames++;
                                if (next >= limit)
                                {
                                    CloseSegment();
                                    OpenSegment();
                                    origin = frame.Captured;
                                    timestamp = 0;
                                }
                                else timestamp = next;
                            }
                        }
                    }
                    if (previous == null)
                    {
                        spanish = "No se recibieron fotogramas.";
                        throw new IOException("No video frames were received.");
                    }
                    active!.Write(previous.Pixels, timestamp, TimeSpan.TicksPerSecond / fps);
                    frames++;
                    CloseSegment();
                }
                finally { active?.Dispose(); }
            }
            catch (Exception failure)
            {
                pending.Writer.TryComplete();
                error = failure.Message;
                if (failure is DllNotFoundException or EntryPointNotFoundException)
                {
                    error = "Windows Media Foundation is unavailable. Check the Media Feature Pack.";
                    spanish = "Falta Windows Media Foundation. Comprueba el paquete de características multimedia.";
                }
                else if (opening && failure is COMException or ArgumentException or NotSupportedException)
                {
                    string code = $"(0x{failure.HResult:X8})";
                    bool hevc = profile.Codec == RecordingCodec.Hevc;
                    error = (hevc ? "Cannot start HEVC. Check the HEVC encoder or select H.264. " :
                        "Cannot start H.264. Check Windows video codecs or stop other recordings. ") + code;
                    spanish = (hevc ? "No se puede iniciar HEVC. Comprueba el codificador HEVC o elige H.264. " :
                        "No se puede iniciar H.264. Comprueba los códecs de Windows o detén otras grabaciones. ") + code;
                }
                try { if (temp.Length != 0) File.Delete(temp); }
                catch (Exception cleanup) when (cleanup is IOException or UnauthorizedAccessException) { }
            }
            finally
            {
                previous?.Dispose();
                while (pending.Reader.TryRead(out var pendingFrame)) pendingFrame.Image.Dispose();
            }
            finished(new RecordingResult(path, frames, Interlocked.Read(ref dropped), error) { ErrorSpanish = spanish, Segments = completed });
        }, CancellationToken.None, TaskCreationOptions.LongRunning, TaskScheduler.Default);
    }

    private static IVideoSink OpenNative(string path, int fps, RecordingProfile profile)
        => OperatingSystem.IsWindows() ? new MediaFoundationSink(path, fps, profile) :
            throw new PlatformNotSupportedException("Windows Media Foundation requires Windows.");

    internal void Append(byte[] pixels, long? captured = null)
    {
        using var image = new VideoFrame(pixels);
        AppendFrame(image, captured);
    }

    internal void AppendFrame(VideoFrame image, long? captured = null)
    {
        if (!pending.Writer.TryWrite(new Frame(image.Retain(), captured ?? Stopwatch.GetTimestamp())))
        {
            image.Dispose();
            Interlocked.Increment(ref dropped);
        }
    }

    internal Task FinishAsync()
    {
        pending.Writer.TryComplete();
        return worker;
    }
}
