using System.Buffers.Binary;
using System.Diagnostics;
using System.Net;
using System.Text;

namespace Goggles3.Core;

/// One RTSP 1.0 session per selected network route. The caller owns the
/// interface-bound transport. No second socket or server-directed redirect.
public static class WalksnailRtsp
{
    public static Task ReceiveAsync(Stream transport, string host,
        Func<ReadOnlyMemory<byte>, CancellationToken, ValueTask> submit, CancellationToken token)
    {
        string[] fields = host.Split(':');
        if (fields.Length > 2 || !IPAddress.TryParse(fields[0], out var address) ||
            address.ToString() != fields[0] || (fields.Length == 2 &&
            (!ushort.TryParse(fields[1], out ushort port) || port == 0 || port.ToString() != fields[1])))
            throw new ArgumentException("Expected an IPv4 address and optional RTSP port.", nameof(host));
        return new Client(transport, $"rtsp://{host}").RunAsync(submit, token);
    }

    private sealed class Client(Stream transport, string origin)
    {
        private const int IdleMilliseconds = 10_000;
        private readonly byte[] buffer = new byte[128 * 1024];
        private int start, end, sequence;
        private string? session;
        private readonly string url = origin + "/live.ch01";
        private string aggregate = origin + "/live.ch01";

        public async Task RunAsync(Func<ReadOnlyMemory<byte>, CancellationToken, ValueTask> submit, CancellationToken token)
        {
            using var timeout = CancellationTokenSource.CreateLinkedTokenSource(token);
            var active = timeout.Token;
            try
            {
                timeout.CancelAfter(IdleMilliseconds);
                await Request("DESCRIBE", url, "Accept: application/sdp\r\n", active);
                var description = await Response(active);
                var track = VideoTrack.Parse(description.Body);
                string baseUrl = Target(url, description.Header("Content-Base"));
                aggregate = Target(baseUrl, track.Aggregate);
                string media = Target(baseUrl, track.Control);
                timeout.CancelAfter(IdleMilliseconds);
                await Request("SETUP", media, "Transport: RTP/AVP/TCP;unicast;interleaved=0-1\r\n", active);
                var setup = await Response(active);
                string[] info = setup.Header("Session").Split(';', StringSplitOptions.TrimEntries);
                if (info[0].Length is 0 or > 256 || info[0].Any(c => c is < '!' or > '~'))
                    throw new InvalidDataException("Invalid RTSP session.");
                session = info[0];
                int keepAlive = 15;
                if (int.TryParse(Parameter(info, "timeout"), out int seconds) && seconds > 0)
                    keepAlive = Math.Clamp(seconds / 2, 1, keepAlive);
                string[] channels = setup.Header("Transport").Split(';', StringSplitOptions.TrimEntries);
                if (!channels[0].Equals("RTP/AVP/TCP", StringComparison.OrdinalIgnoreCase))
                    throw new InvalidDataException("The selected source did not accept RTSP over TCP.");
                byte channel = 0;
                if (Parameter(channels, "interleaved") is string pair && !byte.TryParse(pair.Split('-')[0], out channel))
                    throw new InvalidDataException("Invalid RTSP video channel.");

                timeout.CancelAfter(IdleMilliseconds);
                await Request("PLAY", aggregate, "", active);
                await Response(active);
                foreach (var header in track.Parameters)
                    await submit(header, active);
                var video = new H264Packets(track.Payload);
                var heartbeat = Stopwatch.StartNew();
                while (true)
                {
                    active.ThrowIfCancellationRequested();
                    if (heartbeat.Elapsed.TotalSeconds >= keepAlive)
                    {
                        await Request("OPTIONS", aggregate, "", active);
                        heartbeat.Restart();
                    }
                    await Ensure(4, active);
                    if (buffer[start] != '$')
                    {
                        // Replies to keepalives share the stream with RTP and RTCP.
                        await Response(active);
                        continue;
                    }
                    byte stream = buffer[start + 1];
                    int length = BinaryPrimitives.ReadUInt16BigEndian(buffer.AsSpan(start + 2));
                    start += 4;
                    await Ensure(length, active);
                    if (stream == channel && video.Accept(buffer.AsSpan(start, length)) is byte[] data)
                    {
                        timeout.CancelAfter(IdleMilliseconds);
                        await submit(data, active);
                    }
                    start += length;
                }
            }
            catch (OperationCanceledException) when (!token.IsCancellationRequested)
            {
                throw new IOException("Walksnail RTSP video timed out.");
            }
            finally
            {
                if (session != null)
                {
                    using var grace = new CancellationTokenSource(350);
                    try { await Request("TEARDOWN", aggregate, "", grace.Token); }
                    catch (Exception ex) when (ex is IOException or OperationCanceledException or ObjectDisposedException) { }
                }
            }
        }

