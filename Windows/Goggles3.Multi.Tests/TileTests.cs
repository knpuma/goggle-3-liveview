using System.Diagnostics;
using System.Runtime.InteropServices;
using Goggles3.Core;
using Goggles3.Multi;
using Xunit;

public sealed class TileTests
{
    [Theory]
    [InlineData(2, 1, true)]
    [InlineData(1, 2, false)]
    [InlineData(1, 1, false)]
    public void ChoosesFasterMedianWithoutTimingBlackFrames(long managed, long native, bool expected)
    {
        var choice = new TileChoice();
        for (int i = 0; i < 30; i++) choice.Observe(0, 1);
        Assert.True(choice.Measuring);
        for (int i = 0; i < 14; i++) choice.Observe(2, choice.UseNative ? 20 : 5);
        for (int i = 0; i < 25; i++)
            choice.Observe(4, i == 10 ? 1000 : choice.UseNative ? native : managed);
        Assert.False(choice.Measuring);
        Assert.Equal(expected, choice.UseNative);
    }

    [Fact]
    public void LockedBufferMatchesNv12AndRespectsCapacity()
    {
        var input = new byte[1920 * 1080 * 4];
        new Random(7).NextBytes(input);
        var expected = new byte[1920 * 1080 * 3 / 2];
        Nv12.Convert(input, expected, 1920, 1080);
        nint buffer = Marshal.AllocHGlobal(expected.Length + 1);
        try
        {
            Marshal.WriteByte(buffer, expected.Length, 0x5a);
            Assert.Throws<ArgumentException>(() => Nv12.WriteLocked(input, buffer, expected.Length - 1, 1920, 1080));
            Assert.Throws<ArgumentException>(() => Nv12.WriteLocked(input, 0, expected.Length, 1920, 1080));
            Nv12.WriteLocked(input, buffer, expected.Length + 1, 1920, 1080);
            var result = new byte[expected.Length];
            Marshal.Copy(buffer, result, 0, result.Length);
            Assert.True(result.AsSpan().SequenceEqual(expected));
            Assert.Equal(0x5a, Marshal.ReadByte(buffer, expected.Length));
        }
        finally { Marshal.FreeHGlobal(buffer); }
    }

    [Fact]
    public void CompareFourFullHdTiles()
    {
        if (Environment.GetEnvironmentVariable("FPV_TEST_NATIVE") != "1") return;
        var baseline = new byte[FfmpegVideoSession.FrameSize];
        var native = new byte[baseline.Length];
        var mixer = new Mosaic();
        for (int slot = 0; slot < 4; slot++)
        {
            var bytes = new byte[baseline.Length];
            new Random(slot).NextBytes(bytes);
            mixer.Update(slot, mixer.Reset(slot), bytes, 0);
        }
        Assert.False(StudioPixels.TryDraw(baseline, new byte[16], 0));
        Assert.False(StudioPixels.TryDraw(baseline, native, 4));
        Assert.False(StudioPixels.TryDraw(baseline, baseline, 0));
        Assert.True(StudioPixels.TryDraw(baseline, native, 0));
        mixer.RenderInto(baseline, 0, useNative: false);
        mixer.RenderInto(native, 0);
        Assert.True(native.AsSpan().SequenceEqual(baseline));
        if (Environment.GetEnvironmentVariable("FPV_TILE_BENCH") != "1") return;
        double Time(bool rust)
        {
            var watch = Stopwatch.StartNew();
            for (int i = 0; i < 20; i++) mixer.RenderInto(rust ? native : baseline, 0, useNative: rust);
            return watch.Elapsed.TotalMilliseconds / 20;
        }
        var original = new List<double>();
        var accelerated = new List<double>();
        for (int i = 0; i < 12; i++)
        {
            if (i % 2 == 0) original.Add(Time(false));
            accelerated.Add(Time(true));
            if (i % 2 != 0) original.Add(Time(false));
        }
        Console.WriteLine($"Mosaic median ms, .NET / Rust: {original.Order().ElementAt(6)} {accelerated.Order().ElementAt(6)}");
    }
}
