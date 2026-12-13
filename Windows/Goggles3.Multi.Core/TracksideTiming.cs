using System.Text.Json;

namespace Goggles3.Multi;

// One instance per live connection. Match names locally and pin the race and
// complete line-up before accepting any new crossings, even for empty histories.
public sealed class TracksideTiming
{
    private readonly Dictionary<int, string> selected;
    private Dictionary<string, Guid>? lineup;
    private Guid? race;
    private string? started;

    public TracksideTiming(IReadOnlyDictionary<int, string> pilots)
    {
        if (pilots.Count is < 1 or > 4 || pilots.Keys.Any(i => i is < 0 or > 3) ||
            pilots.Values.Any(string.IsNullOrWhiteSpace) ||
            pilots.Values.Distinct(StringComparer.Ordinal).Count() != pilots.Count)
            throw new ArgumentException("Select distinct pilot names.");
        selected = new(pilots);
    }

    public static Uri Endpoint(string host, int port) => new(LocalTiming.BaseAddress(host, port), "api/v1/races/current");

    public async Task<Dictionary<int, double[]>> ReadAsync(string host, int port, CancellationToken token)
    {
        byte[] response = await LocalTiming.ReadAsync(Endpoint(host, port), token).ConfigureAwait(false);
        return Parse(response);
    }

    private static Guid Identifier(JsonElement obj, string key)
    {
        if (!obj.TryGetProperty(key, out var value) || value.ValueKind != JsonValueKind.String ||
            !value.TryGetGuid(out var id) || id == Guid.Empty) throw new InvalidDataException("Invalid timer identity.");
        return id;
    }

    public Dictionary<int, double[]> Parse(byte[] bytes)
    {
        using var doc = JsonDocument.Parse(bytes, new JsonDocumentOptions { AllowDuplicateProperties = false });
        var current = doc.RootElement;
        Guid id = Identifier(current, "id");
        string? start = current.TryGetProperty("start", out var time) ? time.GetString() : null;
        if ((race.HasValue && race != id) || (started != null && started != start) ||
            (current.TryGetProperty("isCurrent", out var active) && active.ValueKind != JsonValueKind.True))
            throw new InvalidDataException("Race changed.");

        var pilots = new Dictionary<string, Guid>(StringComparer.Ordinal);
        var times = new Dictionary<Guid, List<double>>();
        foreach (var pilot in current.GetProperty("pilots").EnumerateArray())
        {
            string? name = pilot.GetProperty("name").GetString();
            Guid pilotId = Identifier(pilot, "pilotId");
            if (string.IsNullOrWhiteSpace(name) || !pilots.TryAdd(name, pilotId) || !times.TryAdd(pilotId, []))
                throw new InvalidDataException("Pilot identity is ambiguous.");
        }
        if (selected.Values.Any(name => !pilots.ContainsKey(name)) ||
            (lineup != null && (pilots.Count != lineup.Count || lineup.Any(p => pilots.GetValueOrDefault(p.Key) != p.Value))))
            throw new InvalidDataException("Pilot line-up changed.");

        foreach (var lap in current.GetProperty("laps").EnumerateArray())
        {
            if (!lap.TryGetProperty("valid", out var valid) || valid.ValueKind != JsonValueKind.True) continue;
            var pilotId = Identifier(lap, "pilotId");
            double ms = lap.GetProperty("raceTimeSeconds").GetDouble() * 1000;
            if (!times.TryGetValue(pilotId, out var stamps) || !double.IsFinite(ms) || ms < 0 || ms > 86_400_000 ||
                (stamps.Count > 0 && stamps[^1] > ms)) throw new InvalidDataException("Invalid lap time.");
            if (stamps.Count == 0 || stamps[^1] != ms) stamps.Add(ms);
        }
        race = id;
        started = start;
        lineup ??= pilots;
        return selected.ToDictionary(pair => pair.Key, pair => times[pilots[pair.Value]].ToArray());
    }
}
