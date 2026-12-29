using System.Diagnostics;

namespace Goggles3.Core;

public sealed class FfmpegVideoSession : IAsyncDisposable
{
    public const int Width = 1920, Height = 1080, FrameSize = Width * Height * 4;
    private readonly string decoderPath;
    private readonly CancellationTokenSource lifetime = new();
    private Process? decoder;
    private Task? worker;
    private readonly object recordingLock = new();
    private Mp4Recorder? recorder;
    private Task recordingFinalization = Task.CompletedTask;
    public event Action<byte[]>? Frame;
    public event Action<VideoFrame>? BorrowedFrame;
    public event Action<double>? Bitrate;
    public event Action<string>? Log;
    public event Action<string>? Ended;
    public event Action<RecordingResult>? RecordingEnded;

    private readonly bool lowLatency, hardwareDecoding;
    private InstantReplay? replay;
    public bool ReplayEnabled => replay != null;

    public FfmpegVideoSession(string decoderPath, bool lowLatency = false, bool instantReplay = false, bool hardwareDecoding = true)
    {
        this.decoderPath = decoderPath;
        this.lowLatency = lowLatency;
        this.hardwareDecoding = hardwareDecoding;
        if (instantReplay) replay = new InstantReplay();
    }

    public Task SaveReplayAsync(string path)
        => replay?.SaveAsync(decoderPath, path) ?? throw new InvalidOperationException("Instant replay is off.");

    // D3D11VA is the only accelerated H.264 backend in the Windows build.
    // Using auto instead of forcing a device retains the CPU negotiation path.
    internal static string[] DecoderArguments(bool lowLatency, bool hardware = true) =>
        ["-hide_banner","-loglevel","error","-filter_threads","1","-hwaccel",hardware ? "auto" : "none","-flags2","+showall",
         "-threads","2", .. (lowLatency ? new[] { "-thread_type", "slice" } : Array.Empty<string>()),
         "-probesize","65536","-analyzeduration","0","-f","h264","-r","60","-i","pipe:0",
         "-an","-pix_fmt","bgra","-vf","scale=1920:1080","-fps_mode","passthrough","-threads","1","-f","rawvideo","pipe:1"];

    [System.Runtime.Versioning.SupportedOSPlatform("windows")]
    public void StartCapture(string id)
    {
        if (!CaptureDevice.IsCapture(id)) throw new ArgumentException("Expected a video capture device.", nameof(id));
        RunCapture((deliver, token) => CaptureSource.Run(id, deliver, token));
    }

    internal void StartCapture(Action<Action<byte[]>, CancellationToken> capture) =>
        RunCapture((_, token) => capture(Publish, token));

    private void RunCapture(Action<Action<VideoFrame>, CancellationToken> capture)
    {
        if (worker != null) throw new InvalidOperationException("The session is already running.");
        replay = null; // Captured BGRX has no H.264 stream to retain.
        worker = Task.Factory.StartNew(() =>
        {
            try
            {
                capture(Publish, lifetime.Token);
                if (!lifetime.IsCancellationRequested) Ended?.Invoke("USB video capture stopped.");
            }
            catch (Exception error)
            {
                if (!lifetime.IsCancellationRequested)
                {
                    string message = $"USB video capture · 0x{error.HResult:X8}";
                    Log?.Invoke(message);
                    Ended?.Invoke(message);
                }
            }
            finally { _ = StopRecordingAsync(); }
        }, CancellationToken.None, TaskCreationOptions.LongRunning, TaskScheduler.Default);
    }

    private void Publish(byte[] pixels)
    {
        using var frame = new VideoFrame(pixels);
        Publish(frame);
    }

    private void Publish(VideoFrame frame)
    {
        lock (recordingLock) recorder?.AppendFrame(frame);
        BorrowedFrame?.Invoke(frame);
        // Raw event handlers can retain their array indefinitely.
        Frame?.Invoke(frame.Export());
    }

    public void Start(UdpVideoReceiver receiver)
    {
        receiver.Bitrate += rate => Bitrate?.Invoke(rate);
        receiver.Log += text => Log?.Invoke(text);
        Begin((input, token) => receiver.RunAsync(async (data, ct) =>
        {
            await input.WriteAsync(data, ct).ConfigureAwait(false);
            replay?.Append(data);
        }, token));
    }

    [System.Runtime.Versioning.SupportedOSPlatform("windows")]
    public void StartWifi(WalksnailEndpoint endpoint, WalksnailAdapter adapter)
    {
        replay = null;
        Begin((input, token) =>
        {
            var meter = Stopwatch.StartNew();
            long bytes = 0;
            return endpoint.ReceiveAsync(adapter, async (data, ct) =>
            {
                await input.WriteAsync(data, ct).ConfigureAwait(false);
                bytes += data.Length;
                if (meter.Elapsed.TotalSeconds < 1) return;
                Bitrate?.Invoke(bytes * 8e-6 / meter.Elapsed.TotalSeconds);
                bytes = 0;
                meter.Restart();
            }, token);
        }, sourceName: "Wi-Fi");
    }

