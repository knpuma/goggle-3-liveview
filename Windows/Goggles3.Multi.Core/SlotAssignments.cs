using System.Globalization;
using Goggles3.Core;

namespace Goggles3.Multi;

public enum RouterAssignment { Ready, InvalidRange, InvalidDestination, Occupied, Duplicate }

public sealed class SlotAssignments
{
    public const int Capacity = 4;
    private readonly string?[] sources = new string?[Capacity];
    private readonly HashSet<string> seen = new(StringComparer.OrdinalIgnoreCase);
    public string? this[int slot] => sources[slot];
    public bool Available(string source, int slot) =>
        !sources.Where((_, index) => index != slot).Any(value => string.Equals(value, source, StringComparison.OrdinalIgnoreCase));
    public void Assign(int slot, string? source)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(slot);
        ArgumentOutOfRangeException.ThrowIfGreaterThanOrEqual(slot, Capacity);
        if (source != null && !Available(source, slot)) throw new InvalidOperationException("This input is already assigned.");
        sources[slot] = source;
    }
    // Preview and commit on the same UI thread as discovery. Revalidate every
    // slot on commit, including devices that appeared while the dialog was open.
    public RouterAssignment PlanRouter(int start, int count, WalksnailAdapter adapter, string address, string firstPort,
        Func<int, bool> isIdle, bool commit, out WalksnailEndpoint[] endpoints)
    {
        endpoints = [];
        if (count is < 2 or > Capacity || start < 0 || start > Capacity - count) return RouterAssignment.InvalidRange;
        if (!WalksnailEndpoint.TryCreate(adapter.Id, address, firstPort, out var first) ||
            first.Address.Equals(adapter.LocalAddress) || first.Port + count - 1 > ushort.MaxValue)
            return RouterAssignment.InvalidDestination;

        var planned = new WalksnailEndpoint[count];
        for (int i = 0; i < count; i++)
        {
            int slot = start + i;
            if (sources[slot] != null || !isIdle(slot)) return RouterAssignment.Occupied;
            string port = (first.Port + i).ToString(CultureInfo.InvariantCulture);
            if (!WalksnailEndpoint.TryCreate(adapter.Id, address, port, out var endpoint)) return RouterAssignment.InvalidDestination;
            if (!Available(endpoint.Id, slot)) return RouterAssignment.Duplicate;
            planned[i] = endpoint;
        }
        if (commit)
            for (int i = 0; i < count; i++) sources[start + i] = planned[i].Id;
        endpoints = planned;
        return RouterAssignment.Ready;
    }

    public void Discover(IEnumerable<string> present)
    {
        foreach (string id in present)
        {
            // Only auto-assign DJI. Cameras and Wi-Fi routes require explicit selection.
            if (CaptureDevice.IsCapture(id) || WalksnailEndpoint.IsWifi(id) || !seen.Add(id)) continue;
            if (sources.Any(value => string.Equals(value, id, StringComparison.OrdinalIgnoreCase))) continue;
            int slot = Array.FindIndex(sources, source => source == null);
            if (slot >= 0) sources[slot] = id;
        }
    }
}
