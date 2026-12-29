using System.Numerics;
using System.Diagnostics;
using System.Runtime.InteropServices;
using Goggles3.Core;

namespace Goggles3.Multi;

// Independent of WPF, visibility and fullscreen. Immutable decoded frames are
// retained by reference; each render takes one consistent snapshot per tile.
public sealed class Mosaic
{
    private sealed record Sample(VideoFrame Image, long Timestamp);
    private readonly Sample?[] latest = new Sample?[4];
    private readonly long[] generations = new long[4];
    private readonly object gate = new();
    public long Reset(int slot)
    {
        lock (gate)
        {
            latest[slot]?.Image.Dispose();
            latest[slot] = null;
            return ++generations[slot];
        }
    }
    public void Update(int slot, long generation, byte[] pixels, long? timestamp = null)
    {
        using var image = new VideoFrame(pixels);
        UpdateFrame(slot, generation, image, timestamp);
    }

    public void UpdateFrame(int slot, long generation, VideoFrame image, long? timestamp = null)
    {
        if (image.Pixels.Length != FfmpegVideoSession.FrameSize) throw new ArgumentException("Expected 1920x1080 BGRA.", nameof(image));
        lock (gate)
        {
            if (generation != generations[slot]) return;
            var previous = latest[slot];
            latest[slot] = new Sample(image.Retain(), timestamp ?? Stopwatch.GetTimestamp());
            previous?.Image.Dispose();
        }
    }
    public bool HasFrames(long? now = null)
    {
        long tick = now ?? Stopwatch.GetTimestamp();
        lock (gate) return latest.Any(sample => sample != null && Fresh(sample.Timestamp, tick));
    }
    private static bool Fresh(long then, long now) => now >= then && (now - then) / (double)Stopwatch.Frequency < 3;
    public byte[] Render(long? now = null)
    {
        var pixels = GC.AllocateUninitializedArray<byte>(FfmpegVideoSession.FrameSize);
        RenderInto(pixels, now);
        return pixels;
    }

    internal int RenderInto(byte[] canvas, long? now = null, bool useNative = true)
    {
        int visible = 0;
        var snapshot = new VideoFrame?[4];
        lock (gate)
        {
            long tick = now ?? Stopwatch.GetTimestamp();
            for (int i = 0; i < snapshot.Length; i++)
                if (latest[i] is { } sample && Fresh(sample.Timestamp, tick))
                {
                    snapshot[i] = sample.Image.Retain();
                    visible++;
                }
        }
        try
        {
            Span<uint> output = MemoryMarshal.Cast<byte, uint>(canvas.AsSpan());
            for (int slot = 0; slot < snapshot.Length; slot++)
            {
                var image = snapshot[slot];
                if (useNative && image != null && StudioPixels.TryDraw(image.Pixels, canvas, slot)) continue;
                int x0 = slot % 2 * 960, y0 = slot / 2 * 540;
                var source = MemoryMarshal.Cast<byte, ulong>(image == null ? Span<byte>.Empty : image.Pixels.AsSpan());
                for (int y = 0; y < 540; y++)
                {
                    var row = output.Slice((y + y0) * 1920 + x0, 960);
                    if (image == null)
                    {
                        row.Fill(0xff000000);
                        continue;
                    }
                    // Select the first BGRA pixel of each pair, just as in the
                    // scalar 2:1 decimator. Narrow truncates the upper 32 bits.
                    var pairs = source.Slice(y * 1920, 960);
                    int x = 0;
                    if (Vector.IsHardwareAccelerated && BitConverter.IsLittleEndian)
                        for (; x <= row.Length - Vector<uint>.Count; x += Vector<uint>.Count)
                        {
                            var first = new Vector<ulong>(pairs[x..]);
                            var next = new Vector<ulong>(pairs[(x + Vector<ulong>.Count)..]);
                            Vector.Narrow(first, next).CopyTo(row[x..]);
                        }
                    for (; x < row.Length; x++)
                        row[x] = BitConverter.IsLittleEndian ? (uint)pairs[x] : (uint)(pairs[x] >> 32);
                }
            }
        }
        finally { foreach (var image in snapshot) image?.Dispose(); }
        return visible;
    }
}

public sealed class MosaicRecording : IAsyncDisposable
{
    private readonly CancellationTokenSource lifetime = new();
    private readonly Task worker;
    private readonly Mp4Recorder recorder;
    private readonly object disposeGate = new();
    private Task? shutdown;
    public MosaicRecording(Mosaic mosaic, string encoder, string path, Action<RecordingResult> finished, RecordingProfile profile = default)
    {
        recorder = new Mp4Recorder(path, 30, profile, result =>
        {
            lifetime.Cancel();
            finished(result);
        });
        worker = Task.Run(async () =>
        {
            var pool = new VideoFramePool();
            var choice = StudioPixels.Available ? new TileChoice() : null;
            using var timer = new PeriodicTimer(TimeSpan.FromSeconds(1.0 / 30));
            try
            {
                while (await timer.WaitForNextTickAsync(lifetime.Token).ConfigureAwait(false))
                {
                    using var frame = pool.Rent();
                    long start = choice?.Measuring == true ? Stopwatch.GetTimestamp() : 0;
                    int visible = mosaic.RenderInto(frame.Pixels, useNative: choice?.UseNative == true);
                    if (choice?.Measuring == true) choice.Observe(visible, Stopwatch.GetTimestamp() - start);
                    recorder.AppendFrame(frame);
                }
            }
            catch (OperationCanceledException) when (lifetime.IsCancellationRequested) { }
        });
    }
    public ValueTask DisposeAsync()
    {
        lock (disposeGate) return new ValueTask(shutdown ??= FinishAsync());
    }
    private async Task FinishAsync()
    {
        lifetime.Cancel();
        await worker.ConfigureAwait(false);
        await recorder.FinishAsync().ConfigureAwait(false);
        lifetime.Dispose();
    }
}
