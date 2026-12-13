using System.Diagnostics;
using System.Runtime.InteropServices;
using Goggles3.Core;

namespace Goggles3.Multi;

public sealed record RecordingBenchmark(int Channels, TimeSpan Elapsed, RecordingProfile Profile)
{
    public double FpsPerChannel => 60 / Math.Max(Elapsed.TotalSeconds, .001);
    public bool MeetsTarget => FpsPerChannel >= 60;
    public RecordingQuality Recommended => MeetsTarget ? Profile.Quality :
        Profile.Quality == RecordingQuality.High && FpsPerChannel >= 45 ? RecordingQuality.Standard : RecordingQuality.Compact;

    public static Task<RecordingBenchmark> RunAsync(int channels, RecordingProfile profile) =>
        MeasureAsync(channels, profile, (path, selected) => OperatingSystem.IsWindows()
            ? new MediaFoundationSink(path, 60, selected)
            : throw new PlatformNotSupportedException());

    internal static async Task<RecordingBenchmark> MeasureAsync(int channels, RecordingProfile profile,
        Func<string, RecordingProfile, IVideoSink> create)
    {
        if (channels is < 1 or > 4) throw new ArgumentOutOfRangeException(nameof(channels));
        var settings = profile with { SegmentMinutes = 0 };
        var frames = await Task.Run(() => Enumerable.Range(0, 4).Select(Pattern).ToArray()).ConfigureAwait(false);
        var directory = Directory.CreateTempSubdirectory("fpv-studio-benchmark-");
        try
        {
            // Use one MTA thread per encoder. Include startup, NV12 conversion,
            // MP4 finalization and disk I/O. There is no USB or decoder involved.
            var watch = Stopwatch.StartNew();
            var jobs = Enumerable.Range(0, channels).Select(channel => Task.Factory.StartNew(() =>
            {
                string path = Path.Combine(directory.FullName, $"{channel}.mp4");
                using var sink = create(path, settings);
                for (int i = 0; i < 60; i++)
                {
                    long start = i * TimeSpan.TicksPerSecond / 60;
                    long end = (i + 1) * TimeSpan.TicksPerSecond / 60;
                    sink.Write(frames[(i + channel) % frames.Length], start, end - start);
                }
                sink.Finish();
            }, CancellationToken.None, TaskCreationOptions.LongRunning, TaskScheduler.Default));
            await Task.WhenAll(jobs).ConfigureAwait(false);
            return new(channels, watch.Elapsed, settings);
        }
        finally { directory.Delete(recursive: true); }
    }

    private static byte[] Pattern(int phase)
    {
        var pixels = GC.AllocateUninitializedArray<byte>(FfmpegVideoSession.FrameSize);
        var image = MemoryMarshal.Cast<byte, uint>(pixels.AsSpan());
        for (int y = 0; y < FfmpegVideoSession.Height; y++)
            for (int x = 0; x < FfmpegVideoSession.Width; x++)
            {
                int offset = x + phase * 25;
                uint red = (uint)((offset + y) & 255), green = (uint)((offset ^ y) & 255), blue = (uint)((y * 2) & 255);
                image[y * FfmpegVideoSession.Width + x] = 0xff000000u | (red << 16) | (green << 8) | blue;
            }
        return pixels;
    }
}
