using System.Runtime.InteropServices;

namespace Goggles3.Multi;

internal static class StudioPixels
{
    // Only load the bundled library, never the current directory or PATH.
    // Keep the module loaded for the process lifetime, including concurrent encoders.
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate int Tile([In] byte[] src, nuint srcLength, [In, Out] byte[] dst,
        nuint dstLength, nuint stride, uint slot, uint average);

    private static readonly Tile? Native = Load();

    internal static bool Available => Native != null;

    private static Tile? Load()
    {
        string file = OperatingSystem.IsWindows() ? "StudioPixels.dll" : "libStudioPixels.dylib";
        if (!NativeLibrary.TryLoad(Path.Combine(AppContext.BaseDirectory, file), out var handle)) return null;
        if (NativeLibrary.TryGetExport(handle, "fpv_tile", out var function))
            return Marshal.GetDelegateForFunctionPointer<Tile>(function);
        NativeLibrary.Free(handle);
        return null;
    }

    internal static bool TryDraw(byte[] source, byte[] canvas, int slot) =>
        !ReferenceEquals(source, canvas) && Native?.Invoke(source, (nuint)source.Length,
            canvas, (nuint)canvas.Length, 1920 * 4, (uint)slot, 0) == 1;
}

// One instance per recording worker. Compare only frames with the same number
// of live pilots. Neither path draws extra frames during the measurement.
internal sealed class TileChoice
{
    private const int Samples = 11;
    private readonly long[] managed = new long[Samples], native = new long[Samples];
    private int count, pilots;
    internal bool Measuring { get; private set; } = true;
    internal bool UseNative { get; private set; }

    internal void Observe(int visible, long elapsed)
    {
        if (!Measuring || visible == 0) return;
        if (pilots != visible)
        {
            pilots = visible;
            count = 0;
            UseNative = false;
            return;
        }
        // Warm both implementations before sampling. The median ignores isolated stalls.
        if (count >= 2) (UseNative ? native : managed)[count / 2 - 1] = elapsed;
        UseNative = !UseNative;
        if (++count < 2 * (Samples + 1)) return;
        Array.Sort(managed);
        Array.Sort(native);
        UseNative = native[Samples / 2] < managed[Samples / 2];
        Measuring = false;
    }
}
