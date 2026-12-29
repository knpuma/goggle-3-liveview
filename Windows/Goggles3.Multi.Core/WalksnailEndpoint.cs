using System.Diagnostics.CodeAnalysis;
using System.Globalization;
using System.Net;
using System.Net.NetworkInformation;
using System.Net.Sockets;
using System.Runtime.Versioning;

namespace Goggles3.Core;

public sealed record WalksnailAdapter(Guid Id, string Name, int Index, IPAddress LocalAddress, bool Wireless)
{
    [SupportedOSPlatform("windows")]
    public static WalksnailAdapter[] List()
    {
        var result = new List<WalksnailAdapter>();
        foreach (var nic in NetworkInterface.GetAllNetworkInterfaces())
        {
            if (nic.OperationalStatus != OperationalStatus.Up ||
                nic.NetworkInterfaceType is not (NetworkInterfaceType.Wireless80211 or NetworkInterfaceType.Ethernet) ||
                !Guid.TryParse(nic.Id, out var id) || !nic.Supports(NetworkInterfaceComponent.IPv4)) continue;
            try
            {
                var ip = nic.GetIPProperties();
                int index = ip.GetIPv4Properties()?.Index ?? 0;
                var local = ip.UnicastAddresses.FirstOrDefault(a => a.Address.AddressFamily == AddressFamily.InterNetwork &&
                    a.DuplicateAddressDetectionState == DuplicateAddressDetectionState.Preferred &&
                    WalksnailEndpoint.IsPrivate(a.Address));
                if (index > 0 && local != null)
                    result.Add(new(id, nic.Name, index, local.Address, nic.NetworkInterfaceType == NetworkInterfaceType.Wireless80211));
            }
            catch (NetworkInformationException) { } // Device removed during enumeration.
        }
        return result.OrderByDescending(a => a.Wireless).ThenBy(a => a.Name).ToArray();
    }
}

public sealed record WalksnailEndpoint
{
    private const string Prefix = "walksnail-wifi:";
    public const string DefaultAddress = "192.168.42.1", DefaultPort = "554";
    public Guid AdapterId { get; }
    public IPAddress Address { get; }
    public int Port { get; }
    public string Host => Port == 554 ? Address.ToString() : $"{Address}:{Port}";
    public string Id => $"{Prefix}{AdapterId:N}@{Host}";

    private WalksnailEndpoint(Guid adapterId, IPAddress address, int port) =>
        (AdapterId, Address, Port) = (adapterId, address, port);

    public static bool IsWifi(string? source) => source?.StartsWith(Prefix, StringComparison.OrdinalIgnoreCase) == true;

    internal static bool IsPrivate(IPAddress address) => address.GetAddressBytes() is
        [10, _, _, _] or [172, >= 16 and <= 31, _, _] or [192, 168, _, _];

    public static bool TryCreate(Guid adapterId, string address, string port, [NotNullWhen(true)] out WalksnailEndpoint? endpoint)
    {
        endpoint = null;
        if (adapterId == Guid.Empty || !IPAddress.TryParse(address, out var ip) || ip.ToString() != address || !IsPrivate(ip) ||
            !ushort.TryParse(port, NumberStyles.None, CultureInfo.InvariantCulture, out var number) || number == 0) return false;
        endpoint = new(adapterId, ip, number);
        return true;
    }

    public WalksnailAdapter? Resolve(IEnumerable<WalksnailAdapter> adapters) =>
        adapters.FirstOrDefault(a => a.Id == AdapterId && !a.LocalAddress.Equals(Address));

    [SupportedOSPlatform("windows")]
    internal async Task ReceiveAsync(WalksnailAdapter adapter, Func<ReadOnlyMemory<byte>, CancellationToken, ValueTask> submit,
        CancellationToken token)
    {
        // Indices can be reused on hotplug. Check the stable adapter ID, IP and current index before each connection.
        if (Resolve(WalksnailAdapter.List()) != adapter)
            throw new IOException("Wi-Fi adapter changed or unavailable.");
        using var socket = new Socket(AddressFamily.InterNetwork, SocketType.Stream, ProtocolType.Tcp) { NoDelay = true };
        // IP_UNICAST_IF takes an interface index in network byte order. Binding the address alone
        // is ambiguous when two goggles hand out the same DHCP lease on separate adapters.
        const SocketOptionName unicastInterface = (SocketOptionName)31;
        socket.SetSocketOption(SocketOptionLevel.IP, unicastInterface, IPAddress.HostToNetworkOrder(adapter.Index));
        socket.Bind(new IPEndPoint(adapter.LocalAddress, 0));
        using (var timeout = CancellationTokenSource.CreateLinkedTokenSource(token))
        {
            timeout.CancelAfter(TimeSpan.FromSeconds(5));
            try { await socket.ConnectAsync(new IPEndPoint(Address, Port), timeout.Token).ConfigureAwait(false); }
            catch (OperationCanceledException) when (!token.IsCancellationRequested)
            {
                throw new TimeoutException("RTSP connection timed out.");
            }
        }
        using var transport = new NetworkStream(socket);
        await WalksnailRtsp.ReceiveAsync(transport, Host, submit, token).ConfigureAwait(false);
    }
}
