using System.Net;
using Goggles3.Core;
using Goggles3.Multi;
using Xunit;

public sealed class WalksnailEndpointTests
{
    private static WalksnailEndpoint Create(Guid adapter, string ip = "192.168.42.1", string port = "554")
    {
        Assert.True(WalksnailEndpoint.TryCreate(adapter, ip, port, out var endpoint));
        return endpoint!;
    }

    [Theory]
    [InlineData("127.0.0.1", "554")]
    [InlineData("169.254.1.1", "554")]
    [InlineData("8.8.8.8", "554")]
    [InlineData("172.15.0.1", "554")]
    [InlineData("172.32.0.1", "554")]
    [InlineData("192.168.1", "554")]
    [InlineData("192.168.42.01", "554")]
    [InlineData("::ffff:192.168.42.1", "554")]
    [InlineData("rtsp://user:pass@192.168.42.1", "554")]
    [InlineData("goggles.local", "554")]
    [InlineData("10.0.0.1", "65536")]
    [InlineData("10.0.0.1", "0")]
    [InlineData("10.0.0.1", "554\r\n")]
    public void RequiresLiteralPrivateAddressAndValidPort(string address, string port) =>
        Assert.False(WalksnailEndpoint.TryCreate(Guid.NewGuid(), address, port, out _));

    [Fact]
    public void MissingAdapterNeverFallsBackToAnotherWithTheSameIndexNameOrIp()
    {
        var wifi = new WalksnailAdapter(Guid.NewGuid(), "Wi-Fi", 13, IPAddress.Parse("192.168.42.2"), true);
        var endpoint = Create(wifi.Id);
        Assert.False(WalksnailEndpoint.TryCreate(Guid.Empty, "192.168.42.1", "554", out _));
        Assert.Null(endpoint.Resolve([]));
        Assert.Null(endpoint.Resolve([wifi with { Id = Guid.NewGuid() }]));
        Assert.Null(endpoint.Resolve([wifi with { LocalAddress = endpoint.Address }]));
        var renamed = wifi with { Name = "Wi-Fi 2", Index = 42 };
        Assert.Same(renamed, endpoint.Resolve([renamed]));
    }

    [Fact]
    public void FourDirectLinksCanUseTheSameDestinationButNoRouteCanBeReservedTwice()
    {
        var slots = new SlotAssignments();
        for (int i = 0; i < 4; i++)
        {
            var endpoint = Create(Guid.NewGuid());
            Assert.Equal("192.168.42.1", endpoint.Host);
            slots.Discover([endpoint.Id]);
            Assert.Null(slots[i]);
            slots.Assign(i, endpoint.Id);
            Assert.Throws<InvalidOperationException>(() => slots.Assign((i + 1) % 4, endpoint.Id));
        }
        var states = new[] { SourceState.Receiving, SourceState.Attached, SourceState.Empty, SourceState.Connected };
        Assert.Null(CameraLayout.LiveSource(0, states, slots));
        slots.Assign(2, null);
        slots.Discover(["DJI-A"]);
        Assert.Equal("DJI-A", slots[2]);
        Assert.Equal(2, CameraLayout.LiveSource(0, states, slots));
    }

    [Fact]
    public void ForwardedPortsCanShareAnAdapterAlongsideDjiAndAnalogInputs()
    {
        Guid adapter = Guid.NewGuid();
        var slots = new SlotAssignments();
        var first = Create(adapter, "172.16.0.4", "8554");
        var second = Create(adapter, "172.16.0.4", "8555");
        Assert.Equal("172.16.0.4:8554", first.Host);
        Assert.Equal("172.16.0.4:8555", second.Host);
        slots.Assign(0, first.Id);
        slots.Assign(1, second.Id);
        slots.Assign(2, "uvc:analog");
        slots.Discover(["DJI-A", "DJI-B"]);
        Assert.False(slots.Available(Create(adapter, "172.16.0.4", "08554").Id, 3));
        Assert.Equal("DJI-A", slots[3]);
        Assert.Equal(3, CameraLayout.LiveSource(2, new SourceState[4], slots));
    }
}
