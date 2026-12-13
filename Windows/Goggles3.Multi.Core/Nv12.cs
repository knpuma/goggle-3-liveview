using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace Goggles3.Core;

// Input is top-down BGRA from the live decoder. Encode top-down NV12 directly
// so the MFT cannot interpret RGB scan lines as a bottom-up Windows bitmap.
internal static class Nv12
{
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
            for (int i = row * width; i < end; i += 2)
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

    private static int Red(uint pixel) => (byte)(pixel >> 16);
    private static int Green(uint pixel) => (byte)(pixel >> 8);
    private static int Blue(uint pixel) => (byte)pixel;

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static byte Luma(uint pixel)
        => (byte)(16 + ((2991 * Red(pixel) + 10064 * Green(pixel) + 1016 * Blue(pixel) + 8192) >> 14));
}
