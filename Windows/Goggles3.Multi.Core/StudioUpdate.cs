using System.Net;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;

namespace Goggles3.Multi;

/// Checks stable releases of the unified Windows app. Downloading never extracts or launches a package.
public sealed class StudioUpdate
{
    public const string CurrentVersion = "0.6.1";
    private const string Repository = "knpuma/goggle-3-liveview";
    public const string ReleasesUrl = "https://github.com/" + Repository + "/releases";
    private const long MaxBytes = 256L * 1024 * 1024;
    private static readonly HttpClient Github = new(new HttpClientHandler
    {
        AllowAutoRedirect = false,
        UseCookies = false
    });
    private readonly byte[] sha256;
    public string Version { get; }
    public string Name { get; }
    public long? Size { get; }

    private StudioUpdate(System.Version version, string name, long? size, string? digest)
    {
        Version = version.ToString();
        Name = name;
        Size = size;
        if (size is <= 0 or > MaxBytes || digest is not { Length: 71 } ||
            !digest.StartsWith("sha256:", StringComparison.Ordinal) || !digest[7..].All(Uri.IsHexDigit))
            throw new InvalidDataException("Invalid package size or SHA-256.");
        sha256 = Convert.FromHexString(digest.AsSpan(7));
    }

    private static System.Version? Parse(string version) =>
        System.Version.TryParse(version, out var value) && value.Build >= 0 && value.Revision < 0 &&
        value.ToString() == version ? value : null;

    public static async Task<StudioUpdate?> CheckAsync(CancellationToken token = default, string? architecture = null,
        string currentVersion = CurrentVersion, HttpClient? client = null)
    {
        architecture ??= RuntimeInformation.ProcessArchitecture.ToString().ToLowerInvariant();
        if (architecture is not ("arm64" or "x64")) throw new PlatformNotSupportedException();
        var name = $"FPV-Studio-Windows-{architecture}.zip";
        var installed = Parse(currentVersion) ?? throw new ArgumentException("Expected major.minor.patch.", nameof(currentVersion));
        client ??= Github;
        using var timeout = CancellationTokenSource.CreateLinkedTokenSource(token);
        timeout.CancelAfter(TimeSpan.FromSeconds(35));
        token = timeout.Token;

        var best = installed;
        JsonElement selected = default;
        for (int page = 1; page <= 10; page++)
        {
            string url = $"https://api.github.com/repos/{Repository}/releases?per_page=100&page={page}";
            using var response = await GetAsync(client, url, "api.github.com", token).ConfigureAwait(false);
            if (response.StatusCode is HttpStatusCode.Forbidden or HttpStatusCode.TooManyRequests)
                return await LatestAsync(client, name, installed, token).ConfigureAwait(false);
            response.EnsureSuccessStatusCode();
            await response.Content.LoadIntoBufferAsync(12 * 1024 * 1024, token).ConfigureAwait(false);
            using var json = JsonDocument.Parse(await response.Content.ReadAsByteArrayAsync(token).ConfigureAwait(false));
            var rows = json.RootElement;
            if (page == 1 && rows.GetArrayLength() == 0) throw new HttpRequestException("Empty release list.");
            foreach (var release in rows.EnumerateArray())
            {
                if (release.GetProperty("draft").GetBoolean() || release.GetProperty("prerelease").GetBoolean()) continue;
                string? tag = release.GetProperty("tag_name").GetString();
                if (tag is not ['v', ..] || Parse(tag[1..]) is not { } version || version <= best) continue;
                foreach (var asset in release.GetProperty("assets").EnumerateArray())
                {
                    if (asset.GetProperty("name").GetString() != name || asset.GetProperty("state").GetString() != "uploaded") continue;
                    selected = asset.Clone();
                    best = version;
                    break;
                }
            }
            if (rows.GetArrayLength() == 100) continue;
            if (best == installed) return null;
            return new StudioUpdate(best, name, selected.GetProperty("size").GetInt64(),
                selected.TryGetProperty("digest", out var hash) ? hash.GetString() : null);
        }
        throw new HttpRequestException("Incomplete release list.");
    }

    // Shared connections can exhaust GitHub's anonymous REST quota. The fallback
    // accepts only the stable latest release and its own per-asset digest.
    private static async Task<StudioUpdate?> LatestAsync(HttpClient client, string name, System.Version installed, CancellationToken token)
    {
        using var latest = await GetAsync(client, ReleasesUrl + "/latest", "github.com", token).ConfigureAwait(false);
        latest.EnsureSuccessStatusCode();
        string? address = latest.RequestMessage?.RequestUri?.AbsoluteUri;
        const string prefix = ReleasesUrl + "/tag/v";
        if (address == null || !address.StartsWith(prefix, StringComparison.Ordinal) || Parse(address[prefix.Length..]) is not { } version)
            throw new HttpRequestException("Unable to confirm latest release.");
        if (version <= installed) return null;
        using var assets = await GetAsync(client, $"{ReleasesUrl}/expanded_assets/v{version}", "github.com", token).ConfigureAwait(false);
        assets.EnsureSuccessStatusCode();
        await assets.Content.LoadIntoBufferAsync(4 * 1024 * 1024, token).ConfigureAwait(false);
        var html = await assets.Content.ReadAsStringAsync(token).ConfigureAwait(false);
        foreach (var line in html.Split('\n'))
        {
            if (!line.Contains($"aria-label=\"Copy to clipboard digest for {name}\"", StringComparison.Ordinal)) continue;
            var index = line.IndexOf("value=\"sha256:", StringComparison.Ordinal);
            if (index >= 0 && line.Length > index + 78 && line[index + 78] == '"')
                return new StudioUpdate(version, name, null, line.Substring(index + 7, 71));
        }
        throw new HttpRequestException("Rate limited. Could not confirm a compatible Windows package.");
    }

