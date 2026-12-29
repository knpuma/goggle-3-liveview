using System.Runtime.InteropServices;
using Goggles3.Core;
using Goggles3.Multi;
using Xunit;

public sealed class CaptureTests
{
    [Fact]
    public void IdenticalCardsHaveStableIdsAndDistinctReadableLabels()
    {
        var devices = CaptureDevice.Describe([("CARD-B", "Video"), ("CARD-A", "Video"), ("card-a", "Video")]);
        var reversed = CaptureDevice.Describe([("CARD-A", "Video"), ("CARD-B", "Video")]);
        Assert.Equal(reversed, devices);
        Assert.Equal(2, devices.Length);
        Assert.NotEqual(devices[0].Name, devices[1].Name);
        Assert.All(devices, d =>
        {
            Assert.True(CaptureDevice.IsCapture(d.Id));
            Assert.DoesNotContain("CARD", d.Name);
        });
    }

    [Fact]
    public void AnyOrderOfFourInputsWithoutDuplicateOrAutomaticCameraSelection()
    {
        for (int combination = 0; combination < 81; combination++)
        {
            var slots = new SlotAssignments();
            string[] ids = Enumerable.Range(0, 4)
                .Select(i => ((combination / (int)Math.Pow(3, i)) % 3) switch
                {
                    0 => "DJI-" + i, 1 => "uvc:HDMI-" + i, _ => "uvc:CVBS-" + i
                }).ToArray();
            slots.Discover(ids.Where(CaptureDevice.IsCapture));
            for (int i = 0; i < 4; i++)
            {
                Assert.Null(slots[i]);
                if (CaptureDevice.IsCapture(ids[i])) slots.Assign(i, ids[i]);
            }
            slots.Discover(ids);
            slots.Discover([]);
            slots.Discover(ids.Reverse());
            for (int i = 0; i < 4; i++)
            {
                Assert.Equal(ids[i], slots[i]);
                Assert.False(slots.Available(ids[i].ToUpperInvariant(), (i + 1) % 4));
            }
        }
    }

    [Fact]
    public void LiveViewNeverTakesOverAnActiveOrDisconnectedCapture()
    {
        var slots = new SlotAssignments();
        SourceState[] states = [SourceState.Receiving, SourceState.Empty, SourceState.Receiving, SourceState.Connected];
        for (int i = 0; i < 4; i++) slots.Assign(i, $"uvc:card-{i}");
        Assert.Null(CameraLayout.LiveSource(0, states, slots));
        slots.Assign(1, null);
        Assert.Equal(1, CameraLayout.LiveSource(0, states, slots));
        slots.Discover(["DJI-A", "uvc:other-card"]);
        Assert.Equal("DJI-A", slots[1]);
        Assert.Equal("uvc:card-0", slots[0]);
        Assert.Equal("uvc:card-2", slots[2]);
        Assert.Equal("uvc:card-3", slots[3]);
    }

    [Theory]
    [InlineData(720, 576, 1, 1, 240)]
    [InlineData(720, 480, 0, 0, 240)]
    [InlineData(720, 576, 64, 45, 0)]
    [InlineData(640, 480, 1, 1, 240)]
    [InlineData(1920, 1080, 1, 1, 0)]
    [InlineData(1280, 720, 1, 1, 0)]
    public void NativeFramesPreserveAspect(int width, int height, int parX, int parY, int left)
    {
        int stride = width * 4;
        var source = new CaptureFrame(width, height, stride, parX, parY);
        byte[] raw = new byte[height * stride];
        Array.Fill(raw, (byte)99);
        var pin = GCHandle.Alloc(raw, GCHandleType.Pinned);
        try
        {
            var frame = source.CopyPacked(pin.AddrOfPinnedObject(), raw.Length);
            Assert.Equal(FfmpegVideoSession.FrameSize, frame.Length);
            Assert.Equal(99, frame[left * 4]);
            Assert.Equal(99, frame[(1920 - left - 1) * 4]);
            if (left > 0) Assert.Equal(0, frame[(left - 1) * 4]);
        }
        finally { pin.Free(); }
    }

    [Fact]
    public void BottomUpPaddedRowsAreFlippedOnceAndShortFramesRejected()
    {
        var source = new CaptureFrame(2, 2, -12, 1, 1);
        byte[] raw = [4,0,0,0,5,0,0,0,0,0,0,0, 1,0,0,0,2,0,0,0,0,0,0,0];
        var pin = GCHandle.Alloc(raw, GCHandleType.Pinned);
        try
        {
            var pointer = pin.AddrOfPinnedObject();
            var frame = source.CopyPacked(pointer, raw.Length);
            Assert.Equal(1, frame[420 * 4]);
            Assert.Equal(2, frame[1499 * 4]);
            Assert.Equal(4, frame[(1079 * 1920 + 420) * 4]);
            Assert.Equal(5, frame[(1079 * 1920 + 1499) * 4]);
            Assert.Throws<InvalidDataException>(() => source.Copy(pointer, 19, 12, -12));
            Assert.Throws<InvalidDataException>(() => source.Copy(pointer, raw.Length, 0, -12));
            Assert.Throws<InvalidDataException>(() => source.Copy(pointer, raw.Length, 0, 4));
        }
        finally { pin.Free(); }
    }

    [Fact]
    public async Task FourIndependentCapturesKeepOtherQuadrantsAliveWhenOneStops()
    {
        var mixer = new Mosaic();
        var sessions = new List<FfmpegVideoSession>();
        using var allReady = new CountdownEvent(4);
        try
        {
            for (int i = 0; i < 4; i++)
            {
                int slot = i;
                long generation = mixer.Reset(slot);
                var session = new FfmpegVideoSession("", instantReplay: true);
                sessions.Add(session);
                session.Frame += pixels => { mixer.Update(slot, generation, pixels, 0); allReady.Signal(); };
                session.StartCapture((deliver, token) =>
                {
                    var color = new byte[FfmpegVideoSession.FrameSize];
                    Array.Fill(color, (byte)(slot + 1));
                    deliver(color);
                    token.WaitHandle.WaitOne();
                });
                Assert.False(session.ReplayEnabled);
            }
            Assert.True(allReady.Wait(TimeSpan.FromSeconds(5)));
            byte[] combined = mixer.Render(0);
            for (int i = 0; i < 4; i++)
                Assert.Equal(i + 1, combined[(i / 2 * 540 * 1920 + i % 2 * 960) * 4]);
            var first = sessions[0];
            sessions.RemoveAt(0);
            await first.DisposeAsync();
            mixer.Reset(0);
            combined = mixer.Render(0);
            Assert.Equal(0, combined[0]);
            Assert.Equal(2, combined[960 * 4]);
            Assert.Equal(3, combined[540 * 1920 * 4]);
            Assert.Equal(4, combined[(540 * 1920 + 960) * 4]);
        }
        finally { foreach (var session in sessions) await session.DisposeAsync(); }
    }

    [Fact]
    public void NamesOnlyStillHonorsPerPilotVisibilityAndCleanFeed()
    {
        var obs = new OutputDisplay { ShowData = true, NamesOnly = true };
        obs.PilotData[2] = false;
        Assert.False(obs.ShowOverlay(2, null, true));
        Assert.False(obs.ShowOverlay(3, null, false));
        Assert.True(obs.ShowOverlay(3, null, true));
        obs.ShowData = false;
        Assert.False(obs.ShowOverlay(3, null, true));
    }
}