    // Explicit local-file test mode, never passed off as a live USB session.
    public void StartReplay(string path) => Begin(async (input, token) =>
    {
        await using var file = File.OpenRead(path);
        if (replay == null) await file.CopyToAsync(input, token).ConfigureAwait(false);
        else
        {
            byte[] data = new byte[16384];
            int count;
            while ((count = await file.ReadAsync(data, token).ConfigureAwait(false)) > 0)
            {
                await input.WriteAsync(data.AsMemory(0, count), token).ConfigureAwait(false);
                replay.Append(data.AsSpan(0, count));
            }
        }
    }, paced: true);

    internal static async ValueTask<bool> ReadFrameAsync(Stream stream, VideoFrame frame, CancellationToken token)
    {
        int offset = 0;
        while (offset < frame.Pixels.Length)
        {
            int read = await stream.ReadAsync(frame.Pixels.AsMemory(offset), token).ConfigureAwait(false);
            if (read == 0) return false;
            offset += read;
        }
        return true;
    }

    private void Begin(Func<Stream, CancellationToken, Task> source, bool paced = false, string sourceName = "USB")
    {
        if (worker != null) throw new InvalidOperationException("The session is already running.");
        decoder = CreateProcess(decoderPath, DecoderArguments(lowLatency, hardwareDecoding));
        decoder.Start();
        Process active = decoder;
        worker = Task.Run(async () =>
        {
            var errors = DrainErrorsAsync(active, text => Log?.Invoke(text));
            Exception? sourceFailure = null;
            var writer = Task.Run(async () =>
            {
                try { await source(active.StandardInput.BaseStream, lifetime.Token).ConfigureAwait(false); }
                catch (OperationCanceledException) when (lifetime.IsCancellationRequested) { }
                catch (Exception error) { sourceFailure = error; Log?.Invoke($"{sourceName} reception: " + error.Message); }
                finally { active.StandardInput.Close(); }
            });
            try
            {
                var pool = new VideoFramePool();
                var watch = Stopwatch.StartNew(); long frames = 0;
                while (!lifetime.IsCancellationRequested)
                {
                    // Return the buffer only when all preview and recorder leases end.
                    using var frame = pool.Rent();
                    if (!await ReadFrameAsync(active.StandardOutput.BaseStream, frame, lifetime.Token).ConfigureAwait(false)) break;
                    if (paced)
                    {
                        double delay = frames / 60.0 - watch.Elapsed.TotalSeconds;
                        if (delay > 0) await Task.Delay(TimeSpan.FromSeconds(delay), lifetime.Token).ConfigureAwait(false);
                    }
                    frames++;
                    Publish(frame);
                }
                await active.WaitForExitAsync(lifetime.Token).ConfigureAwait(false);
                if (sourceFailure != null) throw new IOException($"{sourceName} reception: " + sourceFailure.Message, sourceFailure);
                if (active.ExitCode != 0) throw new IOException($"The decoder exited with code {active.ExitCode}.");
                Ended?.Invoke(paced ? "End of local test recording." : $"The {sourceName} connection has closed.");
            }
            catch (OperationCanceledException) when (lifetime.IsCancellationRequested) { }
            catch (Exception error) { Log?.Invoke(error.Message); Ended?.Invoke(error.Message); }
            finally
            {
                lifetime.Cancel();
                StopProcess(active);
                try { await writer.ConfigureAwait(false); }
                catch (Exception error) { if (error is not OperationCanceledException) Log?.Invoke(error.Message); }
                await errors.ConfigureAwait(false);
                await StopRecordingAsync().ConfigureAwait(false);
            }
        });
    }

    public void StartRecording(string path, int frameRate = 60, RecordingProfile profile = default)
    {
        lock (recordingLock)
        {
            if (recorder != null || !recordingFinalization.IsCompleted) throw new InvalidOperationException("A recording is already in progress or being saved.");
            Mp4Recorder? active = null;
            active = new Mp4Recorder(path, frameRate, profile, result =>
            {
                lock (recordingLock) if (ReferenceEquals(recorder, active)) recorder = null;
                RecordingEnded?.Invoke(result);
            });
            recorder = active;
        }
    }

    public Task StopRecordingAsync()
    {
        lock (recordingLock)
        {
            Mp4Recorder? active = recorder; recorder = null;
            if (active != null) recordingFinalization = Task.WhenAll(recordingFinalization, active.FinishAsync());
            return recordingFinalization;
        }
    }

    public async ValueTask DisposeAsync()
    {
        await lifetime.CancelAsync().ConfigureAwait(false);
        if (decoder != null) StopProcess(decoder);
        if (worker != null) await worker.ConfigureAwait(false);
        await StopRecordingAsync().ConfigureAwait(false);
        decoder?.Dispose(); lifetime.Dispose();
    }

    internal static Process CreateProcess(string path, IEnumerable<string> arguments)
    {
        var info = new ProcessStartInfo(path) { UseShellExecute = false, CreateNoWindow = true,
            RedirectStandardInput = true, RedirectStandardOutput = true, RedirectStandardError = true };
        foreach (string argument in arguments) info.ArgumentList.Add(argument);
        return new Process { StartInfo = info };
    }

    internal static async Task DrainErrorsAsync(Process process, Action<string> log)
    {
        while (await process.StandardError.ReadLineAsync().ConfigureAwait(false) is { } line) log(line);
    }

    internal static void StopProcess(Process process)
    {
        try { if (!process.HasExited) process.Kill(entireProcessTree: true); }
        catch (InvalidOperationException) { /* Already exited before Kill. */ }
        catch (System.ComponentModel.Win32Exception) when (process.HasExited) { }
    }
}
