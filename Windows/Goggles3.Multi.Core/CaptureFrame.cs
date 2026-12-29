using System.Numerics;
using System.Runtime.InteropServices;

namespace Goggles3.Core;

// Input is BGRX from Media Foundation. The studio pipeline uses a fixed
// 1920 × 1080 BGRX canvas for preview, OBS, snapshots, MP4 and the mixer.
internal sealed class CaptureFrame
{
    private const int TargetWidth = FfmpegVideoSession.Width, TargetHeight = FfmpegVideoSession.Height;
    private readonly int width, height, outputWidth, outputHeight, left, top;
    private readonly int[] row, columns;
    private int DefaultStride { get; }
    internal byte[] CopyPacked(nint address, int length, byte[]? pixels = null) =>
        Copy(address, length, DefaultStride < 0 ? (1L - height) * DefaultStride : 0, DefaultStride, pixels);

    internal CaptureFrame(int width, int height, int stride, int pixelWidth, int pixelHeight)
    {
        if (width is < 1 or > 8192 || height is < 1 or > 4320)
            throw new InvalidDataException("Invalid video dimensions.");
        this.width = width;
        this.height = height;
        DefaultStride = stride == 0 ? -width * 4 : stride;
        double aspect = (double)width / height;
        if (pixelWidth > 0 && pixelHeight > 0 && pixelWidth != pixelHeight)
            aspect *= (double)pixelWidth / pixelHeight;
        else if (width is 704 or 720 && height is 480 or 576)
            aspect = 4.0 / 3; // PAL/NTSC bridges often omit non-square pixel metadata.
        outputWidth = (int)Math.Clamp(Math.Round(TargetHeight * aspect), 1, TargetWidth);
        outputHeight = (int)Math.Clamp(Math.Round(TargetWidth / aspect), 1, TargetHeight);
        left = (TargetWidth - outputWidth) / 2;
        top = (TargetHeight - outputHeight) / 2;
        row = new int[width];
        columns = Enumerable.Range(0, outputWidth).Select(x => x * width / outputWidth).ToArray();
    }

    internal byte[] Copy(nint address, int length, long offset, int pitch, byte[]? pixels = null)
    {
        long end = offset + (height - 1L) * pitch;
        if (address == 0 || Math.Abs((long)pitch) < width * 4 || offset < 0 || offset > length - width * 4L
            || end < 0 || end > length - width * 4L)
            throw new InvalidDataException("The capture device returned an incomplete video frame.");

        pixels ??= GC.AllocateUninitializedArray<byte>(FfmpegVideoSession.FrameSize);
        if (pixels.Length != FfmpegVideoSession.FrameSize) throw new ArgumentException("Expected 1920x1080 BGRX.", nameof(pixels));
        if (width == TargetWidth && height == TargetHeight && outputWidth == width && outputHeight == height
            && pitch == width * 4)
        {
            Marshal.Copy(address + (int)offset, pixels, 0, pixels.Length);
            return pixels;
        }
        var canvas = MemoryMarshal.Cast<byte, int>(pixels.AsSpan());
        const int black = unchecked((int)0xff000000);
        canvas[..(top * TargetWidth)].Fill(black);
        canvas[((top + outputHeight) * TargetWidth)..].Fill(black);
        int previous = -1;
        for (int y = 0; y < outputHeight; y++)
        {
            int source = y * height / outputHeight;
            int destination = (top + y) * TargetWidth + left;
            if (outputWidth != TargetWidth)
            {
                var line = canvas.Slice(destination - left, TargetWidth);
                line[..left].Fill(black);
                line[(left + outputWidth)..].Fill(black);
            }
            if (source == previous)
                canvas.Slice(destination - TargetWidth, outputWidth).CopyTo(canvas[destination..]);
            else
            {
                nint scanline = address + (int)(offset + source * (long)pitch);
                if (width == outputWidth) Marshal.Copy(scanline, pixels, destination * 4, width * 4);
                else
                {
                    Marshal.Copy(scanline, row, 0, width);
                    var target = canvas.Slice(destination, outputWidth);
                    // PAL/NTSC 720 → 1440 preserves the original 4:3 geometry.
                    if (outputWidth == 2 * width)
                    {
                        var pairs = MemoryMarshal.Cast<int, ulong>(target);
                        int x = 0;
                        if (Vector.IsHardwareAccelerated)
                        {
                            var input = MemoryMarshal.Cast<int, uint>(row.AsSpan());
                            for (; x <= width - Vector<uint>.Count; x += Vector<uint>.Count)
                            {
                                Vector.Widen(new Vector<uint>(input[x..]), out var low, out var high);
                                (low | (low << 32)).CopyTo(pairs[x..]);
                                (high | (high << 32)).CopyTo(pairs[(x + Vector<ulong>.Count)..]);
                            }
                        }
                        for (; x < width; x++) pairs[x] = (uint)row[x] * 0x100000001UL;
                    }
                    else if (outputWidth * 2 == width * 3)
                    {
                        // 1280 → 1920 maps each pair (A, B) to (A, A, B).
                        for (int x = 0, index = 0; x < width; x += 2, index += 3)
                        {
                            target[index] = target[index + 1] = row[x];
                            target[index + 2] = row[x + 1];
                        }
                    }
                    else
                        for (int x = 0; x < target.Length; x++) target[x] = row[columns[x]];
                }
            }
            previous = source;
        }
        return pixels;
    }
}
