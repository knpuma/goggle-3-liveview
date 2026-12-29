using Goggles3.Core;
using Xunit;

public sealed class HardwareDecoderTests
{
    [Theory]
    [InlineData(true, "auto")]
    [InlineData(false, "none")]
    public void AccelerationAppliesOnlyToDecoder(bool hardware, string value)
    {
        foreach (bool lowLatency in new[] { true, false })
        {
            string[] args = FfmpegVideoSession.DecoderArguments(lowLatency, hardware);
            int i = Array.IndexOf(args, "-hwaccel");
            Assert.InRange(i, 0, Array.IndexOf(args, "-i") - 2);
            Assert.Equal(value, args[i + 1]);
            Assert.Equal(lowLatency, args.Contains("slice"));
            Assert.Contains("bgra", args);
        }
    }

    [Fact]
    public async Task ReusedFrameRequiresCompleteReadAndDoesNotMutateRetainedFrames()
    {
        var pool = new VideoFramePool();
        using var buffer = pool.Rent();
        var data = new byte[buffer.Pixels.Length];
        new Random(74).NextBytes(data);
        using var input = new MemoryStream(data);
        Assert.True(await FfmpegVideoSession.ReadFrameAsync(input, buffer, default));
        Assert.True(data.AsSpan().SequenceEqual(buffer.Pixels));
        using var second = pool.Rent();
        using var shortStream = new MemoryStream(new byte[100]);
        Assert.False(await FfmpegVideoSession.ReadFrameAsync(shortStream, second, default));
        Assert.False(await FfmpegVideoSession.ReadFrameAsync(input, second, default));
        Assert.True(data.AsSpan().SequenceEqual(buffer.Pixels));
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() =>
            FfmpegVideoSession.ReadFrameAsync(input, second, new CancellationToken(true)).AsTask());
    }
}
