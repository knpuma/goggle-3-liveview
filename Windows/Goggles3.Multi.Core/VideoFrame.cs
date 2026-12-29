namespace Goggles3.Core;

// A frame is immutable after publication. Each asynchronous reader retains
// its own reference until the last read (including encoder errors and drops).
public sealed class VideoFrame : IDisposable
{
    private readonly VideoFramePool? pool;
    private int readers = 1;
    public byte[] Pixels { get; }

    internal VideoFrame(byte[] pixels, VideoFramePool? pool = null) => (Pixels, this.pool) = (pixels, pool);

    internal byte[] Export() => pool == null ? Pixels : (byte[])Pixels.Clone();

    public VideoFrame Retain()
    {
        int count;
        do
        {
            count = Volatile.Read(ref readers);
            if (count <= 0) throw new ObjectDisposedException(nameof(VideoFrame));
        } while (Interlocked.CompareExchange(ref readers, count + 1, count) != count);
        return this;
    }

    public void Dispose()
    {
        int remaining = Interlocked.Decrement(ref readers);
        if (remaining == 0) pool?.Return(Pixels);
        else if (remaining < 0) throw new ObjectDisposedException(nameof(VideoFrame));
    }
}

// One exact-size pool per capture or mosaic recording. Keep only a small
// spare set after a burst. All writers overwrite the entire canvas.
internal sealed class VideoFramePool
{
    private readonly Stack<byte[]> free = new(3);

    internal VideoFrame Rent()
    {
        lock (free)
            if (free.TryPop(out var pixels)) return new(pixels, this);
        return new(GC.AllocateUninitializedArray<byte>(FfmpegVideoSession.FrameSize), this);
    }

    internal void Return(byte[] pixels)
    {
        lock (free)
            if (free.Count < 3) free.Push(pixels);
    }
}