        // Firmware may advertise an internal address despite a forwarded port.
        // Keep only the path and query and always retain our selected endpoint.
        private string Target(string parent, string control)
        {
            if (control is "" or "*") return parent;
            if (control.Any(c => c is < '!' or > '~') || control.Length > 2048)
                throw new InvalidDataException("Invalid RTSP control.");
            if (control.StartsWith("rtsp://", StringComparison.OrdinalIgnoreCase))
            {
                if (!Uri.TryCreate(control, UriKind.Absolute, out var uri)) throw new InvalidDataException("Invalid RTSP URL.");
                return origin + uri.PathAndQuery;
            }
            if (control.StartsWith('/')) return origin + control;
            return parent.TrimEnd('/') + "/" + control;
        }

        private async ValueTask Request(string method, string target, string extra, CancellationToken token)
        {
            string id = session == null ? "" : $"Session: {session}\r\n";
            var bytes = Encoding.ASCII.GetBytes($"{method} {target} RTSP/1.0\r\nCSeq: {++sequence}\r\nUser-Agent: FPVStudio\r\n{id}{extra}\r\n");
            await transport.WriteAsync(bytes, token).ConfigureAwait(false);
        }

        private async ValueTask Ensure(int count, CancellationToken token)
        {
            if (end - start >= count) return;
            if (start != 0)
            {
                Buffer.BlockCopy(buffer, start, buffer, 0, end - start);
                end -= start;
                start = 0;
            }
            while (end < count)
            {
                int read = await transport.ReadAsync(buffer.AsMemory(end), token).ConfigureAwait(false);
                if (read == 0) throw new EndOfStreamException("Walksnail closed the RTSP stream.");
                end += read;
            }
        }

        private sealed record Reply(Dictionary<string, string> Fields, string Body)
        {
            internal string Header(string name) => Fields.GetValueOrDefault(name, "");
        }

        private async ValueTask<Reply> Response(CancellationToken token)
        {
            int length;
            for (length = 4; ; length++)
            {
                if (length > 16384) throw new InvalidDataException("Oversized RTSP headers.");
                await Ensure(length, token);
                if (buffer.AsSpan(start + length - 4, 4).SequenceEqual("\r\n\r\n"u8)) break;
            }
            string[] lines = Encoding.ASCII.GetString(buffer, start, length - 4).Split("\r\n");
            start += length;
            string[] status = lines[0].Split(' ', StringSplitOptions.RemoveEmptyEntries);
            if (status.Length < 2 || status[0] != "RTSP/1.0" || !int.TryParse(status[1], out int code))
                throw new InvalidDataException("Invalid RTSP response.");
            if (code != 200) throw new IOException($"Walksnail RTSP error {code}.");
            var fields = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            foreach (string line in lines.Skip(1))
            {
                int split = line.IndexOf(':');
                if (split > 0) fields[line[..split].Trim()] = line[(split + 1)..].Trim();
            }
            if (fields.TryGetValue("CSeq", out var value) && (!int.TryParse(value, out int reply) || reply != sequence))
                throw new InvalidDataException("Unexpected RTSP sequence.");
            int size = 0;
            if (fields.TryGetValue("Content-Length", out var text) && (!int.TryParse(text, out size) || size is < 0 or > 65536))
                throw new InvalidDataException("Invalid RTSP body length.");
            await Ensure(size, token);
            string body = Encoding.ASCII.GetString(buffer, start, size);
            start += size;
            return new(fields, body);
        }
    }

    private static string? Parameter(string[] fields, string name)
    {
        foreach (var item in fields)
        {
            int index = item.IndexOf('=');
            if (index > 0 && item[..index].Trim().Equals(name, StringComparison.OrdinalIgnoreCase))
                return item[(index + 1)..].Trim();
        }
        return null;
    }

