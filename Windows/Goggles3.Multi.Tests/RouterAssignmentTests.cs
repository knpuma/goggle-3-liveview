using System.Net;
using Goggles3.Core;
using Goggles3.Multi;
using Xunit;

public sealed class RouterAssignmentTests
{
    private static readonly WalksnailAdapter Adapter = new(Guid.NewGuid(), "Ethernet", 8, IPAddress.Parse("192.168.10.2"), false);
    private const string Router = "192.168.10.1";

    private readonly SlotAssignments slots = new();
    private string?[] Snapshot() => Enumerable.Range(0, SlotAssignments.Capacity).Select(i => slots[i]).ToArray();

    [Theory]
    [InlineData(0, 4, 8551)]
    [InlineData(1, 3, 65533)]
    [InlineData(2, 2, 554)]
    public void PreviewDoesNotAssignAndCommitUsesSameAdapterAndConsecutivePorts(int start, int count, int firstPort)
    {
        if (start > 0) slots.Assign(0, "DJI-A");
        var before = Snapshot();
        Assert.Equal(RouterAssignment.Ready, slots.PlanRouter(start, count, Adapter, Router, firstPort.ToString(),
            _ => true, false, out var preview));
        Assert.Equal(before, Snapshot());
        Assert.Equal(RouterAssignment.Ready, slots.PlanRouter(start, count, Adapter, Router, firstPort.ToString(),
            _ => true, true, out var committed));
        Assert.Equal(count, committed.Length);
        Assert.Equal(preview, committed);
        for (int i = 0; i < count; i++)
        {
            Assert.Equal(Adapter.Id, committed[i].AdapterId);
            Assert.Equal(Router, committed[i].Address.ToString());
            Assert.Equal(firstPort + i, committed[i].Port);
            Assert.Equal(committed[i].Id, slots[start + i]);
        }
        if (start > 0) Assert.Equal("DJI-A", slots[0]);
    }

    [Theory]
    [InlineData(-1, 2)]
    [InlineData(0, 1)]
    [InlineData(0, 5)]
    [InlineData(1, 4)]
    [InlineData(3, 2)]
    [InlineData(int.MaxValue, 2)]
    public void InvalidRangesNeverWrapOrOverwriteOtherSlots(int start, int count)
    {
        Assert.Equal(RouterAssignment.InvalidRange, slots.PlanRouter(start, count, Adapter, Router, "8551", _ => true, true, out var batch));
        Assert.Empty(batch);
        Assert.All(Snapshot(), Assert.Null);
    }

    [Theory]
    [InlineData(Router, "65533")]
    [InlineData(Router, "0")]
    [InlineData(Router, "-1")]
    [InlineData(Router, "8551:8554")]
    [InlineData("192.168.10.2", "8551")]
    [InlineData("8.8.8.8", "8551")]
    public void InvalidDestinationRejectsWholeBatch(string address, string port)
    {
        Assert.Equal(RouterAssignment.InvalidDestination, slots.PlanRouter(0, 4, Adapter, address, port, _ => true, true, out var batch));
        Assert.Empty(batch);
        Assert.All(Snapshot(), Assert.Null);
    }

    [Fact]
    public void DuplicateOnLastPortCannotPartiallyApplyEarlierPorts()
    {
        Assert.True(WalksnailEndpoint.TryCreate(Adapter.Id, Router, "8553", out var existing));
        slots.Assign(3, existing!.Id);
        var before = Snapshot();
        Assert.Equal(RouterAssignment.Duplicate, slots.PlanRouter(0, 3, Adapter, Router, "08551", _ => true, true, out var batch));
        Assert.Empty(batch);
        Assert.Equal(before, Snapshot());
    }

    [Theory]
    [InlineData(0, "DJI-A")]
    [InlineData(1, "uvc:HDMI")]
    [InlineData(2, "uvc:CVBS")]
    [InlineData(3, null)]
    public void RechecksEverySlotOnCommitEvenAfterAValidPreview(int occupied, string? source)
    {
        Assert.Equal(RouterAssignment.Ready, slots.PlanRouter(0, 4, Adapter, Router, "8551", _ => true, false, out _));
        slots.Assign(occupied, source);
        var before = Snapshot();
        Assert.Equal(RouterAssignment.Occupied, slots.PlanRouter(0, 4, Adapter, Router, "8551",
            slot => source != null || slot != occupied, true, out var batch));
        Assert.Empty(batch);
        Assert.Equal(before, Snapshot());
    }
}
