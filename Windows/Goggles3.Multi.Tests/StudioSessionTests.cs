using System.Diagnostics;
using System.Text.Json;
using Goggles3.Core;
using Goggles3.Multi;
using Xunit;

public sealed class StudioSessionTests
{
    private static readonly long Second = Stopwatch.Frequency;

    [Fact]
    public void InterruptionIsCountedOnceEvenIfDisconnectedBeforeRecovery()
    {
        var stats = new VideoStatistics();
        Assert.False(stats.Read(9 * Second).Frozen);
        stats.Frame(10 * Second);
        Assert.False(stats.Read(13 * Second - 1).Frozen);
        Assert.True(stats.Read(13 * Second).Frozen);
        Assert.True(stats.Read(16 * Second).Frozen);
        stats.Stop(17 * Second, true);
        stats.Frame(18 * Second);
        var summary = stats.Read(100 * Second);
        Assert.False(summary.Frozen);
        Assert.Equal(1, summary.Interruptions);
        Assert.Equal(1, summary.Frames);
    }

    [Fact]
    public void CountsGapsBetweenUiTicksAndFreezesFinalFpsOnStop()
    {
        var stats = new VideoStatistics();
        for (int i = 0; i <= 30; i++) stats.Frame(i * Second / 30);
        Assert.Equal(30, stats.Read(Second).Fps);
        stats.Frame(4 * Second);
        stats.Stop(5 * Second, false);
        var summary = stats.Read(20 * Second);
        Assert.Equal(1, summary.Interruptions);
        Assert.Equal(31 / 5.0, summary.Fps);
        Assert.Equal(4 * Second, summary.Last);
    }

    [Fact]
    public void SuddenUsbRemovalAfterVideoCountsAsAnInterruption()
    {
        var stats = new VideoStatistics();
        stats.Frame(0);
        stats.Stop(Second, true);
        Assert.Equal(1, stats.Read(Second).Interruptions);
    }

    [Fact]
    public void BudgetUsesActualProfilesDuringMixedRecordingAndNextProfileWhenIdle()
    {
        var compact = new RecordingProfile(RecordingCodec.Hevc, RecordingQuality.Compact);
        RecordingProfile[] active = [default, compact, compact];
        const long available = 1_500_000_000;
        Assert.Equal(new RecordingBudget(20, 3, 10), RecordingBudget.Estimate(available, default, active));
        Assert.Equal(new RecordingBudget(4, 0, 50), RecordingBudget.Estimate(available, compact, []));
        Assert.Equal(0, RecordingBudget.Estimate(0, default, active).Minutes);
    }

    [Fact]
    public void PilotNamesColorsAndPositionsRoundTripWithoutUsbAssignments()
    {
        var pilots = Enumerable.Range(0, 4).Select(i => new Pilot($"Piloto {i}", i, 3 - i)).ToArray();
        var saved = JsonSerializer.Serialize(new PilotLayout("Final A", pilots));
        var loaded = JsonSerializer.Deserialize<PilotLayout>(saved);
        Assert.True(PilotLayout.Valid(loaded));
        Assert.Equal(pilots, loaded!.Pilots);
        loaded.Pilots[1] = pilots[1] with { Position = 3 };
        Assert.False(PilotLayout.Valid(loaded));
        loaded.Pilots[1] = pilots[1] with { Color = -1 };
        Assert.False(PilotLayout.Valid(loaded));
        loaded.Pilots[1] = pilots[1] with { Name = "\t" };
        Assert.False(PilotLayout.Valid(loaded));
        Assert.False(PilotLayout.Valid(new PilotLayout("A", [])));
    }
}

public sealed class RaceAndBenchmarkTests
{
    [Fact]
    public void ManualMarkersRequireTwoPressesAndNeverShareAnIntervalBetweenPilotsOrHeats()
    {
        long second = Stopwatch.Frequency;
        var a = new LapClock(); var b = new LapClock();
        Assert.Null(a.Mark(second));
        Assert.Null(b.Mark(2 * second));
        Assert.Equal(TimeSpan.FromSeconds(4), a.Mark(5 * second));
        Assert.Equal(TimeSpan.FromSeconds(1), a.Mark(6 * second));
        Assert.Equal(TimeSpan.FromSeconds(5), b.Mark(7 * second));
        a.NextHeat();
        Assert.Equal(0, a.LapCount);
        Assert.Null(a.Running(8 * second));
        Assert.Null(a.Mark(10 * second));
        Assert.Equal(TimeSpan.FromSeconds(2), a.Mark(12 * second));
        Assert.Equal([1, 1, 2], a.Laps.Select(l => l.Heat));
        Assert.Equal(1, b.LapCount);
    }

    private sealed class TestSink(string path) : IVideoSink
    {
        private long ticks;
        private int count;
        public void Write(byte[] frame, long timestamp, long duration)
        {
            Assert.Equal(1920 * 1080 * 4, frame.Length);
            Assert.Equal(ticks, timestamp);
            ticks += duration;
            count++;
        }
        public void Finish()
        {
            Assert.Equal(60, count);
            Assert.Equal(TimeSpan.TicksPerSecond, ticks);
            File.WriteAllText(path, "done");
        }
        public void Dispose() { }
    }