    private sealed record VideoTrack(byte Payload, string Aggregate, string Control, List<byte[]> Parameters)
    {
        internal static VideoTrack Parse(string body)
        {
            string[] lines = body.Split('\n', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries);
            int i = 0;
            string aggregate = "";
            for (; i < lines.Length && !lines[i].StartsWith("m="); i++)
                if (lines[i].StartsWith("a=control:")) aggregate = lines[i][10..];
            while (i < lines.Length)
            {
                string media = lines[i++];
                int first = i;
                while (i < lines.Length && !lines[i].StartsWith("m=")) i++;
                if (!media.StartsWith("m=video ", StringComparison.OrdinalIgnoreCase)) continue;
                var attributes = lines[first..i];
                foreach (string field in media.Split(' ', StringSplitOptions.RemoveEmptyEntries).Skip(3))
                {
                    if (!byte.TryParse(field, out byte type) || type > 127 ||
                        !attributes.Any(s => s.StartsWith($"a=rtpmap:{type} H264/", StringComparison.OrdinalIgnoreCase))) continue;
                    string control = attributes.FirstOrDefault(s => s.StartsWith("a=control:"))?[10..] ?? "";
                    string prefix = $"a=fmtp:{type} ";
                    string fmtp = attributes.FirstOrDefault(s => s.StartsWith(prefix))?[prefix.Length..] ?? "";
                    var headers = new List<byte[]>();
                    if (Parameter(fmtp.Split(';'), "sprop-parameter-sets") is string encoded)
                    {
                        foreach (var item in encoded.Split(','))
                        {
                            byte[] nal;
                            try { nal = Convert.FromBase64String(item); }
                            catch (FormatException) { continue; }
                            if (nal.Length > 0 && (nal[0] & 31) is 7 or 8) headers.Add([0, 0, 0, 1, .. nal]);
                        }
                    }
                    return new(type, aggregate, control, headers);
                }
            }
            throw new InvalidDataException("Walksnail did not advertise H.264 video.");
        }
    }

    // RFC 6184 packetization modes 0 and 1. A fragment gap invalidates the
    // current NAL only. FFmpeg never receives an incomplete fragment chain.
    internal sealed class H264Packets(byte payload)
    {
        private readonly MemoryStream assembly = new();
        private ushort next;
        private ulong stamp;
        private byte header;
        private bool collecting;

        internal byte[]? Accept(ReadOnlySpan<byte> packet)
        {
            if (packet.Length < 12 || (packet[0] >> 6) != 2 || (packet[1] & 127) != payload) return null;
            int offset = 12 + (packet[0] & 15) * 4;
            if ((packet[0] & 16) != 0)
            {
                if (packet.Length < offset + 4) return null;
                offset += 4 + BinaryPrimitives.ReadUInt16BigEndian(packet[(offset + 2)..]) * 4;
            }
            int padding = (packet[0] & 32) == 0 ? 0 : packet[^1];
            if (((packet[0] & 32) != 0 && padding == 0) || offset >= packet.Length - padding) return null;
            ReadOnlySpan<byte> data = packet[offset..(packet.Length - padding)];
            int type = data[0] & 31;
            bool pending = collecting;
            collecting = false;
            if ((data[0] & 128) != 0) return null;
            if (type is >= 1 and <= 23) return [0, 0, 0, 1, .. data];
            if (type == 24)
            {
                assembly.SetLength(0);
                data = data[1..];
                while (data.Length > 2)
                {
                    int size = BinaryPrimitives.ReadUInt16BigEndian(data);
                    if (size == 0 || size > data.Length - 2 || (data[2] & 128) != 0 ||
                        (data[2] & 31) is 0 or > 23) return null;
                    assembly.Write([0, 0, 0, 1]);
                    assembly.Write(data.Slice(2, size));
                    data = data[(2 + size)..];
                }
                return data.IsEmpty && assembly.Length > 0 ? assembly.ToArray() : null;
            }
            if (type != 28 || data.Length < 3 || (data[1] & 31) is 0 or > 23) return null;
            ushort sequence = BinaryPrimitives.ReadUInt16BigEndian(packet[2..]);
            ulong sourceAndTime = BinaryPrimitives.ReadUInt64BigEndian(packet[4..]);
            byte nal = (byte)((data[0] & 0x60) | (data[1] & 31));
            bool last = (data[1] & 0x40) != 0;
            if ((data[1] & 0x80) != 0)
            {
                if (last) return null;
                header = nal;
                stamp = sourceAndTime;
                assembly.SetLength(0);
                assembly.Write([0, 0, 0, 1, nal]);
            }
            else if (!pending || sequence != next || stamp != sourceAndTime || header != nal) return null;
            if (assembly.Length + data.Length - 2 > 4 * 1024 * 1024) return null;
            assembly.Write(data[2..]);
            next = unchecked((ushort)(sequence + 1));
            collecting = !last;
            return last ? assembly.ToArray() : null;
        }
    }
}
