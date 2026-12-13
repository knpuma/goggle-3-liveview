using System.Diagnostics;
using Goggles3.Core;
using Xunit;

public sealed class ReplayTests : IDisposable
{
    private readonly DirectoryInfo folder = Directory.CreateTempSubdirectory("fpv-replay-");
    private string Original => Path.Combine(folder.FullName, "Pilot.mp4");
    private string Second => Path.Combine(folder.FullName, "Pilot-part-002.mp4");
    public void Dispose() => folder.Delete(true);

    private static readonly byte[] Headers = [0,0,1,0x67,0x42, 0,0,0,1,0x68,0x21];
    private static readonly byte[] Pictures = [0,0,1,0x65,0x80, 0,0,1,0x65,0x40, 0,0,1,0x41,0x80, 0,0,1,0x41,0x80];

    [Fact]
    public void SplitStartCodesPreserveKeyframeSlicesAndHeadersAcrossEviction()
    {
        var replay = new InstantReplay();
        foreach (byte value in Headers.Concat(Pictures)) replay.Append([value], 0);
        var first = replay.Snapshot(0);
        Assert.Equal([0x67,0x68,0x65,0x65], first.Select(chunk => (int)chunk[4]));
        long future = Stopwatch.Frequency * 31;
        Assert.Throws<InvalidOperationException>(() => replay.Snapshot(future));
        replay.Append(Pictures, future);
        Assert.Equal(first.SelectMany(x => x), replay.Snapshot(future).SelectMany(x => x));
        Assert.False(new FfmpegVideoSession("ffmpeg").ReplayEnabled);
    }

    [Fact]
    public void ByteLimitAndBrokenVideoNeverExportOrphanedFrames()
    {
        var replay = new InstantReplay(16);
        replay.Append(Headers);
        replay.Append(Pictures);
        Assert.Throws<InvalidOperationException>(() => replay.Snapshot());
        var incomplete = new InstantReplay();
        incomplete.Append(Pictures);
        incomplete.Append(new byte[3 * 1024 * 1024]);
        Assert.Throws<InvalidOperationException>(() => incomplete.Snapshot());
    }

    [Theory]
    [InlineData(0, 1)]
    [InlineData(5, 2)]
    [InlineData(10, 2)]
    public async Task SegmentsRestartAtZeroAndAreFinalizedIndependently(int minutes, int expected)
    {
        var sinks = new List<SegmentSink>();
        RecordingResult? saved = null;
        var recorder = new Mp4Recorder(Original, 30, new(RecordingCodec.Avc, RecordingQuality.Standard, minutes), r => saved = r,
            (temp, _, _) =>
            {
                if (sinks.Count != 0) Assert.True(File.Exists(Original));
                var sink = new SegmentSink(temp);
                sinks.Add(sink);
                return sink;
            });
        long boundary = Stopwatch.Frequency * 60 * Math.Max(1, minutes);
        foreach (long time in new[] { 0L, Stopwatch.Frequency, boundary, boundary + Stopwatch.Frequency }) recorder.Append([1], time);
        await recorder.FinishAsync();
        Assert.NotNull(saved);
        Assert.Null(saved.Error);
        Assert.Equal(expected, saved.Segments);
        Assert.Equal(expected, sinks.Count);
        Assert.Equal(4, saved.Frames);
        foreach (var sink in sinks) Assert.Equal(0, sink.Times[0]);
        Assert.True(File.Exists(Original));
        Assert.Equal(expected == 2, File.Exists(Second));
    }

    [Fact]
    public async Task FailureOpeningSecondSegmentPreservesFirst()
    {
        int count = 0;
        RecordingResult? saved = null;
        var recorder = new Mp4Recorder(Original, 60, new(RecordingCodec.Hevc, RecordingQuality.Standard, 5), r => saved = r,
            (temp, _, _) => ++count == 1 ? new SegmentSink(temp) : throw new IOException("disk full"));
        recorder.Append([1], 0);
        recorder.Append([2], Stopwatch.Frequency * 300);
        await recorder.FinishAsync();
        Assert.NotNull(saved);
        Assert.Equal("disk full", saved.Error);
        Assert.Equal(1, saved.Segments);
        Assert.Equal("ok", await File.ReadAllTextAsync(Original));
        Assert.False(File.Exists(Second));
    }

    private sealed class SegmentSink(string path) : IVideoSink
    {
        internal readonly List<long> Times = [];
        public void Write(byte[] pixels, long timestamp, long duration) => Times.Add(timestamp);
        public void Finish() => File.WriteAllText(path, "ok");
        public void Dispose() { }
    }
}