    private static async Task<HttpResponseMessage> GetAsync(HttpClient client, string url, string host, CancellationToken token, bool download = false)
    {
        var uri = new Uri(url);
        for (int i = 0; i < 5; i++)
        {
            token.ThrowIfCancellationRequested();
            if (uri.Scheme != "https" || !uri.IsDefaultPort || uri.UserInfo.Length != 0 ||
                (uri.Host != host && !(download && uri.Host is "release-assets.githubusercontent.com" or "objects.githubusercontent.com")))
                throw new HttpRequestException("Unexpected release host.");
            using var request = new HttpRequestMessage(HttpMethod.Get, uri);
            request.Headers.UserAgent.ParseAdd("FPVStudio/" + CurrentVersion);
            var response = await client.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, token).ConfigureAwait(false);
            response.RequestMessage ??= request;
            if (response.RequestMessage.RequestUri != uri)
            {
                response.Dispose();
                throw new HttpRequestException("Unexpected automatic redirect.");
            }
            if ((int)response.StatusCode is not (301 or 302 or 303 or 307 or 308)) return response;
            using (response)
            {
                var location = response.Headers.Location ?? throw new HttpRequestException("Missing redirect.");
                uri = new Uri(uri, location);
            }
        }
        throw new HttpRequestException("Too many redirects.");
    }

    public async Task<string> DownloadAsync(CancellationToken token = default, string? directory = null, HttpClient? client = null)
    {
        token.ThrowIfCancellationRequested();
        directory ??= DownloadsDirectory();
        if (!Path.IsPathFullyQualified(directory)) throw new ArgumentException("Expected an absolute path.", nameof(directory));
        using var timeout = CancellationTokenSource.CreateLinkedTokenSource(token);
        timeout.CancelAfter(TimeSpan.FromMinutes(5));
        token = timeout.Token;
        string url = $"{ReleasesUrl}/download/v{Version}/{Name}";
        using var response = await GetAsync(client ?? Github, url, "github.com", token, download: true).ConfigureAwait(false);
        response.EnsureSuccessStatusCode();
        var length = response.Content.Headers.ContentLength;
        if (response.StatusCode != HttpStatusCode.OK || length is <= 0 or > MaxBytes ||
            (Size.HasValue && length.HasValue && Size != length)) throw new InvalidDataException("Invalid download size.");
        await using var source = await response.Content.ReadAsStreamAsync(token).ConfigureAwait(false);
        Directory.CreateDirectory(directory);
        var id = Guid.NewGuid().ToString("N");
        string path = Path.Combine(directory, $"{Path.GetFileNameWithoutExtension(Name)}-{Version}-{id[..8]}.zip");
        string partial = Path.Combine(directory, id + ".partial");
        using var hash = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
        var file = new FileStream(partial, FileMode.CreateNew, FileAccess.Write, FileShare.None, 65536, FileOptions.Asynchronous);
        try
        {
            await using (file.ConfigureAwait(false))
            {
                var buffer = new byte[65536];
                long total = 0;
                int count;
                while ((count = await source.ReadAsync(buffer, token).ConfigureAwait(false)) != 0)
                {
                    total += count;
                    if (total > (Size ?? length ?? MaxBytes)) throw new InvalidDataException("Oversized download.");
                    hash.AppendData(buffer, 0, count);
                    await file.WriteAsync(buffer.AsMemory(0, count), token).ConfigureAwait(false);
                }
                if (total == 0 || total != (Size ?? length ?? total) || !CryptographicOperations.FixedTimeEquals(hash.GetHashAndReset(), sha256))
                    throw new InvalidDataException("The ZIP did not match its release digest.");
            }
            // Preserve Windows Internet-zone handling for files downloaded outside a browser.
            if (OperatingSystem.IsWindows())
                await File.WriteAllTextAsync(partial + ":Zone.Identifier", "[ZoneTransfer]\r\nZoneId=3\r\n", Encoding.ASCII, token).ConfigureAwait(false);
            token.ThrowIfCancellationRequested();
            File.Move(partial, path);
            return path;
        }
        finally { File.Delete(partial); }
    }

    private static string DownloadsDirectory()
    {
        if (!OperatingSystem.IsWindows()) return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Downloads");
        Guid downloads = new("374DE290-123F-4565-9164-39C4925E467B");
        int result = SHGetKnownFolderPath(in downloads, 0, IntPtr.Zero, out IntPtr folder);
        try
        {
            Marshal.ThrowExceptionForHR(result);
            return Marshal.PtrToStringUni(folder) ?? throw new DirectoryNotFoundException("Downloads");
        }
        finally { Marshal.FreeCoTaskMem(folder); }
    }

    [DllImport("shell32.dll", ExactSpelling = true)]
    private static extern int SHGetKnownFolderPath(in Guid folderId, uint flags, IntPtr token, out IntPtr folder);
}
