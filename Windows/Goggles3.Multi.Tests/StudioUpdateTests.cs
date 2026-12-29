using System.Net;
using System.Security.Cryptography;
using System.Text.Json;
using Goggles3.Multi;
using Xunit;

public sealed class StudioUpdateTests
{
    private const string X64 = "FPV-Studio-Windows-x64.zip";
    private const string Arm = "FPV-Studio-Windows-arm64.zip";
    private static readonly byte[] Bytes = "PK-test-content"u8.ToArray();
    private static readonly string Digest = "sha256:" + Convert.ToHexStringLower(SHA256.HashData(Bytes));

    private sealed class Handler(Func<Uri, HttpResponseMessage> respond) : HttpMessageHandler
    {
        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken token)
        {
            token.ThrowIfCancellationRequested();
            return Task.FromResult(respond(request.RequestUri!));
        }
    }

    private static object Release(string tag, string name = X64, bool draft = false, bool beta = false,
        string state = "uploaded", string? digest = null, long? size = null) =>
        new
        {
            tag_name = tag, draft, prerelease = beta,
            assets = new[] { new { name, state, size = size ?? Bytes.Length, digest = digest ?? Digest,
                browser_download_url = "https://not-github.invalid/pkg" } }
        };

    private static HttpResponseMessage Releases(params object[] entries) =>
        new(HttpStatusCode.OK) { Content = new StringContent(JsonSerializer.Serialize(entries)) };
    private static HttpResponseMessage Redirect(string target) =>
        new(HttpStatusCode.Found) { Headers = { Location = new Uri(target) } };

    [Fact]
    public async Task OnlyStableCompatibleNewerReleases()
    {
        using var client = new HttpClient(new Handler(_ => Releases(
            Release("v0.9.9"), Release("v0.10.0"), Release("v0.7.0"), Release("v0.8.0", Arm),
            Release("multi-v1.2.0"), Release("v2.0.0-beta"), Release("v1.0.0", draft: true),
            Release("v2.1.0", beta: true), Release("v3.0.0", state: "new"),
            Release("v4.0.0", "../" + X64), Release("v5.0.0/../path"), Release("v6.0.0.1"),
            Release("v7.0.0", "FPV-Studio-Mac-Universal.dmg"), Release("v8.0.0", "Goggle-3-LiveView-Windows-x64.zip"))));
        Assert.Equal("0.10.0", (await StudioUpdate.CheckAsync(architecture: "x64", currentVersion: "0.6.1", client: client))?.Version);
        Assert.Equal("0.8.0", (await StudioUpdate.CheckAsync(architecture: "arm64", currentVersion: "0.6.1", client: client))?.Version);
        Assert.Null(await StudioUpdate.CheckAsync(architecture: "x64", currentVersion: "0.10.0", client: client));
        await Assert.ThrowsAsync<PlatformNotSupportedException>(() => StudioUpdate.CheckAsync(architecture: "../x64", client: client));
    }

    [Fact]
    public async Task LaterPagesParticipateInVersionComparison()
    {
        using var client = new HttpClient(new Handler(uri => uri.Query.EndsWith("page=1", StringComparison.Ordinal)
            ? Releases(Enumerable.Repeat(Release("v0.7.0"), 100).ToArray()) : Releases(Release("v0.8.0"))));
        Assert.Equal("0.8.0", (await StudioUpdate.CheckAsync(architecture: "x64", currentVersion: "0.6.1", client: client))?.Version);
    }

    [Theory]
    [InlineData(0, "sha256:")]
    [InlineData(16, "sha256:0000")]
    [InlineData(16, "md5:invalid")]
    [InlineData(300000000, null)]
    public async Task InvalidMetadataDoesNotDowngradeToEarlierRelease(long size, string? digest)
    {
        using var client = new HttpClient(new Handler(_ => Releases(Release("v0.7.0"), Release("v0.8.0", size: size, digest: digest))));
        await Assert.ThrowsAsync<InvalidDataException>(() => StudioUpdate.CheckAsync(architecture: "x64", currentVersion: "0.6.1", client: client));
    }

    [Fact]
    public async Task FallbackChecksDigestOfExactAssetAfterRateLimit()
    {
        using var client = new HttpClient(new Handler(uri => uri.AbsolutePath switch
        {
            "/repos/knpuma/goggle-3-liveview/releases" => new(HttpStatusCode.TooManyRequests),
            "/knpuma/goggle-3-liveview/releases/latest" => Redirect(StudioUpdate.ReleasesUrl + "/tag/v0.7.0"),
            "/knpuma/goggle-3-liveview/releases/tag/v0.7.0" => new(HttpStatusCode.OK),
            "/knpuma/goggle-3-liveview/releases/expanded_assets/v0.7.0" => new(HttpStatusCode.OK)
            {
                Content = new StringContent($"<clipboard-copy aria-label=\"Copy to clipboard digest for {Arm}\" value=\"{Digest}\"></clipboard-copy>")
            },
            _ => throw new InvalidOperationException()
        }));
        Assert.Equal("0.7.0", (await StudioUpdate.CheckAsync(architecture: "arm64", currentVersion: "0.6.1", client: client))?.Version);
        await Assert.ThrowsAsync<HttpRequestException>(() => StudioUpdate.CheckAsync(architecture: "x64", currentVersion: "0.6.1", client: client));
    }

    [Fact]
    public async Task DownloadValidatesBytesAndRejectsBadDestinations()
    {
        using var api = new HttpClient(new Handler(_ => Releases(Release("v0.7.0"))));
        var update = Assert.IsType<StudioUpdate>(await StudioUpdate.CheckAsync(architecture: "x64", currentVersion: "0.6.1", client: api));
        var folder = Directory.CreateTempSubdirectory("fpv-test-");
        try
        {
            using var good = new HttpClient(new Handler(uri =>
            {
                if (uri.Host == "github.com")
                {
                    Assert.Equal($"{StudioUpdate.ReleasesUrl}/download/v0.7.0/{X64}", uri.AbsoluteUri);
                    return Redirect("https://release-assets.githubusercontent.com/asset");
                }
                return new(HttpStatusCode.OK) { Content = new ByteArrayContent(Bytes) };
            }));
            using var badHash = new HttpClient(new Handler(_ => new(HttpStatusCode.OK) { Content = new ByteArrayContent(new byte[Bytes.Length]) }));
            using var shortFile = new HttpClient(new Handler(_ => new(HttpStatusCode.OK) { Content = new ByteArrayContent(Bytes[..^1]) }));
            using var wrongHost = new HttpClient(new Handler(_ => Redirect("https://github.com.invalid/asset")));
            await Assert.ThrowsAsync<InvalidDataException>(() => update.DownloadAsync(directory: folder.FullName, client: badHash));
            await Assert.ThrowsAsync<InvalidDataException>(() => update.DownloadAsync(directory: folder.FullName, client: shortFile));
            await Assert.ThrowsAsync<HttpRequestException>(() => update.DownloadAsync(directory: folder.FullName, client: wrongHost));
            await Assert.ThrowsAnyAsync<OperationCanceledException>(() => update.DownloadAsync(new CancellationToken(true), folder.FullName, good));
            Assert.Empty(folder.GetFiles());
            string zip = await update.DownloadAsync(directory: folder.FullName, client: good);
            Assert.Equal(folder.FullName, Path.GetDirectoryName(zip));
            Assert.Equal(".zip", Path.GetExtension(zip));
            Assert.Equal(Bytes, await File.ReadAllBytesAsync(zip));
            Assert.Single(folder.GetFiles());
        }
        finally { folder.Delete(recursive: true); }
    }

    [Fact]
    public async Task OptionalLiveCheck()
    {
        if (Environment.GetEnvironmentVariable("LIVEVIEW_NETWORK_TEST") != "1") return;
        _ = await StudioUpdate.CheckAsync(architecture: "x64");
    }
}
