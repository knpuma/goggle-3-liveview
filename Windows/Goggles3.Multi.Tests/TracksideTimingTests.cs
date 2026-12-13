using System.Diagnostics;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using Goggles3.Multi;
using Xunit;

public sealed class TracksideTimingTests
{
    private static readonly Guid Race = Guid.NewGuid(), Red = Guid.NewGuid(), Blue = Guid.NewGuid();
    private static TracksideTiming Connect(string name = "Álex") =>
        new(new Dictionary<int, string> { [2] = name });

    private static byte[] RaceData(Guid? id = null, Guid? redId = null, string blueName = "Blue", object[]? laps = null,
        string? start = null, bool reverse = false)
    {
        var pilots = new[] { new { pilotId = redId ?? Red, name = "Álex" }, new { pilotId = Blue, name = blueName } };
        if (reverse) Array.Reverse(pilots);
        return JsonSerializer.SerializeToUtf8Bytes(new { id = id ?? Race, pilots, start, laps = laps ?? [] });
    }

    private static object Lap(Guid pilotId, double raceTimeSeconds, bool valid = true) => new { pilotId, valid, raceTimeSeconds };

    [Fact]
    public void CurrentRaceUsesOnlyValidPilotCrossingsAndConvertsSeconds()
    {
        var connection = new TracksideTiming(new Dictionary<int, string> { [3] = "Álex", [1] = "Blue" });
        var result = connection.Parse(RaceData(laps: [
            Lap(Red, .25), Lap(Blue, 1.5), Lap(Red, 2, false), Lap(Blue, 3.125), Lap(Blue, 3.125),
            new { pilotId = Red, raceTimeSeconds = 4 }, new { pilotId = Red, valid = 1, raceTimeSeconds = 5 }
        ]));
        Assert.Equal([250d], result[3]);
        Assert.Equal([1500d, 3125d], result[1]);
        Assert.Equal(2, result.Count);
    }

    [Fact]
    public void RaceAndFullRosterArePinnedBeforeFirstLap()
    {
        var timer = Connect();
        Assert.Empty(timer.Parse(RaceData())[2]);
        Assert.Empty(timer.Parse(RaceData(reverse: true))[2]);
        Assert.Throws<InvalidDataException>(() => timer.Parse(RaceData(id: Guid.NewGuid())));
        Assert.Throws<InvalidDataException>(() => timer.Parse(RaceData(redId: Guid.NewGuid())));
        Assert.Throws<InvalidDataException>(() => timer.Parse(RaceData(blueName: "Other")));
        timer.Parse(RaceData(start: "2026-12-01T10:00:00Z"));
        Assert.Throws<InvalidDataException>(() => timer.Parse(RaceData(start: "2026-12-01T11:00:00Z")));
        Assert.Throws<InvalidDataException>(() => timer.Parse(RaceData()));
    }

    [Fact]
    public void ExactUniqueNamesAndNonemptyIdsAreRequired()
    {
        Assert.Throws<ArgumentException>(() => new TracksideTiming(new Dictionary<int, string> { [1] = "A", [2] = "A" }));
        Assert.Throws<ArgumentException>(() => new TracksideTiming(new Dictionary<int, string>()));
        Assert.Throws<InvalidDataException>(() => Connect("ÁLEX").Parse(RaceData()));
        Assert.Throws<InvalidDataException>(() => Connect("Álex ").Parse(RaceData()));
        Assert.Throws<InvalidDataException>(() => Connect().Parse(RaceData(blueName: "Álex")));
        Assert.Throws<InvalidDataException>(() => Connect().Parse(RaceData(redId: Blue)));
        Assert.Throws<InvalidDataException>(() => Connect().Parse(RaceData(id: Guid.Empty)));
        Assert.Throws<InvalidDataException>(() => Connect().Parse(RaceData(redId: Guid.Empty)));
        Assert.Throws<InvalidDataException>(() => Connect().Parse("""{"id":"invalid","pilots":[],"laps":[]}"""u8.ToArray()));
    }

    [Fact]
    public void UnknownAndOutOfOrderValidLapsCannotBeImported()
    {
        Assert.Throws<InvalidDataException>(() => Connect().Parse(RaceData(laps: [Lap(Guid.NewGuid(), 2)])));
        Assert.Throws<InvalidDataException>(() => Connect().Parse(RaceData(laps: [Lap(Red, 4), Lap(Red, 2)])));
        Assert.Throws<InvalidDataException>(() => Connect().Parse(RaceData(laps: [Lap(Red, -1)])));
        Assert.Throws<InvalidDataException>(() => Connect().Parse(RaceData(laps: [Lap(Red, 86401)])));
    }

    [Fact]
    public void MidHeatConnectionIgnoresHistoryAndRetainsElapsedRaceTime()
    {
        long f = Stopwatch.Frequency;
        var timer = Connect();
        var cursor = new RotorCursor();
        long[] Poll(long now, params double[] times) =>
            cursor.Next(timer.Parse(RaceData(laps: times.Select(t => Lap(Red, t)).ToArray()))[2], now);
        Assert.Empty(Poll(f, .5, 2.5));
        Assert.Equal([f * 3], Poll(f * 3, .5, 2.5, 4.5));
        Assert.Equal([f * 4 + f / 2], Poll(f * 8, .5, 2.5, 4.5, 6));
        Assert.Throws<InvalidDataException>(() => Poll(f * 9, .5, 2.5, 6));
    }

    [Fact]
    public void TracksideSharesLanLimitsAndHasOnlyTheCurrentRaceRoute()
    {
        Assert.Equal("http://127.0.0.1:8080/api/v1/races/current", TracksideTiming.Endpoint("127.0.0.1", 8080).AbsoluteUri);
        foreach (var host in new[] { "192.168.1.1/path", "example.com", "127.1", "172.32.0.1", "169.254.169.254", "8.8.8.8" })
            Assert.Throws<ArgumentException>(() => TracksideTiming.Endpoint(host, 8080));
        Assert.Throws<ArgumentException>(() => TracksideTiming.Endpoint("10.0.0.1", 0));
    }

    [Fact]
    public async Task LocalReadUsesUnauthenticatedGetWithoutPilotData()
    {
        using var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(5));
        var read = Connect().ReadAsync("127.0.0.1", ((IPEndPoint)listener.LocalEndpoint).Port, timeout.Token);
        using var connection = await listener.AcceptTcpClientAsync(timeout.Token);
        await using var stream = connection.GetStream();
        using var reader = new StreamReader(stream, Encoding.ASCII, leaveOpen: true);
        Assert.Equal("GET /api/v1/races/current HTTP/1.1", await reader.ReadLineAsync(timeout.Token));
        while (await reader.ReadLineAsync(timeout.Token) is { Length: > 0 } header)
        {
            Assert.DoesNotContain("authorization", header, StringComparison.OrdinalIgnoreCase);
            Assert.DoesNotContain("cookie", header, StringComparison.OrdinalIgnoreCase);
        }
        byte[] response = RaceData(laps: [Lap(Red, 3.25)]);
        await stream.WriteAsync(Encoding.ASCII.GetBytes($"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {response.Length}\r\nConnection: close\r\n\r\n"), timeout.Token);
        await stream.WriteAsync(response, timeout.Token);
        var result = await read; Assert.Equal([3250d], result[2]);
    }
}
