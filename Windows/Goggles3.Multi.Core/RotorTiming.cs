using System.Diagnostics;
using System.Net;
using System.Text.Json;

namespace Goggles3.Multi;

// Both integrations query only their fixed endpoints on localhost or a private LAN.
internal static class LocalTiming
{
    private static readonly HttpClient Reader = new(new HttpClientHandler
    {
        AllowAutoRedirect = false, UseCookies = false, UseProxy = false, UseDefaultCredentials = false
    }) { Timeout = TimeSpan.FromSeconds(5), MaxResponseContentBufferSize = 1_048_576 };

    internal static Uri BaseAddress(string host, int port)
    {
        if (!IPAddress.TryParse(host, out var address) || address.ToString() != host ||
            address.GetAddressBytes() is not ([127,0,0,1] or [10,_,_,_] or [192,168,_,_] or [172,>=16 and <=31,_,_]) ||
            port is < 1 or > 65535) throw new ArgumentException("Local timer address");
        return new Uri($"http://{address}:{port}/");
    }

    internal static Task<byte[]> ReadAsync(Uri url, CancellationToken token) => Reader.GetByteArrayAsync(url, token);
}

// The server supplies race-relative milliseconds. Never use polling intervals
// for lap times, never synthesize laps from the leaderboard or a saved heat.
public static class RotorTiming
{
    public static Uri Endpoint(string host, int port, int? heat = null, int? round = null)
    {
        if (heat.HasValue != round.HasValue || heat is < 1 or > 99999 || round is < 1 or > 99999)
            throw new ArgumentException("Race identifiers");
        return new Uri(LocalTiming.BaseAddress(host, port), "api/race/" + (heat == null ? "current" : $"{heat}/{round}"));
    }

    public static async Task<Dictionary<int, double[]>> ReadAsync(string host, int port, int? heat, int? round, CancellationToken token)
    {
        var url = Endpoint(host, port, heat, round);
        byte[] response = await LocalTiming.ReadAsync(url, token).ConfigureAwait(false);
        return Parse(response, heat.HasValue);
    }

    public static Dictionary<int, double[]> Parse(byte[] data, bool saved)
    {
        using var json = JsonDocument.Parse(data);
        var race = json.RootElement.GetProperty("race");
        var result = new Dictionary<int, double[]>();
        if (saved)
        {
            foreach (var node in race.GetProperty("nodes").EnumerateArray())
                Add(node.GetProperty("node_index").GetInt32(), node.GetProperty("laps"));
        }
        else
        {
            foreach (var node in race.GetProperty("raw_laps").EnumerateObject())
            {
                if (!int.TryParse(node.Name, out int index)) throw new InvalidDataException();
                Add(index, node.Value);
            }
        }
        return result;

        void Add(int seat, JsonElement laps)
        {
            if (seat is < 0 or > 255 || result.ContainsKey(seat)) throw new InvalidDataException();
            var valid = new List<double>();
            foreach (var lap in laps.EnumerateArray())
            {
                if (Flag(lap, "deleted") || Flag(lap, "late_lap") || Flag(lap, "invalid")) continue;
                double stamp = lap.GetProperty("lap_time_stamp").GetDouble();
                if (!double.IsFinite(stamp) || stamp < 0 || stamp > 86400000 ||
                    (valid.Count > 0 && stamp < valid[^1])) throw new InvalidDataException();
                if (valid.Count == 0 || stamp != valid[^1]) valid.Add(stamp);
            }
            result.Add(seat, valid.ToArray());
        }
    }

    private static bool Flag(JsonElement lap, string name)
    {
        if (!lap.TryGetProperty(name, out var flag)) return false;
        return flag.ValueKind switch
        {
            JsonValueKind.True => true,
            JsonValueKind.False => false,
            JsonValueKind.Number => flag.GetInt32() != 0,
            _ => throw new InvalidDataException()
        };
    }
}

public sealed class RotorCursor
{
    private double[]? previous;
    private double? anchorMs;
    private long anchor;
    private int consumed;

    public long[] Next(double[] stamps, long now)
    {
        if (previous == null) consumed = stamps.Length; // connect mid-heat without importing prior laps
        else if (!stamps.AsSpan().StartsWith(previous)) throw new InvalidDataException("Heat changed");
        previous = stamps;
        if (consumed == stamps.Length) return [];
        if (anchorMs == null) { anchorMs = stamps[^1]; anchor = now; }
        var result = new List<long>();
        while (consumed < stamps.Length)
        {
            long mapped = anchor + (long)Math.Round((stamps[consumed] - anchorMs.Value) * Stopwatch.Frequency / 1000);
            if (mapped > now) break; // an earlier poll may have been slower
            result.Add(mapped);
            consumed++;
        }
        return result.ToArray();
    }
}
