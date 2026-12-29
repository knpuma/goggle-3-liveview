using System.Runtime.Versioning;
using System.Security.Cryptography;
using System.Text;

namespace Goggles3.Core;

public sealed record CaptureDevice(string Id, string Name)
{
    internal const string Prefix = "uvc:";
    public static bool IsCapture(string? id) =>
        id != null && id.Length > Prefix.Length && id.StartsWith(Prefix, StringComparison.OrdinalIgnoreCase);

    [SupportedOSPlatform("windows")]
    public static CaptureDevice[] List() => CaptureSource.Enumerate();

    // Identical USB bridges often advertise the same friendly name. Match by
    // the complete symbolic link, exposing only a short label to the pilot.
    internal static CaptureDevice[] Describe(IEnumerable<(string Link, string Label)> devices)
    {
        var labels = new HashSet<string>();
        return devices.Where(d => !string.IsNullOrWhiteSpace(d.Link))
            .DistinctBy(d => d.Link, StringComparer.OrdinalIgnoreCase)
            .OrderBy(d => d.Link, StringComparer.OrdinalIgnoreCase)
            .Select(d =>
            {
                string key = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(d.Link.ToUpperInvariant())))[..5];
                string tag = key;
                for (int n = 2; !labels.Add(tag); n++) tag = $"{key}-{n}";
                return new CaptureDevice(Prefix + d.Link, $"{tag} · {d.Label.Trim()}");
            }).ToArray();
    }
}
