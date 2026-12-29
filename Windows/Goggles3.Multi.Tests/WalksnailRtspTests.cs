using System.Net;
using System.Net.Sockets;
using System.Text;
using Goggles3.Core;
using Xunit;

public sealed class WalksnailRtspTests
{
    private static byte[] Packet(ushort sequence, params byte[] data) =>
        [0x80, 97, (byte)(sequence >> 8), (byte)sequence, 0, 0, 0, 1, 1, 2, 3, 4, .. data];

    private static byte[] Frame(byte channel, byte[] packet) =>
        [36, channel, (byte)(packet.Length >> 8), (byte)packet.Length, .. packet];

    [Fact]
    public void ReassemblesOnlyCompleteNalUnitsFromTheSameSourceAndTimestamp()
    {
        var video = new WalksnailRtsp.H264Packets(97);
        Assert.Null(video.Accept(Packet(65535, 0x7c, 0x85, 10)));
        Assert.Null(video.Accept(Packet(0, 0x7c, 5, 11)));
        Assert.Equal(new byte[] { 0, 0, 0, 1, 0x65, 10, 11, 12 }, video.Accept(Packet(1, 0x7c, 0x45, 12)));
        Assert.Null(video.Accept(Packet(2, 0x7c, 0x85, 13)));
        Assert.Null(video.Accept(Packet(4, 0x7c, 0x45, 15)));
        foreach (var field in new[] { 7, 11 })
        {
            Assert.Null(video.Accept(Packet(5, 0x7c, 0x85, 16)));
            var wrong = Packet(6, 0x7c, 0x45, 17);
            wrong[field]++;
            Assert.Null(video.Accept(wrong));
        }
        Assert.Equal(new byte[] { 0, 0, 0, 1, 0x41, 18 }, video.Accept(Packet(7, 0x41, 18)));
    }

    [Fact]
    public void ParsesAggregationAndExtendedRtpWithoutForwardingMalformedPackets()
    {
        var video = new WalksnailRtsp.H264Packets(97);
        Assert.Equal(new byte[] { 0, 0, 0, 1, 0x67, 1, 0, 0, 0, 1, 0x68, 2 },
            video.Accept(Packet(1, 0x78, 0, 2, 0x67, 1, 0, 2, 0x68, 2)));
        Assert.Null(video.Accept(Packet(2, 0x78, 0, 2, 0x67, 1, 0, 3, 0x68, 2)));
        Assert.Null(video.Accept(Packet(2, 0x78, 0, 2, 0xe7, 1)));
        var extended = Packet(3, 0, 0, 0, 1, 0, 0, 0, 1, 1, 2, 3, 4, 0x65, 42, 0, 2);
        extended[0] = 0xb1; // One source, one extension word and two bytes of padding.
        extended[1] |= 0x80;
        Assert.Equal(new byte[] { 0, 0, 0, 1, 0x65, 42 }, video.Accept(extended));
        extended[^1] = 0;
        Assert.Null(video.Accept(extended));
        extended[^1] = 100;
        Assert.Null(video.Accept(extended));
        extended[^1] = 2;
        extended[18] = 255;
        Assert.Null(video.Accept(extended));
        Assert.Null(video.Accept([]));
    }

    private sealed class ScriptedSource(string responses) : MemoryStream(Encoding.ASCII.GetBytes(responses))
    {
        public override ValueTask WriteAsync(ReadOnlyMemory<byte> buffer, CancellationToken token = default) =>
            ValueTask.CompletedTask;
    }

    [Theory]
    [InlineData("m=video 0 RTP/AVP 96\r\na=rtpmap:96 H265/90000\r\n", "")]
    [InlineData("m=audio 0 RTP/AVP 97\r\na=rtpmap:97 H264/90000\r\n", "")]
    [InlineData("m=video 0 RTP/AVP 96\r\na=rtpmap:96 H264/90000\r\n",
        "RTSP/1.0 200 OK\r\nCSeq: 2\r\nSession: ID\r\nTransport: RTP/AVP;unicast;client_port=4000-4001\r\n\r\n")]
    public async Task RejectsIncompatibleStreams(string sdp, string setup)
    {
        using var wire = new ScriptedSource($"RTSP/1.0 200 OK\r\nCSeq: 1\r\nContent-Length: {sdp.Length}\r\n\r\n{sdp}{setup}");
        await Assert.ThrowsAsync<InvalidDataException>(() => WalksnailRtsp.ReceiveAsync(wire, "192.168.42.1",
            (_, _) => throw new InvalidOperationException(), CancellationToken.None));
    }

