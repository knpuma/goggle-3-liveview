using System.Diagnostics;
using Goggles3.Core;

namespace Goggles3.Multi;

// The array index is the fixed channel. A layout never stores USB identities.
public sealed record Pilot(string Name, int Color, int Position);
public sealed record PilotLayout(string Name, Pilot[] Pilots)
{
    public const int PaletteSize = 8;
    public static bool Valid(PilotLayout? layout) => layout is { Pilots.Length: 4 }
        && ValidName(layout.Name) && layout.Pilots.All(p => p is { Color: >= 0 and < PaletteSize, Position: >= 0 and < 4 }
            && ValidName(p.Name))
        && layout.Pilots.Select(p => p.Position).Distinct().Count() == 4;

    private static bool ValidName(string? name) =>
        !string.IsNullOrWhiteSpace(name) && name.Length <= 40 && !name.Any(char.IsControl);
}

public readonly record struct RecordingBudget(int Mbps, int Outputs, long Minutes)
{
    public static RecordingBudget Estimate(long bytes, RecordingProfile next, IEnumerable<RecordingProfile> active)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(bytes);
        int rate = 0, count = 0;
        foreach (var profile in active) { rate += profile.Mbps; count++; }
        if (count == 0) rate = next.Mbps;
        return new(rate, count, bytes / (7_500_000L * rate));
    }
}

// One row per connection. Decoder callbacks and the UI read a common monotonic
// clock. A long pause followed by a disconnect counts as a single interruption.
public sealed class VideoStatistics
{
    private readonly object gate = new();
    private long? first, last, ended;
    private long frames, interruptions;
    private bool inGap;

    public void Frame(long tick)
    {
        lock (gate)
        {
            if (ended != null) return;
            CheckGap(tick);
            inGap = false;
            first ??= tick;
            last = tick;
            frames++;
        }
    }

    private void CheckGap(long now)
    {
        if (last.HasValue && !inGap && Stopwatch.GetElapsedTime(last.Value, now).TotalSeconds >= 3)
        {
            inGap = true;
            interruptions++;
        }
    }

    public void Stop(long now, bool unexpected)
    {
        lock (gate)
        {
            if (ended != null) return;
            CheckGap(now);
            if (unexpected && last.HasValue && !inGap) interruptions++;
            ended = now;
        }
    }

    public readonly record struct Summary(long Frames, long Interruptions, double Fps, bool Frozen, long? Last);
    public Summary Read(long now)
    {
        lock (gate)
        {
            long until = ended ?? now;
            CheckGap(until);
            double elapsed = first.HasValue ? Stopwatch.GetElapsedTime(first.Value, until).TotalSeconds : 0;
            return new(frames, interruptions, elapsed > 0 ? (frames - 1) / elapsed : 0,
                inGap && ended == null, last);
        }
    }
}

// Called exclusively on the UI thread. A new heat discards only the unfinished
// interval, retaining completed lap times for the session report.
public sealed class LapClock
{
    private long? start;
    private readonly List<(int Heat, TimeSpan Duration)> laps = [];
    public IReadOnlyList<(int Heat, TimeSpan Duration)> Laps => laps;
    public int Heat { get; private set; } = 1;
    public int LapCount { get; private set; }
    public TimeSpan? Running(long tick) => start.HasValue ? Stopwatch.GetElapsedTime(start.Value, tick) : null;
    public TimeSpan? Mark(long tick)
    {
        TimeSpan? elapsed = Running(tick);
        if (elapsed is { } time)
        {
            laps.Add((Heat, time));
            LapCount++;
        }
        start = tick;
        return elapsed;
    }
    public void NextHeat()
    {
        start = null;
        LapCount = 0;
        Heat++;
    }
}

// Camera selection affects the operator's preview. Only the optional follow
// mode mirrors its selection. The recording mosaic always keeps all four feeds.
public readonly record struct CameraLayout(bool Multi, int Selected, int? Featured)
{
    public int? Main => Multi ? Featured : Selected;
    public bool Thumbnail(int channel) => Multi && Featured.HasValue && Featured.Value != channel;
    public CameraLayout Select(int channel)
    {
        if (channel is < 0 or > 3) throw new ArgumentOutOfRangeException(nameof(channel));
        return Multi ? new(true, channel, Featured == channel ? null : channel) : this;
    }

    // Keep the preferred DJI source on ties and never take over a UVC or Wi-Fi reservation.
    public static int? LiveSource(int preferred, IReadOnlyList<SourceState> states, SlotAssignments? assignments = null)
    {
        if (states.Count != SlotAssignments.Capacity || preferred is < 0 or > 3) throw new ArgumentOutOfRangeException();
        int? best = null;
        for (int i = 0; i < states.Count; i++)
        {
            if (Goggles3.Core.CaptureDevice.IsCapture(assignments?[i]) || Goggles3.Core.WalksnailEndpoint.IsWifi(assignments?[i])) continue;
            if (best == null || states[i] > states[best.Value] || (i == preferred && states[i] == states[best.Value]))
                best = i;
        }
        return best;
    }
}

public enum SourceState { Empty, Attached, Connected, Receiving }

public enum OutputView { Mosaic, Pilot, Follow }

public sealed class OutputDisplay
{
    public OutputView View { get; set; }
    private int? fixedPilot;
    public int? FixedPilot
    {
        get => fixedPilot;
        set => fixedPilot = value is < 0 or > 3 ? throw new ArgumentOutOfRangeException(nameof(value)) : value;
    }
    public int? ResolveFor(CameraLayout layout, int? fullscreen) =>
        layout.Multi ? Resolve(fullscreen ?? layout.Main) : layout.Selected;
    public int? Resolve(int? viewer) => View switch
    {
        OutputView.Pilot => FixedPilot ?? 0,
        OutputView.Follow => viewer,
        _ => null
    };
    public bool ShowData { get; set; }
    public bool NamesOnly { get; set; }
    public bool[] PilotData { get; } = [true, true, true, true];
    public bool ShowOverlay(int channel, int? solo, bool video) =>
        ShowData && video && PilotData[channel] && (!solo.HasValue || solo == channel);
}
