using System.Diagnostics;
using Goggles3.Multi;
using Xunit;

public class RotorTimingTests
{
    [Fact]
    public void LiveRejectsDeletedLateInvalidAndDuplicateCrossings()
    {
        byte[] data = """{"race":{"raw_laps":{"0":[{"lap_time_stamp":1000.5},{"lap_time_stamp":1100,"deleted":true},{"lap_time_stamp":1200,"invalid":1},{"lap_time_stamp":1300,"late_lap":true},{"lap_time_stamp":1400},{"lap_time_stamp":1400}],"2":[]}}}"""u8.ToArray();
        var seats = RotorTiming.Parse(data, false);
        Assert.Equal([1000.5,1400], seats[0]);
        Assert.Empty(seats[2]);
        Assert.False(seats.ContainsKey(1));
        Assert.Throws<KeyNotFoundException>(() => RotorTiming.Parse(data, true));
    }

    [Fact]
    public void SavedRaceIsSeparate()
    {
        byte[] data = """{"race":{"nodes":[{"node_index":2,"laps":[{"lap_time_stamp":900},{"lap_time_stamp":1050,"deleted":1},{"lap_time_stamp":11000}]}]}}"""u8.ToArray();
        var seats = RotorTiming.Parse(data, true);
        Assert.Equal([900.0,11000], seats[2]);
        Assert.Throws<KeyNotFoundException>(() => RotorTiming.Parse(data, false));
    }

    [Fact]
    public void DelayedPollKeepsOriginalIntervalsAndIgnoresOldPasses()
    {
        var cursor = new RotorCursor();
        long f = Stopwatch.Frequency;
        Assert.Empty(cursor.Next([1000,3400], 50*f));
        Assert.Equal([51*f], cursor.Next([1000,3400,6000], 51*f));
        Assert.Empty(cursor.Next([1000,3400,6000], 52*f));
        Assert.Equal([52*f + 3*f/10, 53*f + 8*f/10], cursor.Next([1000,3400,6000,7300,8800], 55*f));
        Assert.Throws<InvalidDataException>(() => cursor.Next([], 56*f));
    }

    [Fact]
    public void NoFutureMarksOrCorrectedHistories()
    {
        var cursor = new RotorCursor();
        long f = Stopwatch.Frequency;
        cursor.Next([], 98*f);
        Assert.Equal([99*f], cursor.Next([1000], 99*f));
        Assert.Empty(cursor.Next([1000,3000], 100*f));
        Assert.Equal([101*f], cursor.Next([1000,3000], 102*f));
        Assert.Throws<InvalidDataException>(() => cursor.Next([1100,3000], 104*f));
    }

    [Fact]
    public void OnlyPrivateAddressesAndKnownRoutes()
    {
        Assert.Equal("http://192.168.1.2:5000/api/race/current", RotorTiming.Endpoint("192.168.1.2",5000).AbsoluteUri);
        Assert.Equal("/api/race/2/7", RotorTiming.Endpoint("127.0.0.1",5000,2,7).AbsolutePath);
        foreach (var host in new[] { "8.8.8.8","169.254.169.254","a.com","127.1","172.32.0.1","10.0.0.1/path" })
            Assert.Throws<ArgumentException>(() => RotorTiming.Endpoint(host,5000));
        Assert.Throws<ArgumentException>(() => RotorTiming.Endpoint("10.0.0.2",65536));
        Assert.Throws<ArgumentException>(() => RotorTiming.Endpoint("10.0.0.2",5000,1));
    }
}