    [Fact]
    public async Task DisconnectDuringNegotiationReportsEndOfStream()
    {
        using var wire = new ScriptedSource("RTSP/1.0 200 OK\r\nCSeq: 1\r\nContent-Length: 96\r\n\r\nv=0");
        await Assert.ThrowsAsync<EndOfStreamException>(() => WalksnailRtsp.ReceiveAsync(wire, "192.168.42.1",
            (_, _) => throw new InvalidOperationException(), CancellationToken.None));
    }

    [Fact]
    public Task FourConcurrentSessionsKeepTheirOwnVideoAndTearDownCleanly() =>
        Task.WhenAll(Enumerable.Range(1, 4).Select(Simulate));

    private static async Task Simulate(int pilot)
    {
        using var limit = new CancellationTokenSource(TimeSpan.FromSeconds(8));
        using var abort = CancellationTokenSource.CreateLinkedTokenSource(limit.Token);
        using var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        using var client = new TcpClient(AddressFamily.InterNetwork);
        await client.ConnectAsync(IPAddress.Loopback, ((IPEndPoint)listener.LocalEndpoint).Port, limit.Token);
        using var goggles = await listener.AcceptTcpClientAsync(limit.Token);
        var wire = goggles.GetStream();
        using var reader = new StreamReader(wire, Encoding.ASCII, leaveOpen: true);
        async Task<string> Request()
        {
            string request = "";
            while (await reader.ReadLineAsync(limit.Token) is string line && line.Length != 0)
                request += line + "\n";
            return request;
        }
        var chunks = new List<byte[]>();
        string host = pilot == 1 ? "192.168.42.1" : $"192.168.1.3:855{pilot}";
        string url = $"rtsp://{host}/live.ch01";
        var run = WalksnailRtsp.ReceiveAsync(client.GetStream(), host, (data, token) =>
        {
            chunks.Add(data.ToArray());
            if (chunks.Count == 3) abort.Cancel();
            return ValueTask.CompletedTask;
        }, abort.Token);
        Assert.StartsWith($"DESCRIBE {url} RTSP/1.0\nCSeq: 1", await Request());
        const string sdp = "v=0\r\na=control:*\r\nm=audio 0 RTP/AVP 0\r\na=control:audio\r\n" +
            "m=video 0 RTP/AVP 97\r\na=rtpmap:97 H264/90000\r\n" +
            "a=fmtp:97 packetization-mode=1;sprop-parameter-sets=ZwE=,aAI=\r\na=control:trackID=1\r\n";
        string describe = "RTSP/1.0 200 OK\r\nCSeq: 1\r\nContent-Base: rtsp://192.168.42.1/live.ch01\r\n" +
            $"Content-Length: {sdp.Length}\r\n\r\n{sdp}";
        await wire.WriteAsync(Encoding.ASCII.GetBytes(describe[..20]), limit.Token);
        await wire.WriteAsync(Encoding.ASCII.GetBytes(describe[20..]), limit.Token);
        string setup = await Request();
        Assert.StartsWith($"SETUP {url}/trackID=1 RTSP/1.0\nCSeq: 2", setup);
        Assert.Contains("Transport: RTP/AVP/TCP;unicast;interleaved=0-1", setup);
        await wire.WriteAsync(Encoding.ASCII.GetBytes($"RTSP/1.0 200 OK\r\nCSeq: 2\r\nSession: ID{pilot};timeout=60\r\n" +
            "Transport: RTP/AVP/TCP;unicast;interleaved=4-5\r\n\r\n"), limit.Token);
        string play = await Request();
        Assert.StartsWith($"PLAY {url} RTSP/1.0\nCSeq: 3", play);
        Assert.Contains($"Session: ID{pilot}\n", play);
        var audio = Packet(0, 0x65, 0);
        audio[1] = 0;
        byte[] response = [.. "RTSP/1.0 200 OK\r\nCSeq: 3\r\n\r\n"u8, .. Frame(4, audio),
            .. Frame(5, Packet(0, 0x65, 0)), .. Frame(4, Packet(1, 0x7c, 0x85, (byte)pilot)),
            .. Frame(4, Packet(2, 0x7c, 0x45, 42))];
        await wire.WriteAsync(response.AsMemory(0, response.Length - 1), limit.Token);
        await wire.WriteAsync(response.AsMemory(response.Length - 1), limit.Token);
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => run);
        string teardown = await Request();
        Assert.StartsWith($"TEARDOWN {url} RTSP/1.0\nCSeq: 4", teardown);
        Assert.Contains($"Session: ID{pilot}\n", teardown);
        Assert.Equal(new byte[] { 0, 0, 0, 1, 0x67, 1 }, chunks[0]);
        Assert.Equal(new byte[] { 0, 0, 0, 1, 0x68, 2 }, chunks[1]);
        Assert.Equal(new byte[] { 0, 0, 0, 1, 0x65, (byte)pilot, 42 }, chunks[2]);
    }
}
