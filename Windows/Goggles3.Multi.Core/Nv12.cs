using System.Runtime.Intrinsics;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace Goggles3.Core;

// Input is top-down BGRA from the live decoder. Encode top-down NV12 directly
// so the MFT cannot interpret RGB scan lines as a bottom-up Windows bitmap.
internal static class Nv12
{
    // The MF buffer must remain locked for this synchronous call. The unmanaged
    // span is scoped here and never stored or handed to a background task.
    internal static unsafe void WriteLocked(ReadOnlySpan<byte> bgra, nint address, int capacity, int width, int height)
    {
        int length = checked(width * height * 3 / 2);
        if (address == 0 || capacity < length || width <= 0 || height <= 0)
            throw new ArgumentException("Invalid encoder buffer.");
        Convert(bgra, new Span<byte>((void*)address, length), width, height);
    }

    internal static void Convert(ReadOnlySpan<byte> bgra, Span<byte> destination, int width, int height)
    {
        if (width <= 0 || height <= 0 || (width & 1) != 0 || (height & 1) != 0)
            throw new ArgumentException("NV12 requires positive even dimensions.");
        int size = checked(width * height);
        if (bgra.Length != checked(size * 4) || destination.Length != size + size / 2)
            throw new ArgumentException("Incorrect frame buffer length.");

        ReadOnlySpan<uint> source = MemoryMarshal.Cast<byte, uint>(bgra);
        int chroma = size;
        for (int row = 0; row < height; row += 2)
        {
            int end = (row + 1) * width;
            int i = row * width;
            // Each vector covers four chroma samples and both 8-pixel rows.
            // Retain full signed precision until the same final rounding as the scalar tail.
            if (Vector128.IsHardwareAccelerated && BitConverter.IsLittleEndian)
                for (; i <= end - 8; i += 8)
                {
                    ConvertRow(source[i..], destination[i..], out var r0, out var g0, out var b0);
                    ConvertRow(source[(i + width)..], destination[(i + width)..], out var r1, out var g1, out var b1);
                    var red = r0 + r1;
                    var green = g0 + g1;
                    var blueSum = b0 + b1;
                    var bias = Vector128.Create((128 << 16) + 32768);
                    var u = (bias - red * 1649 - green * 5547 + blueSum * 7196) >> 16;
                    var v = (bias + red * 7196 - green * 6536 - blueSum * 660) >> 16;
                    Vector128.Narrow(u | (v << 8), Vector128<int>.Zero).AsByte().GetLower().CopyTo(destination[chroma..]);
                    chroma += 8;
                }
            for (; i < end; i += 2)
            {
                uint a = source[i], b = source[i + 1], c = source[i + width], d = source[i + width + 1];
                destination[i] = Luma(a);
                destination[i + 1] = Luma(b);
                destination[i + width] = Luma(c);
                destination[i + width + 1] = Luma(d);

                // BT.709 limited range, 14-bit fixed point. Average the
                // entire 2x2 block before rounding its shared Cb and Cr.
                int r = Red(a) + Red(b) + Red(c) + Red(d);
                int g = Green(a) + Green(b) + Green(c) + Green(d);
                int blue = Blue(a) + Blue(b) + Blue(c) + Blue(d);
                destination[chroma++] = (byte)(128 + ((-1649 * r - 5547 * g + 7196 * blue + 32768) >> 16));
                destination[chroma++] = (byte)(128 + ((7196 * r - 6536 * g - 660 * blue + 32768) >> 16));
            }
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static void ConvertRow(ReadOnlySpan<uint> source, Span<byte> luma,
        out Vector128<int> red, out Vector128<int> green, out Vector128<int> blue)
    {
        var first = Vector128.Create(source).AsUInt64();
        var last = Vector128.Create(source[4..]).AsUInt64();
        var even = Vector128.Narrow(first, last).AsInt32();
        var odd = Vector128.Narrow(first >> 32, last >> 32).AsInt32();
        var mask = Vector128.Create(255);
        var re = (even >> 16) & mask;
        var ro = (odd >> 16) & mask;
        var ge = (even >> 8) & mask;
        var go = (odd >> 8) & mask;
        var be = even & mask;
        var bo = odd & mask;
        red = re + ro;
        green = ge + go;
        blue = be + bo;
        var bias = Vector128.Create((16 << 14) + 8192);
        var y0 = (bias + re * 2991 + ge * 10064 + be * 1016) >> 14;
        var y1 = (bias + ro * 2991 + go * 10064 + bo * 1016) >> 14;
        Vector128.Narrow(y0 | (y1 << 8), Vector128<int>.Zero).AsByte().GetLower().CopyTo(luma);
    }

    private static int Red(uint pixel) => (byte)(pixel >> 16);
    private static int Green(uint pixel) => (byte)(pixel >> 8);
    private static int Blue(uint pixel) => (byte)pixel;

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static byte Luma(uint pixel)
        => (byte)(16 + ((2991 * Red(pixel) + 10064 * Green(pixel) + 1016 * Blue(pixel) + 8192) >> 14));
}