    [Fact]
    public async Task BenchmarkUsesEachEncoderForOneSecondOfMediaAndCleansUp()
    {
        RecordingProfile profile = new(RecordingCodec.Hevc, RecordingQuality.High, 5);
        var paths = new System.Collections.Concurrent.ConcurrentBag<string>();
        var result = await RecordingBenchmark.MeasureAsync(4, profile, (path, settings) =>
        {
            Assert.Equal(profile with { SegmentMinutes = 0 }, settings);
            paths.Add(path);
            return new TestSink(path);
        });
        Assert.Equal(4, result.Channels);
        Assert.Equal(4, paths.Distinct().Count());
        Assert.All(paths, path => Assert.False(File.Exists(path)));
        Assert.True(result.FpsPerChannel > 0);
        Assert.Equal(RecordingQuality.Compact, (result with { Elapsed = TimeSpan.FromSeconds(2) }).Recommended);
        Assert.Equal(RecordingQuality.High, (result with { Elapsed = TimeSpan.FromMilliseconds(800) }).Recommended);
    }

    [Fact]
    public async Task BenchmarkCleansPartialOutputWhenCodecIsUnavailable()
    {
        string? file = null;
        await Assert.ThrowsAsync<NotSupportedException>(() => RecordingBenchmark.MeasureAsync(1, default, (path, _) =>
        {
            file = path;
            File.WriteAllText(path, "partial");
            throw new NotSupportedException();
        }));
        Assert.NotNull(file);
        Assert.False(File.Exists(file));
    }
}

public sealed class MonitorLayoutTests
{
    [Fact]
    public void FeaturedViewStaysInMultiAndHasOnlyThreeOtherThumbnails()
    {
        var grid = new CameraLayout(true, 0, null);
        int[] Side(CameraLayout view) => Enumerable.Range(0, 4).Where(view.Thumbnail).ToArray();
        Assert.Null(grid.Main);
        Assert.Empty(Side(grid));
        var selected = grid.Select(2);
        Assert.True(selected.Multi);
        Assert.Equal(2, selected.Main);
        Assert.Equal([0, 1, 3], Side(selected));
        var switched = selected.Select(1);
        Assert.True(switched.Multi);
        Assert.Equal(1, switched.Main);
        Assert.Equal([0, 2, 3], Side(switched));
        Assert.Null(switched.Select(1).Main);
        Assert.Empty(Side(new CameraLayout(false, 0, null)));
    }

    [Fact]
    public void LiveViewStaysOnItsSingleSourceAndDoesNotMutateMultiOutput()
    {
        var live = new CameraLayout(false, 2, null);
        var obs = new OutputDisplay { View = OutputView.Pilot, FixedPilot = 1 };
        for (int i = 0; i < 4; i++)
        {
            Assert.False(live.Thumbnail(i));
            Assert.Equal(live, live.Select(i));
            Assert.Equal(2, live.Main);
        }
        foreach (var mode in Enum.GetValues<OutputView>())
        {
            obs.View = mode;
            Assert.Equal(2, obs.ResolveFor(live, null));
            Assert.Equal(2, obs.ResolveFor(live, 0));
        }
        obs.View = OutputView.Pilot;
        Assert.Equal(1, obs.ResolveFor(new CameraLayout(true, 0, 3), null));
    }

    [Fact]
    public void OpeningLiveViewPrefersIncomingVideoThenActiveSessionThenUsbAndPreservesTies()
    {
        SourceState[] states = [SourceState.Empty, SourceState.Connected, SourceState.Receiving, SourceState.Receiving];
        Assert.Equal(3, CameraLayout.LiveSource(3, states));
        Assert.Equal(2, CameraLayout.LiveSource(1, states));
        states[2] = states[3] = SourceState.Attached;
        Assert.Equal(1, CameraLayout.LiveSource(3, states));
        states[1] = SourceState.Empty;
        Assert.Equal(2, CameraLayout.LiveSource(0, states));
        Assert.Equal(3, CameraLayout.LiveSource(3, new SourceState[4]));
    }

    [Fact]
    public void ObsStartsWithoutTextAndNeverShowsMetadataForMissingVideo()
    {
        var obs = new OutputDisplay();
        Assert.False(obs.ShowOverlay(1, null, true));
        Assert.False(obs.ShowOverlay(2, 2, true));
        obs.ShowData = true;
        obs.PilotData[1] = false;
        Assert.False(obs.ShowOverlay(1, null, true));
        Assert.False(obs.ShowOverlay(1, 1, true));
        Assert.False(obs.ShowOverlay(0, 1, true));
        obs.PilotData[1] = true;
        Assert.True(obs.ShowOverlay(1, 1, true));
        Assert.True(obs.ShowOverlay(2, null, true));
        Assert.False(obs.ShowOverlay(2, null, false));
        Assert.False(obs.ShowOverlay(2, 2, false));
        obs.ShowData = false;
        Assert.False(obs.ShowOverlay(2, null, true));
    }

    [Fact]
    public void ObsMosaicAndSinglePilotAreIndependentUntilFollowIsSelected()
    {
        var obs = new OutputDisplay();
        Assert.Null(obs.Resolve(1));
        obs.View = OutputView.Pilot;
        obs.FixedPilot = 3;
        Assert.Equal(3, obs.Resolve(0));
        Assert.Equal(3, obs.Resolve(null));
        obs.View = OutputView.Follow;
        Assert.Equal(2, obs.Resolve(2));
        Assert.Null(obs.Resolve(null));
        obs.View = OutputView.Pilot;
        Assert.Equal(3, obs.Resolve(1));
        Assert.Throws<ArgumentOutOfRangeException>(() => obs.FixedPilot = 4);
        Assert.Equal(3, obs.FixedPilot);
    }
}
