using System.Diagnostics;
using System.Runtime.InteropServices;
using Goggles3.Core;
using Xunit;

public sealed class RecordingTests : IDisposable
{
    private readonly DirectoryInfo folder = Directory.CreateTempSubdirectory("fpv-recording-");
    private string PathToFile => Path.Combine(folder.FullName, "Vídeo 1.mp4");
    public void Dispose() => folder.Delete(true);

    [Fact]
    public void ProfilesMatchStudioBitrates()
    {
        Assert.Equal(12, default(RecordingProfile).Mbps);
        RecordingQuality[] ordered = [RecordingQuality.Compact, RecordingQuality.Standard, RecordingQuality.High];
        Assert.Equal([6, 12, 24], ordered.Select(q => new RecordingProfile(RecordingCodec.Avc, q).Mbps));
        Assert.Equal([4, 8, 16], ordered.Select(q => new RecordingProfile(RecordingCodec.Hevc, q).Mbps));
    }

    [Fact]
    public void LowLatencyUsesSliceThreadingOnDecoderOnly()
    {
        var normal = FfmpegVideoSession.DecoderArguments(false);
        var fast = FfmpegVideoSession.DecoderArguments(true);
        Assert.DoesNotContain("-thread_type", normal);
        int index = Array.IndexOf(fast, "-thread_type");
        Assert.InRange(index, 0, Array.IndexOf(fast, "-i") - 2);
        Assert.Equal("slice", fast[index + 1]);
        Assert.Contains("h264", fast);
        Assert.Contains("bgra", fast);
    }

    [Fact]
    public void Nv12PreservesColorsOrientationAndChromaOrder()
    {
        const uint red = 0xffff0000, green = 0xff00ff00, white = 0xffffffff, blue = 0xff0000ff;
        uint[] input = [red,red,green,green, red,red,green,green, white,white,blue,blue, white,white,blue,blue];
        byte[] output = new byte[24];
        Nv12.Convert(MemoryMarshal.AsBytes(input.AsSpan()), output, 4, 4);
        byte[] expected = [63,63,173,173, 63,63,173,173, 235,235,32,32, 235,235,32,32, 102,240,42,26, 128,128,240,118];
        Assert.Equal(expected, output);
        uint[] mixed = [red, green, blue, 0];
        Nv12.Convert(MemoryMarshal.AsBytes(mixed.AsSpan()), output.AsSpan(0, 6), 2, 2);
        Assert.Equal(128, output[4]);
        Assert.Equal(128, output[5]);
        Assert.Throws<ArgumentException>(() => Nv12.Convert(new byte[8], output, 1, 2));
        Assert.Throws<ArgumentException>(() => Nv12.Convert(new byte[8], output, 2, 2));
    }

    [Fact]
    public async Task ArrivalTimesStayMonotonicAcrossGapsAndRepeatedStop()
    {
        RecordingResult? saved = null;
        var sink = new TestSink();
        var recorder = new Mp4Recorder(PathToFile, 30, default, r => saved = r, (temp, _, _) =>
        {
            File.WriteAllText(temp, "OK");
            return sink;
        });
        recorder.Append([1], 42);
        recorder.Append([2], 42);
        recorder.Append([3], 42 + Stopwatch.Frequency);
        recorder.Append([4], 42 + Stopwatch.Frequency * 2);
        var firstStop = recorder.FinishAsync();
        await recorder.FinishAsync();
        Assert.True(firstStop.IsCompletedSuccessfully);
        Assert.NotNull(saved);
        Assert.Null(saved.Error);
        Assert.Equal(4, saved.Frames);
        Assert.Equal(0, saved.Dropped);
        Assert.Equal([0L, 1L, 10_000_000L, 20_000_000L], sink.Times);
        Assert.Equal([1L, 9_999_999L, 10_000_000L, 333_333L], sink.Durations);
        Assert.True(sink.Finalized);
        Assert.True(sink.Disposed);
        Assert.Equal("OK", await File.ReadAllTextAsync(PathToFile));
    }

    [Fact]
    public async Task SlowEncoderDropsFramesInsteadOfBlockingPreview()
    {
        RecordingResult? saved = null;
        using var release = new ManualResetEventSlim();
        var recorder = new Mp4Recorder(PathToFile, 60, default, r => saved = r, (temp, _, _) =>
        {
            if (!release.Wait(TimeSpan.FromSeconds(5))) throw new TimeoutException();
            File.WriteAllText(temp, "OK");
            return new TestSink();
        });
        for (int i = 0; i < 10; i++) recorder.Append([1]);
        release.Set();
        await recorder.FinishAsync();
        Assert.NotNull(saved);
        Assert.Null(saved.Error);
        Assert.Equal(4, saved.Frames);
        Assert.Equal(6, saved.Dropped);
    }

