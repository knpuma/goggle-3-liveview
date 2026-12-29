using System.Runtime.InteropServices;
using Goggles3.Core;
using Goggles3.Multi;
using Xunit;

public sealed class VideoPipelineTests
{
    [Theory]
    [InlineData(720, 576, 1440, 1080)]
    [InlineData(720, 480, 1440, 1080)]
    [InlineData(1280, 720, 1920, 1080)]
    [InlineData(1920, 1080, 1920, 1080)]
    [InlineData(640, 480, 1440, 1080)]
    [InlineData(800, 360, 1920, 864)]
    public void RecycledCanvasExactlyMatchesNearestNeighborAndBlackBorders(int w, int h, int targetW, int targetH)
    {
        int stride = w + 3;
        var source = new uint[stride * h];
        new Random(73).NextBytes(MemoryMarshal.AsBytes(source.AsSpan()));
        var pin = GCHandle.Alloc(source, GCHandleType.Pinned);
        try
        {
            var capture = new CaptureFrame(w, h, -4 * stride, 1, 1);
            using var frame = new VideoFramePool().Rent();
            Array.Fill(frame.Pixels, (byte)0xab);
            var actual = MemoryMarshal.Cast<byte, uint>(capture.CopyPacked(pin.AddrOfPinnedObject(), source.Length * 4, frame.Pixels));
            int left = (1920 - targetW) / 2, top = (1080 - targetH) / 2;
            for (int y = 0; y < 1080; y++)
                for (int x = 0; x < 1920; x++)
                {
                    uint expected = x < left || x >= left + targetW || y < top || y >= top + targetH
                        ? 0xff000000 : source[(h - 1 - (y - top) * h / targetH) * stride + (x - left) * w / targetW];
                    if (actual[y * 1920 + x] != expected) Assert.Fail($"Unexpected pixel at {x},{y}");
                }
            Assert.Throws<ArgumentException>(() => capture.CopyPacked(pin.AddrOfPinnedObject(), source.Length * 4, new byte[8]));
        }
        finally { pin.Free(); }
    }

    [Fact]
    public void MosaicKeepsItsOwnReferenceAndClearsEveryPixelOnReset()
    {
        var pool = new VideoFramePool();
        var mosaic = new Mosaic();
        var frame = pool.Rent();
        new Random(73).NextBytes(frame.Pixels);
        var original = frame.Pixels;
        var snapshot = frame.Retain();
        var generation = mosaic.Reset(3);
        mosaic.UpdateFrame(3, generation, frame, 0);
        frame.Dispose();
        var output = new byte[FfmpegVideoSession.FrameSize];
        Array.Fill(output, (byte)0xa7);
        mosaic.RenderInto(output, 0);
        var actual = MemoryMarshal.Cast<byte, uint>(output.AsSpan());
        var source = MemoryMarshal.Cast<byte, uint>(original.AsSpan());
        for (int y = 0; y < 1080; y++)
            for (int x = 0; x < 1920; x++)
            {
                uint expected = x < 960 || y < 540 ? 0xff000000 : source[(y - 540) * 3840 + (x - 960) * 2];
                if (actual[y * 1920 + x] != expected) Assert.Fail($"Unexpected pixel at {x},{y}");
            }
        mosaic.Reset(3);
        using var concurrent = pool.Rent();
        Assert.NotSame(original, concurrent.Pixels);
        snapshot.Dispose();
        using var recycled = pool.Rent();
        Assert.Same(original, recycled.Pixels);
        Assert.Throws<ObjectDisposedException>(() => frame.Retain());
        mosaic.UpdateFrame(3, generation, recycled, 0);
        mosaic.RenderInto(output, 0);
        Assert.False(actual.ContainsAnyExcept(0xff000000u));
    }

    [Theory]
    [InlineData(8)]
    [InlineData(22)]
    [InlineData(1920)]
    public void Nv12VectorBlocksAndScalarTailsMatchReference(int width)
    {
        const int height = 12;
        var input = new byte[width * height * 4];
        new Random(73).NextBytes(input);
        var output = new byte[width * height * 3 / 2];
        Nv12.Convert(input, output, width, height);
        int chroma = width * height;
        for (int y = 0; y < height; y += 2)
            for (int x = 0; x < width; x += 2)
            {
                int r = 0, g = 0, b = 0;
                for (int j = 0; j < 4; j++)
                {
                    int i = (y + j / 2) * width + x + j % 2;
                    int red = input[i * 4 + 2], green = input[i * 4 + 1], blue = input[i * 4];
                    Assert.Equal(16 + ((2991 * red + 10064 * green + 1016 * blue + 8192) >> 14), output[i]);
                    r += red;
                    g += green;
                    b += blue;
                }
                Assert.Equal(128 + ((-1649 * r - 5547 * g + 7196 * b + 32768) >> 16), output[chroma++]);
                Assert.Equal(128 + ((7196 * r - 6536 * g - 660 * b + 32768) >> 16), output[chroma++]);
            }
    }

    [Fact]
    public async Task RecorderReturnsQueuedAndDroppedFramesOnFailure()
    {
        var pool = new VideoFramePool();
        var frames = new List<VideoFrame>();
        using var start = new ManualResetEventSlim();
        RecordingResult? saved = null;
        var recorder = new Mp4Recorder(Path.Combine(Path.GetTempPath(), $"{Guid.NewGuid():N}.mp4"), 30,
            default, r => saved = r, (_, _, _) =>
            {
                if (!start.Wait(TimeSpan.FromSeconds(10))) throw new TimeoutException();
                return new FailedSink();
            });
        try
        {
            for (int i = 0; i < 6; i++)
            {
                using var frame = pool.Rent();
                frames.Add(frame);
                frame.Pixels[0] = (byte)i;
                recorder.AppendFrame(frame);
            }
            Assert.Same(frames[4].Pixels, frames[5].Pixels);
            Assert.Equal(5, frames.Take(5).Select(f => f.Pixels).Distinct().Count());
        }
        finally
        {
            start.Set();
            await recorder.FinishAsync();
        }
        Assert.Equal("encoder failed", saved?.Error);
        Assert.Equal(2, saved?.Dropped);
        Assert.All(frames, f => Assert.Throws<ObjectDisposedException>(() => f.Retain()));
    }

    private sealed class FailedSink : IVideoSink
    {
        public void Write(byte[] pixels, long timestamp, long duration) => throw new IOException("encoder failed");
        public void Finish() { }
        public void Dispose() { }
    }
}
