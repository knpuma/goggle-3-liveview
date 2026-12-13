using System.Diagnostics;

namespace Goggles3.Core;

// One cache per pilot. Parse Annex B across arbitrary packet boundaries so
// trimming the ring never loses the SPS/PPS needed by its first keyframe.
internal sealed class InstantReplay(int maxBytes = 61 * 1024 * 1024)
{
    private sealed record Slice(long Captured, byte[] Payload, bool First, byte[]? Sps, byte[]? Pps)
    {
        public int Size => Payload.Length + (Sps?.Length ?? 0) + (Pps?.Length ?? 0);
    }

    private readonly Queue<Slice> slices = [];
    private readonly MemoryStream pending = new();
    private static readonly byte[] Prefix = [0, 0, 0, 1];
    private byte[]? sps, pps;
    private bool inUnit;
    private int zeros, retained, saving;
    private long started;

    internal void Append(ReadOnlySpan<byte> bytes, long? now = null)
    {
        long captured = now ?? Stopwatch.GetTimestamp();
        lock (slices)
        {
            int segment = 0;
            for (int i = 0; i < bytes.Length; i++)
            {
                if (bytes[i] == 1 && zeros >= 2)
                {
                    AppendPart(bytes[segment..i]);
                    if (inUnit) CompleteUnit();
                    pending.SetLength(0);
                    pending.Write(Prefix);
                    started = captured;
                    inUnit = true;
                    segment = i + 1;
                }
                zeros = bytes[i] == 0 ? Math.Min(3, zeros + 1) : 0;
            }
            AppendPart(bytes[segment..]);
            Trim(captured);
        }
    }

    private void AppendPart(ReadOnlySpan<byte> bytes)
    {
        // A missing start code or a damaged stream must not grow the cache.
        if (pending.Length + bytes.Length > 2 * 1024 * 1024) inUnit = false;
        if (inUnit) pending.Write(bytes);
    }

    private void CompleteUnit()
    {
        var bytes = pending.GetBuffer().AsSpan(0, (int)pending.Length).TrimEnd((byte)0);
        if (bytes.Length < 6 || (bytes[4] & 128) != 0) return;
        int kind = bytes[4] & 31;
        if (kind == 7) { sps = bytes.Length <= 4096 ? bytes.ToArray() : null; return; }
        if (kind == 8) { pps = bytes.Length <= 4096 ? bytes.ToArray() : null; return; }
        if (kind is not (1 or 5)) return;
        bool first = (bytes[5] & 128) != 0; // first_mb_in_slice == 0 (Exp-Golomb)
        bool key = kind == 5 && first && sps != null && pps != null;
        var slice = new Slice(started, bytes.ToArray(), first, key ? sps : null, key ? pps : null);
        slices.Enqueue(slice);
        retained += slice.Size;
    }

    private void Trim(long now)
    {
        while (slices.TryPeek(out var first) && (retained > maxBytes || slices.Count > 32768 ||
            Stopwatch.GetElapsedTime(first.Captured, now).TotalSeconds > 30))
            retained -= slices.Dequeue().Size;
    }

    internal byte[][] Snapshot(long? now = null)
    {
        Slice[] copy;
        lock (slices)
        {
            Trim(now ?? Stopwatch.GetTimestamp());
            copy = slices.ToArray();
        }
        int start = Array.FindIndex(copy, s => s.Sps != null);
        // Ending before the newest picture excludes incomplete multi-slice frames.
        int end = Array.FindLastIndex(copy, s => s.First);
        if (start < 0 || end <= start) throw new InvalidOperationException("Waiting for a complete keyframe.");
        var chunks = new List<byte[]>();
        for (int i = start; i < end; i++)
        {
            var item = copy[i];
            if (item.Sps != null) { chunks.Add(item.Sps); chunks.Add(item.Pps!); }
            chunks.Add(item.Payload);
        }
        return chunks.ToArray();
    }

    internal async Task SaveAsync(string ffmpeg, string path)
    {
        if (Interlocked.Exchange(ref saving, 1) != 0) throw new InvalidOperationException("Replay export in progress.");
        try
        {
            var chunks = Snapshot();
            string temp = Path.Combine(Path.GetDirectoryName(path)!, $".{Guid.NewGuid():N}.replay.mp4");
            using var mux = FfmpegVideoSession.CreateProcess(ffmpeg, ["-hide_banner", "-loglevel", "error",
                "-framerate", "60", "-f", "h264", "-i", "pipe:0", "-an", "-c:v", "copy", "-f", "mp4", "-n", temp]);
            using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(45));
            mux.Start();
            try
            {
                string? failure = null;
                var errors = FfmpegVideoSession.DrainErrorsAsync(mux, line => failure = line);
                await using (var input = new BufferedStream(mux.StandardInput.BaseStream, 65536))
                {
                    foreach (var chunk in chunks) await input.WriteAsync(chunk, timeout.Token).ConfigureAwait(false);
                }
                await mux.WaitForExitAsync(timeout.Token).ConfigureAwait(false);
                await errors.ConfigureAwait(false);
                if (mux.ExitCode != 0 || new FileInfo(temp).Length == 0)
                    throw new IOException(failure ?? "Could not save replay.");
                File.Move(temp, path);
            }
            finally
            {
                FfmpegVideoSession.StopProcess(mux);
                try { File.Delete(temp); } catch (IOException) { }
            }
        }
        finally { Volatile.Write(ref saving, 0); }
    }
}