    [Fact]
    public async Task MissingCodecNotifiesWithoutWaitingForStopAndNeverSubstitutes()
    {
        var failed = new TaskCompletionSource<RecordingResult>(TaskCreationOptions.RunContinuationsAsynchronously);
        var profile = new RecordingProfile(RecordingCodec.Hevc, RecordingQuality.High);
        var recorder = new Mp4Recorder(PathToFile, 60, profile, r => failed.SetResult(r), (path, _, selected) =>
        {
            Assert.Equal(profile, selected);
            File.WriteAllText(path, "partial");
            throw new COMException("Codec unavailable");
        });
        var result = await failed.Task.WaitAsync(TimeSpan.FromSeconds(5));
        Assert.Contains("HEVC", result.Error);
        Assert.Contains("H.264", result.ErrorSpanish);
        Assert.Equal(0, result.Frames);
        await recorder.FinishAsync();
        Assert.Empty(folder.EnumerateFiles());
    }

    [Fact]
    public async Task FinalizationFailureLeavesNoBrokenFile()
    {
        RecordingResult? saved = null;
        var sink = new TestSink { FailFinish = true };
        var recorder = new Mp4Recorder(PathToFile, 60, default, r => saved = r, (path, _, _) =>
        {
            File.WriteAllText(path, "partial");
            return sink;
        });
        recorder.Append([1]);
        await recorder.FinishAsync();
        Assert.Contains("disk", saved?.Error);
        Assert.True(sink.Disposed);
        Assert.Empty(folder.EnumerateFiles());
    }

    [Fact]
    public async Task NoFramesAndExistingDestinationsAreHandledSafely()
    {
        RecordingResult? saved = null;
        var recorder = new Mp4Recorder(PathToFile, 60, default, r => saved = r, (_, _, _) => new TestSink());
        await recorder.FinishAsync();
        Assert.Contains("frames", saved?.Error);
        Assert.Empty(folder.EnumerateFiles());
        await File.WriteAllTextAsync(PathToFile, "Original");
        recorder = new Mp4Recorder(PathToFile, 60, default, r => saved = r, (_, _, _) => new TestSink());
        recorder.Append([1]);
        await recorder.FinishAsync();
        Assert.Contains("already exists", saved?.Error);
        Assert.Equal("Original", await File.ReadAllTextAsync(PathToFile));
    }

    private sealed class TestSink : IVideoSink
    {
        internal readonly List<long> Times = [], Durations = [];
        internal bool Finalized, Disposed, FailFinish;
        public void Write(byte[] pixels, long timestamp, long duration)
        {
            Times.Add(timestamp);
            Durations.Add(duration);
        }
        public void Finish()
        {
            if (FailFinish) throw new IOException("disk full");
            Finalized = true;
        }
        public void Dispose() => Disposed = true;
    }

    private sealed class WindowsMediaFactAttribute : FactAttribute
    {
        public WindowsMediaFactAttribute(bool hevc = false)
        {
            if (!OperatingSystem.IsWindows()) Skip = "Media Foundation requires Windows.";
            else if (hevc && Environment.GetEnvironmentVariable("FPV_TEST_HEVC") != "1")
                Skip = "Set FPV_TEST_HEVC=1 on Windows with an HEVC encoder.";
        }
    }

    [WindowsMediaFact]
    public Task WindowsMediaFoundationWritesAvc() => WriteNative(RecordingCodec.Avc, "avcC");

    [WindowsMediaFact(hevc: true)]
    public Task WindowsMediaFoundationWritesHevc() => WriteNative(RecordingCodec.Hevc, "hvcC");

    private async Task WriteNative(RecordingCodec codec, string atom)
    {
        RecordingResult? saved = null;
        var recorder = new Mp4Recorder(PathToFile, 60, new(codec, RecordingQuality.Standard), r => saved = r);
        var frame = new byte[FfmpegVideoSession.FrameSize];
        MemoryMarshal.Cast<byte, uint>(frame.AsSpan()).Fill(0xffff0000);
        for (int i = 0; i < 4; i++) recorder.Append(frame, i * Stopwatch.Frequency / 60);
        await recorder.FinishAsync().WaitAsync(TimeSpan.FromSeconds(60));
        Assert.NotNull(saved);
        Assert.Null(saved.Error);
        Assert.Equal(4, saved.Frames);
        var bytes = await File.ReadAllBytesAsync(PathToFile);
        Assert.True(bytes.AsSpan().IndexOf("moov"u8) >= 0);
        Assert.True(bytes.AsSpan().IndexOf("mdat"u8) >= 0);
        Assert.True(bytes.AsSpan().IndexOf(System.Text.Encoding.ASCII.GetBytes(atom)) >= 0);
    }
}
