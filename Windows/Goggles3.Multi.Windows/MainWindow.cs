using System.ComponentModel;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Shell;
using System.Windows.Threading;
using Goggles3.Core;

namespace Goggles3.Multi.Windows;

public sealed partial class MainWindow : Window
{
    internal static readonly Brush Mint = new SolidColorBrush(Color.FromRgb(212, 252, 71));
    internal static readonly Brush Muted = new SolidColorBrush(Color.FromRgb(164, 168, 174));
    private readonly SlotAssignments assignments = new();
    private readonly Mosaic mosaic = new();
    private readonly Tile[] tiles;
    private readonly Grid root = new(), body = new(), panels = new();
    private readonly StackPanel caption = new() { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right };
    private readonly TextBlock notice = Text("", 11, Muted);
    private readonly Button connectAll = Button("", true), disconnectAll = Button(""), recordMosaic = Button(""), tutorial = Button(""), language = Button("ES");
    private readonly DispatcherTimer timer = new() { Interval = TimeSpan.FromMilliseconds(16) };
    private readonly Stopwatch watch = Stopwatch.StartNew();
    private UsbAdapter[] devices = [];
    private bool spanish = CultureInfo.CurrentUICulture.TwoLetterISOLanguageName == "es";
    private bool discoveryRunning, closing, stopAllBusy, mosaicSaving, full;
    private long connectionBatch;
    private bool connectAllBusy;
    private double lastDiscovery = -3, lastStats;
    private MosaicRecording? recording;
    private Task? mosaicFinalization;
    private Rect previousBounds;
    private WindowState previousState;
    private bool previousTopmost;
    private readonly string encoder = Path.Combine(AppContext.BaseDirectory, "ffmpeg.exe");
    private string Folder => Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.MyVideos), "Goggle 3 LiveView");
    internal string T(string en, string es) => spanish ? es : en;

    public MainWindow()
    {
        Title = "FPV Studio";
        Width = Math.Min(1280, SystemParameters.WorkArea.Width * 0.94);
        Height = Math.Min(828, SystemParameters.WorkArea.Height * 0.94);
        MinWidth = 840; MinHeight = 560;
        WindowStartupLocation = WindowStartupLocation.CenterScreen;
        Background = new SolidColorBrush(Color.FromRgb(16, 17, 20));
        Foreground = Brushes.White; FontFamily = new FontFamily("Segoe UI");
        Icon = new BitmapImage(new Uri("pack://application:,,,/FPVStudio.png"));
        WindowStyle = WindowStyle.None;
        WindowChrome.SetWindowChrome(this, Chrome());
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(28) });
        root.RowDefinitions.Add(new RowDefinition());
        Content = new Viewbox { Child = root, Stretch = Stretch.Uniform, StretchDirection = StretchDirection.DownOnly };
        SizeChanged += (_, _) =>
        {
            SizeStudio();
        };
        root.Children.Add(caption);
        foreach (var item in new[] { ("—", (Action)(() => WindowState = WindowState.Minimized)), ("□", () => WindowState = WindowState == WindowState.Maximized ? WindowState.Normal : WindowState.Maximized), ("×", () => Close()) })
        {
            var button = Button(item.Item1); button.Padding = new Thickness(12, 2, 12, 2);
            button.Click += (_, _) => item.Item2(); WindowChrome.SetIsHitTestVisibleInChrome(button, true);
            caption.Children.Add(button);
        }
        Grid.SetRow(body, 1); root.Children.Add(body);
        body.RowDefinitions.Add(new RowDefinition { Height = new GridLength(78) });
        body.RowDefinitions.Add(new RowDefinition());
        body.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        body.RowDefinitions.Add(new RowDefinition { Height = new GridLength(77) });
        ReadPreferences();
        panels.RowDefinitions.Add(new RowDefinition()); panels.RowDefinitions.Add(new RowDefinition());
        panels.ColumnDefinitions.Add(new ColumnDefinition()); panels.ColumnDefinitions.Add(new ColumnDefinition());
        Grid.SetRow(stage, 1); body.Children.Add(stage);
        stage.Children.Add(panels);
        tiles = Enumerable.Range(0, 4).Select(i => new Tile(this, i)).ToArray();
        foreach (var tile in tiles) { Grid.SetRow(tile.Surface, tile.Index / 2); Grid.SetColumn(tile.Surface, tile.Index % 2); panels.Children.Add(tile.Surface); }
        SetupStudio();
        connectAll.Click += async (_, _) =>
        {
            if (!multi || connectAllBusy || closing || stopAllBusy) return;
            long batch = ++connectionBatch;
            connectAllBusy = true; Refresh();
            try
            {
                foreach (var tile in tiles)
                {
                    if (connectionBatch != batch || closing || !multi) break;
                    if (tile.Session == null && !tile.Busy && Available(tile))
                        await Connect(tile);
                }
            }
            finally { connectAllBusy = false; Refresh(); }
        };
        disconnectAll.Click += async (_, _) => { if (multi) await StopAll(); };
        recordMosaic.Click += async (_, _) => { if (multi) await ToggleMosaic(); };
        tutorial.Click += (_, _) => Tutorial();
        language.Click += (_, _) =>
        {
            spanish = !spanish;
            foreach (var tile in tiles)
                if (tile.Name.Text == (spanish ? "Pilot " : "Piloto ") + (tile.Index + 1))
                    tile.Name.Text = T("Pilot ", "Piloto ") + (tile.Index + 1);
            BuildHome(); RefreshChoices(); Refresh(); SavePreferences();
        };
        PreviewKeyDown += (_, e) =>
        {
            if (e.Key == Key.Escape && Keyboard.FocusedElement is TextBox) return;
            if (SwitchPilot(e)) return;
            if ((e.Key == Key.Escape && full) || (e.Key == Key.F11 && !home)) { Fullscreen(null); e.Handled = true; }
        };
        Closing += OnClosing;
        timer.Tick += Tick; timer.Start(); RefreshChoices(); Refresh();
    }
    private static WindowChrome Chrome() => new() { CaptionHeight = 28, ResizeBorderThickness = new Thickness(6), GlassFrameThickness = new Thickness(0), CornerRadius = new CornerRadius(14) };
    internal static TextBlock Text(string value, double size, Brush color, bool bold = false) => new()
    { Text = value, FontSize = size, Foreground = color, FontWeight = bold ? FontWeights.SemiBold : FontWeights.Normal };
    internal static Button Button(string label, bool primary = false) => new()
    { Content = label, Margin = new Thickness(3, 0, 3, 0), Background = primary ? Mint : new SolidColorBrush(Color.FromRgb(32, 34, 38)), Foreground = primary ? Brushes.Black : Brushes.White };
    internal static Border Rounded(UIElement child, Brush background, double radius = 14) => new()
    { Child = child, Background = background, CornerRadius = new CornerRadius(radius), BorderBrush = new SolidColorBrush(Color.FromArgb(30, 255, 255, 255)), BorderThickness = new Thickness(1) };

    private async void Tick(object? sender, EventArgs args)
    {
        double now = watch.Elapsed.TotalSeconds;
        if (!home && now >= nextDiskCheck && !readingDisk) _ = CheckDisk(now);
        foreach (var tile in tiles)
        {
            // The producer can replace queued frames, never a frame being drawn.
            var frame = Interlocked.Exchange(ref tile.Latest, null);
            if (frame != null && frame.Generation != tile.Generation)
            {
                frame.Image.Dispose();
                frame = null;
            }
            if (frame != null)
            {
                tile.Displayed?.Image.Dispose();
                tile.Displayed = frame;
                tile.Bitmap ??= new WriteableBitmap(1920, 1080, 96, 96, PixelFormats.Bgr32, null);
                tile.Bitmap.WritePixels(new Int32Rect(0, 0, 1920, 1080), frame.Image.Pixels, 1920 * 4, 0);
                tile.Video.Source = tile.Bitmap;
                tile.LastFrame = frame.Timestamp; tile.HasVideo = true; tile.Interrupted = false;
                if (tile.AutoPending)
                {
                    tile.AutoPending = false;
                    if (!closing && !stopAllBusy && !tile.Recording && !tile.Saving) _ = ToggleRecord(tile);
                }
            }
            if (tile.HasVideo && Stopwatch.GetElapsedTime(Interlocked.Read(ref tile.LastFrame)).TotalSeconds >= 3)
            { tile.HasVideo = false; tile.OutputOverlay.Visibility = Visibility.Collapsed; tile.Video.Source = null; tile.Displayed?.Image.Dispose(); tile.Displayed = null; }
        }
        if (now - lastStats >= 1)
        {
            foreach (var tile in tiles) tile.Fps = Interlocked.Exchange(ref tile.Frames, 0) / (now - lastStats);
            lastStats = now; Refresh();
        }
        if (!closing && !scanningWifi && now - lastWifiScan >= 2 && tiles.Any(IsWifi))
            _ = RefreshWifi(now);
        if (!closing && !scanningCaptures && now - lastCaptureScan >= 2 && ((!home && multi) || tiles.Any(IsCapture)))
            _ = RefreshCaptures(now);
        if (!closing && !discoveryRunning && now - lastDiscovery >= 2)
        {
            discoveryRunning = true; lastDiscovery = now;
            try
            {
                var discovered = await Task.Run(Adapters.Find);
                if (closing) return;
                bool changed = !devices.SequenceEqual(discovered);
                devices = discovered;
                assignments.Discover(devices.Select(d => d.Id));
                if (changed) RefreshChoices();
                foreach (var tile in tiles)
                    if (tile.Session != null && !IsCapture(tile) && !IsWifi(tile) && !tile.Replay && !tile.Busy && !Available(tile)) await Disconnect(tile, unexpected: true);
                Refresh();
            }
            catch (Exception error) { notice.Text = error.Message; }
            finally { discoveryRunning = false; }
        }
    }
    // A disconnected or idle channel may be reassigned, but never steal an active USB feed.
    private bool CanAssign(int index, string id) => !tiles.Any(t => t.Index != index &&
        (t.Busy || t.Session != null) && string.Equals(assignments[t.Index], id, StringComparison.OrdinalIgnoreCase));
    private void Assign(int index, string? id)
    {
        if ((CaptureDevice.IsCapture(id) || WalksnailEndpoint.IsWifi(id)) && (!multi || !assignments.Available(id!, index))) return;
        if (id != null && !CanAssign(index, id)) return;
        if (id != null)
            foreach (var tile in tiles)
                if (tile.Index != index && string.Equals(assignments[tile.Index], id, StringComparison.OrdinalIgnoreCase))
                    assignments.Assign(tile.Index, null);
        if (assignments[index] != id) tiles[index].Interrupted = false;
        assignments.Assign(index, id);
        if (!WalksnailEndpoint.IsWifi(id)) tiles[index].Wifi = null;
    }
    private void Refresh()
    {
        RefreshStudio();
        connectAll.Content = "ϟ  " + T("Connect all", "Conectar todas");
        connectAll.IsEnabled = !closing && !stopAllBusy && !connectAllBusy && tiles.Any(t => t.Session == null && !t.Busy && Available(t));
        disconnectAll.Content = "■  " + T("Disconnect all", "Desconectar todas");
        disconnectAll.IsEnabled = !closing && !stopAllBusy && tiles.Any(t => t.Session != null || t.Busy);
        language.Content = spanish ? "ES" : "EN";
        recordMosaic.Content = mosaicSaving ? T("Saving…", "Guardando…") : recording != null ? "■  " + T("Stop mosaic", "Parar mosaico") : "◉  " + T("Record mosaic", "Grabar mosaico");
        recordMosaic.IsEnabled = !closing && !mosaicSaving && (recording != null || mosaic.HasFrames());
        foreach (var tile in tiles)
        {
            bool running = tile.Session != null;
            tile.Source.IsEnabled = !running && !tile.Busy && !closing;
            tile.Connect.Content = tile.Busy ? T("Please wait…", "Espera…") : running ? T("Disconnect", "Desconectar") : "ϟ  " + T("Connect", "Conectar");
            tile.Connect.IsEnabled = !closing && !stopAllBusy && !tile.Busy && (running || Available(tile));
            tile.Record.Content = tile.Saving ? T("Saving…", "Guardando…") : tile.Recording ? $"● REC   {FormatTime(Stopwatch.GetElapsedTime(tile.RecordStart), false)}" : "●  " + T("Record", "Grabar");
            tile.Record.IsEnabled = !closing && !stopAllBusy && !tile.Busy && !tile.Saving && (tile.Recording || (running && tile.HasVideo));
            tile.Snapshot.IsEnabled = tile.HasVideo && !closing;
            tile.Snapshot.ToolTip = T("Save PNG", "Guardar PNG");
            tile.Record.Foreground = tile.Recording ? Brushes.Salmon : Brushes.White;
            tile.Placeholder.Visibility = tile.HasVideo || full ? Visibility.Collapsed : Visibility.Visible;
            tile.IdleTitle.Text = running ? T("Waiting for video", "Esperando vídeo") :
                IsWifi(tile) ? "Walksnail Goggles X  ·  Wi-Fi" : multi ? T("Select video input", "Elige la entrada de vídeo") : T("Your view, on another screen", "Tu visión, en otra pantalla");
            tile.IdleSubtitle.Text = InputHint(tile);
            string status = tile.Busy ? T("Connecting / saving…", "Conectando / guardando…") : tile.HasVideo ? T("Live", "En directo") :
                running ? T("Waiting for video", "Esperando vídeo") : T("Ready to connect", "Listo para conectar");
            tile.Status.Text = "●  " + (tile.Replay ? T("Local replay", "Reproducción local") : tile.Error ?? status); tile.Status.ToolTip = tile.Error;
            tile.Status.Foreground = tile.Error != null ? Brushes.Salmon : tile.HasVideo ? Mint : Muted;
            tile.Metrics.Text = !tile.HasVideo ? "" : IsCapture(tile) ? $"{tile.Fps:0} FPS  ·  UVC" :
                IsWifi(tile) ? $"{tile.Fps:0} FPS  ·  Wi-Fi  ·  {Volatile.Read(ref tile.Bitrate):0.0} Mb/s" : $"{tile.Fps:0} FPS  ·  1080p  ·  {Volatile.Read(ref tile.Bitrate):0.0} Mb/s";
            RefreshChannel(tile);
            RefreshMonitor(tile);
        }
        RefreshDock();
    }
    private async Task Connect(Tile tile)
    {
        if (tile.Busy || closing || stopAllBusy || tile.Session != null) return;
        string? id = assignments[tile.Index]; if (id == null) return;
        long attempt = ++tile.Attempt;
        tile.Busy = true; tile.Error = null; RefreshChoices(); Refresh();
        try
        {
            if (tile.Wifi is { } wifi)
            {
                if (!multi || home || !assignments.Available(id, tile.Index)) return;
                var adapter = wifi.Resolve(wifiAdapters) ?? throw new IOException(
                    T("Adapter unavailable.", "Adaptador no disponible."));
                StartSession(tile, null, null, wifiAdapter: adapter);
                return;
            }
            if (CaptureDevice.IsCapture(id))
            {
                if (!multi || home || !Available(tile) || !assignments.Available(id, tile.Index)) return;
                StartSession(tile, null, null, id);
                return;
            }
            var device = (await Task.Run(Adapters.Find)).SingleOrDefault(d => d.Id == id) ?? throw new IOException(T("Reconnect this USB device.", "Reconecta este USB."));
            if (closing || tile.Attempt != attempt) return;
            if (device.Problem != 0) throw new IOException(T("Windows USB error: ", "Error USB de Windows: ") + device.Problem);
            if (device.Address == null)
            {
                notice.Text = T("Approve the Windows prompt to configure this goggles USB connection.", "Autoriza el aviso de Windows para configurar el USB de estas gafas.");
                if (MessageBox.Show(this, T("Configure this DJI USB adapter for video? Windows will request administrator permission.", "¿Configurar este adaptador USB de DJI para vídeo? Windows pedirá permiso de administrador."), "FPV Studio", MessageBoxButton.YesNo, MessageBoxImage.Question) != MessageBoxResult.Yes) return;
                if (closing || tile.Attempt != attempt) return;
                await Adapters.PrepareAsync(id);
                for (int retry = 0; retry < 20; retry++)
                {
                    if (closing || tile.Attempt != attempt) return;
                    device = (await Task.Run(Adapters.Find)).SingleOrDefault(d => d.Id == id) ?? throw new IOException("USB disconnected.");
                    if (device.Address != null) break;
                    await Task.Delay(250);
                }
            }
            if (closing || tile.Attempt != attempt) return;
            if (device.Address == null) throw new IOException(T("USB address unavailable. Reconnect and try again.", "Dirección USB no disponible. Reconecta e inténtalo de nuevo."));
            StartSession(tile, new UdpVideoReceiver(device.Address, interfaceIndex: device.Index), null);
            notice.Text = "";
        }
        catch (Exception error)
        {
            tile.Error = IsCapture(tile) ? CaptureFailure(error.Message) : IsWifi(tile) ? WifiFailure(error.Message) : error.Message;
            if (tile.Session != null) await Disconnect(tile);
        }
        finally { tile.Busy = false; RefreshChoices(); Refresh(); }
    }
    private void StartSession(Tile tile, UdpVideoReceiver? usb, string? replay, string? captureId = null, WalksnailAdapter? wifiAdapter = null)
    {
        if (captureId == null && !File.Exists(encoder)) throw new FileNotFoundException("ffmpeg.exe is missing. Extract the complete ZIP.");
        var session = new FfmpegVideoSession(encoder, lowLatency, captureId == null && wifiAdapter == null && instantReplay, hardwareDecoding);
        int position = tile.Position;
        long generation = ++tile.Generation;
        long mosaicGeneration = mosaic.Reset(position);
        tile.ActiveAdapter = wifiAdapter;
        tile.Session = session; tile.Interrupted = false; tile.LastFrame = 0;
        tile.Frames = 0; tile.Fps = tile.Bitrate = 0;
        var entry = new ChannelLog(tile.Index, PilotName(tile), replay != null);
        history.Add(entry); tile.Entry = entry;
        tile.AutoPending = autoRecord && replay == null;
        tile.Replay = replay != null;
        session.Log += entry => Log(tile.Index, entry);
        session.BorrowedFrame += image =>
        {
            if (Volatile.Read(ref tile.Generation) != generation) return;
            long timestamp = Stopwatch.GetTimestamp();
            entry.Stats.Frame(timestamp);
            mosaic.UpdateFrame(position, mosaicGeneration, image, timestamp);
            lock (tile)
            {
                if (tile.Generation != generation) return;
                var queued = new DecodedFrame(generation, timestamp, image.Retain());
                Interlocked.Exchange(ref tile.Latest, queued)?.Image.Dispose();
            }
            Interlocked.Increment(ref tile.Frames);
        };
        session.Bitrate += rate => { if (Volatile.Read(ref tile.Generation) == generation) Volatile.Write(ref tile.Bitrate, rate); };
        session.Ended += error => Dispatcher.BeginInvoke(async () =>
        {
            if (tile.Session != session) return;
            tile.Error = captureId != null ? CaptureFailure(error) : wifiAdapter != null ? WifiFailure(error) : error;
            if ((captureId != null || wifiAdapter != null) && !closing && !home && multi) notice.Text = tile.Error;
            await Disconnect(tile, unexpected: replay == null);
        });
        session.RecordingEnded += result => Dispatcher.BeginInvoke(() =>
        {
            entry.Recordings.Add(result);
            Saved(result);
            if (tile.Generation != generation) return;
            tile.Recording = false; tile.Saving = false; Refresh();
        });
        if (captureId != null) session.StartCapture(captureId);
        else if (wifiAdapter != null) session.StartWifi(tile.Wifi!, wifiAdapter);
        else if (replay != null) session.StartReplay(replay);
        else session.Start(usb!);
    }
    private Task Disconnect(Tile tile, bool unexpected = false)
    {
        if (tile.Session == null) return tile.Disconnecting;
        return tile.Disconnecting = DisconnectSession(tile, unexpected);
    }
    private async Task DisconnectSession(Tile tile, bool unexpected)
    {
        var session = tile.Session; if (session == null) return;
        if (tile.Entry is { } entry)
        {
            long now = Stopwatch.GetTimestamp();
            entry.Name = PilotName(tile);
            entry.Stats.Stop(now, unexpected);
            entry.End = DateTime.Now;
            tile.LastFrame = entry.Stats.Read(now).Last ?? 0;
            tile.Entry = null;
        }
        tile.Interrupted = unexpected && tile.LastFrame != 0;
        tile.ActiveAdapter = null;
        tile.Busy = true; tile.Session = null; tile.HasVideo = false; tile.AutoPending = tile.Replay = false;
        lock (tile)
        {
            tile.Generation++;
            Interlocked.Exchange(ref tile.Latest, null)?.Image.Dispose();
        }
        mosaic.Reset(tile.Position);
        tile.Displayed?.Image.Dispose();
        tile.Video.Source = null; tile.Displayed = null; tile.Bitmap = null; Refresh();
        try
        {
            if (recording != null && tiles.All(t => t.Session == null)) await StopMosaic();
            await session.DisposeAsync();
        }
        catch (Exception error) { tile.Error = error.Message; }
        finally { tile.Busy = false; tile.Recording = tile.Saving = false; RefreshChoices(); Refresh(); }
    }
    private async Task StopAll()
    {
        if (stopAllBusy) { await allStopped.Task; return; }
        allStopped = new(TaskCreationOptions.RunContinuationsAsynchronously);
        connectionBatch++; stopAllBusy = true; Refresh();
        foreach (var tile in tiles) tile.Attempt++;
        await StopMosaic();
        await Task.WhenAll(tiles.Select(t => Disconnect(t)));
        stopAllBusy = false; allStopped.TrySetResult(); Refresh();
    }
    private string RecordingPath(string label)
    {
        Directory.CreateDirectory(Folder);
        return Path.Combine(Folder, $"{label}-{DateTime.Now:yyyyMMdd-HHmmss}-{Guid.NewGuid().ToString("N")[..6]}.mp4");
    }
    private async Task ToggleRecord(Tile tile)
    {
        var session = tile.Session; if (session == null || tile.Saving) return;
        try
        {
            if (tile.Recording) { tile.Saving = true; Refresh(); await session.StopRecordingAsync(); tile.Recording = false; }
            else { session.StartRecording(RecordingPath($"Channel-{tile.Index + 1}"), profile: profile); tile.ActiveProfile = profile; tile.RecordStart = Stopwatch.GetTimestamp(); tile.Recording = true; }
        }
        catch (Exception error) { tile.Error = error.Message; }
        finally { tile.Saving = false; Refresh(); }
    }
    private async Task ToggleMosaic()
    {
        if (recording != null) { await StopMosaic(); return; }
        if (!mosaic.HasFrames()) return;
        try
        {
            MosaicRecording? started = null;
            started = new MosaicRecording(mosaic, encoder, RecordingPath("Mosaic"), result =>
                Dispatcher.BeginInvoke(async () => { mosaicResults.Add(result); Saved(result); if (ReferenceEquals(recording, started)) await StopMosaic(); Refresh(); }), profile);
            recording = started; mosaicProfile = profile;
            notice.Text = T("Recording mosaic · 1920×1080 · 30 FPS", "Grabando mosaico · 1920×1080 · 30 FPS");
        }
        catch (Exception error) { notice.Text = error.Message; }
        Refresh();
    }
    private async Task StopMosaic()
    {
        var active = recording; recording = null;
        if (active == null) { if (mosaicFinalization != null) await mosaicFinalization; return; }
        mosaicSaving = true; Refresh();
        var saving = active.DisposeAsync().AsTask(); mosaicFinalization = saving;
        try { await saving; } catch (Exception error) { notice.Text = error.Message; }
        finally { mosaicSaving = false; mosaicFinalization = null; Refresh(); }
    }
    private void Saved(RecordingResult result)
    {
        notice.Text = result.Error != null ? T("Recording error: ", "Error de grabación: ") + (spanish ? result.ErrorSpanish ?? result.Error : result.Error) :
            T("Saved: ", "Guardado: ") + result.Path +
            (result.Segments > 1 ? T($" · {result.Segments} parts", $" · {result.Segments} partes") : "") + (result.Dropped > 0 ? T($" · {result.Dropped} dropped frames", $" · {result.Dropped} fotogramas omitidos") : "");
    }
    private void Fullscreen(int? focused)
    {
        if (!full)
        {
            previousBounds = new Rect(Left, Top, Width, Height); previousState = WindowState; previousTopmost = Topmost;
            var handle = new WindowInteropHelper(this).Handle;
            var monitor = new MonitorInfo { Size = Marshal.SizeOf<MonitorInfo>() };
            if (!GetMonitorInfo(MonitorFromWindow(handle, 2), ref monitor)) return;
            var transform = PresentationSource.FromVisual(this)?.CompositionTarget?.TransformFromDevice ?? Matrix.Identity;
            var origin = transform.Transform(new Point(monitor.Monitor.Left, monitor.Monitor.Top));
            var end = transform.Transform(new Point(monitor.Monitor.Right, monitor.Monitor.Bottom));
            WindowState = WindowState.Normal; WindowChrome.SetWindowChrome(this, null); ResizeMode = ResizeMode.NoResize;
            MinWidth = MinHeight = 0; Left = origin.X; Top = origin.Y; Width = end.X - origin.X; Height = end.Y - origin.Y; Topmost = true;
        }
        else
        {
            Topmost = previousTopmost; ResizeMode = ResizeMode.CanResize; WindowChrome.SetWindowChrome(this, Chrome());
            MinWidth = 840; MinHeight = 560; Left = previousBounds.Left; Top = previousBounds.Top; Width = previousBounds.Width; Height = previousBounds.Height; WindowState = previousState;
        }
        full = !full;
        SizeStudio();
        root.RowDefinitions[0].Height = new GridLength(full ? 0 : 28); caption.Visibility = full ? Visibility.Collapsed : Visibility.Visible;
        body.Margin = new Thickness(0);
        body.RowDefinitions[0].Height = new GridLength(full ? 0 : 78);
        body.RowDefinitions[3].Height = new GridLength(full ? 0 : 77);
        focus = full ? focused : null;
        ApplyLayout();
    }
    private void Tutorial()
    {
        var stack = new StackPanel { Margin = new Thickness(26) };
        string title = home || multi ? T("Video inputs", "Entradas de vídeo") : T("Connect your goggles", "Conecta tus gafas");
        stack.Children.Add(Text(title, 22, Brushes.White, true));
        string content = T(
            "Multi · Choose a different input for each pilot. Use Connect for a single channel, or Connect all for the assigned inputs. Click a pilot name and press Enter to apply changes.\n\n" +
            "Walksnail Goggles X · Join the goggles’ Wi-Fi in Windows. Choose Walksnail X · Wi-Fi and select one adapter per direct link. For 2–4 consecutive free channels, Router · multiple pilots requires a compatible router already forwarding one feed per pilot on consecutive TCP ports. Check the preview and click Assign, then Connect.\n\n" +
            "Walksnail · Use the HDMI output of compatible goggles or a receiver with an HDMI-to-USB (UVC) capture device. If Windows lists your Ascent VRX Pro as a UVC camera, try the direct input for Ascent.\n\n" +
            "Analog · Connect the receiver’s composite video (CVBS) to a compatible USB capture device. Choose its UVC entry. Windows must allow camera access for desktop apps. Close other apps using that input.\n\n" +
            "DJI Goggles 3 · Use a USB data cable. Enable OTG Wired Connection under Settings → About and LiveView sharing in the shortcut menu. Approve USB setup if prompted. Without an aircraft, turn on Camera View Recording in advanced camera settings.\n\n" +
            "Record each feed or the mosaic. Wait for Saved before closing. Always fly using your own goggles.",
            "Multi · Elige una entrada distinta por piloto. Pulsa Conectar para un canal o Conectar todas para las entradas asignadas. Pulsa el nombre de un piloto para editarlo y confirma con Intro.\n\n" +
            "Walksnail Goggles X · Conéctate a la Wi-Fi de las gafas en Windows. Elige Walksnail X · Wi-Fi y selecciona un adaptador por conexión directa. Para 2–4 canales libres seguidos, Router · varios pilotos requiere un router compatible ya configurado con una entrada por piloto en puertos TCP consecutivos. Revisa la vista previa y pulsa Asignar y después Conectar.\n\n" +
            "Walksnail · Conecta una salida HDMI compatible de las gafas o del receptor a una capturadora HDMI a USB (UVC). Si Windows detecta tu Ascent VRX Pro como cámara UVC, prueba la entrada directa para Ascent.\n\n" +
            "Analógico · Conecta la salida de vídeo compuesto (CVBS) del receptor a una capturadora USB compatible. Selecciona su entrada UVC. Permite el acceso a la cámara para las aplicaciones de escritorio en Windows. Cierra otras aplicaciones que usen esa entrada.\n\n" +
            "DJI Goggles 3 · Usa un cable USB de datos. Activa OTG en Configuración → Acerca de y la vista compartida en el menú de acceso directo. Autoriza la configuración USB si se solicita. Sin aeronave, activa Grabación de la vista de cámara en los ajustes avanzados de cámara.\n\n" +
            "Graba por canal o por mosaico. Espera a que aparezca Guardado antes de cerrar. Usa tus gafas para volar.");
        if (!home && !multi) content = T(
            "1. Connect your DJI Goggles 3 with a USB data cable.\n\n2. In the goggles, go to Settings → About → OTG Wired Connection.\n\n3. Enable LiveView sharing to a mobile device via Wi-Fi in the shortcut menu. Video reaches the computer via USB.\n\n4. Without an aircraft, enable Camera View Recording in Settings → Camera → Advanced Camera Settings.\n\n5. Choose the USB device and click Connect. Approve USB setup if prompted.\n\nRecord saves your flight as MP4. The camera button saves a PNG. Choose your codec, bitrate and replay in Video. Enable replay and reconnect to save up to 30 seconds. Use F11 for fullscreen and Esc to exit.",
            "1. Conecta tus DJI Goggles 3 con un cable USB de datos.\n\n2. En las gafas, ve a Configuración → Acerca de → Conexión por cable OTG.\n\n3. En el menú de acceso directo, activa la compartición de la vista en directo con un dispositivo móvil por Wi-Fi. El vídeo llega al PC por USB.\n\n4. Sin aeronave, activa Grabación de la vista de cámara en Configuración → Cámara → Configuración avanzada de la cámara.\n\n5. Elige el dispositivo USB y pulsa Conectar. Autoriza la configuración USB si se solicita.\n\nGrabar guarda el vuelo en MP4. El botón de cámara guarda un PNG. Elige el códec, la calidad y la repetición en Vídeo. Activa la repetición y vuelve a conectar para guardar hasta 30 segundos. Usa F11 para pantalla completa y Esc para salir.");
        var text = Text(content, 13, Brushes.LightGray); text.TextWrapping = TextWrapping.Wrap; text.Margin = new Thickness(0, 18, 0, 18); stack.Children.Add(text);
        var features = Text(T(
            "Use 1–4 to focus a pilot. Press the same key again for the mosaic. In Multi, click a feed to enlarge it, then another thumbnail to switch. Click the large feed or 2×2 to go back. For OBS or a TV, select Image only, Names only or Full data. Embedded OSD stays in the video. Set names, colours and grid positions under Pilots before connecting. For DJI, enable replay in Video and reconnect to save up to 30 seconds. Mark lap starts each pilot’s timer. Press L for the selected pilot or Shift+1–4 for any channel. Each subsequent press closes one lap. Start a new heat in Session report. Video also includes timed MP4 segments and an offline performance test.",
            "Usa 1–4 para ampliar un piloto. Repite la tecla para volver al mosaico. En Multi, pulsa un canal para destacarlo y una miniatura para cambiar. Pulsa la imagen grande o 2×2 para volver. Para OBS o TV elige Solo imagen, Solo nombres o Con datos. El OSD integrado en el vídeo permanece visible. Configura nombres, colores y posiciones en Pilotos antes de conectar. Para DJI, activa la repetición en Vídeo y reconecta para guardar hasta 30 segundos. Marcar vuelta inicia el cronómetro de cada piloto. Pulsa L para el seleccionado o Mayús+1–4 para cualquier canal. Cada pulsación posterior cierra una vuelta. Inicia una nueva manga en Informe. Vídeo también ofrece segmentos MP4 y una prueba local de rendimiento."), 13, Brushes.LightGray);
        if (!home && !multi) features.Text = T(
            "OBS uses this same feed. Image only hides Studio data. The goggles OSD remains. Choose Home to change applications. Always use your goggles as the primary display when flying.",
            "OBS muestra la misma imagen. Solo imagen oculta los datos de Studio. El OSD de las gafas permanece. Pulsa Inicio para cambiar de aplicación. Usa siempre las gafas como pantalla principal al volar.");
        features.TextWrapping = TextWrapping.Wrap; features.Margin = new Thickness(0, 0, 0, 18); stack.Children.Add(features);
        var manual = Button(T("Official DJI manual ↗", "Manual oficial DJI ↗"));
        manual.Click += (_, _) =>
        {
            try { Process.Start(new ProcessStartInfo("https://dl.djicdn.com/downloads/DJI_Goggles_3/DJI_Goggles_3_User_Manual_EN.pdf") { UseShellExecute = true }); }
            catch (Exception error) { MessageBox.Show(error.Message, "FPV Studio"); }
        };
        stack.Children.Add(manual);
        var folder = Button(T("Open recordings folder", "Abrir carpeta de grabaciones")); folder.Margin = new Thickness(3, 10, 3, 0);
        folder.Click += (_, _) => ShowFolder(); stack.Children.Add(folder);
        new Window { Title = "FPV Studio · Tutorial", Owner = this, Width = 680, Height = 730, MinWidth = 500, MinHeight = 400, WindowStartupLocation = WindowStartupLocation.CenterOwner, Background = new SolidColorBrush(Color.FromRgb(16, 17, 20)), Content = new ScrollViewer { Content = stack } }.ShowDialog();
    }
    private async void OnClosing(object? sender, CancelEventArgs e)
    {
        if (readyToExit) return;
        e.Cancel = true;
        if (closing) return;
        closing = true; timer.Stop(); StopExternalTiming(); clean?.Close(); updates.Cancel(); SavePreferences(); body.IsEnabled = false;
        await Task.Yield();
        await StopAll();
        await Task.WhenAll(snapshots.Append(updateTask));
        readyToExit = true; Close();
    }
    [StructLayout(LayoutKind.Sequential)] private struct NativeRect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] private struct MonitorInfo { public int Size; public NativeRect Monitor, Work; public uint Flags; }
    [DllImport("user32.dll")] private static extern IntPtr MonitorFromWindow(IntPtr window, uint flags);
    [DllImport("user32.dll", CharSet = CharSet.Auto)] [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GetMonitorInfo(IntPtr monitor, ref MonitorInfo info);

    private sealed record Choice(string? Id, string Label)
    {
        public override string ToString() => Label.Length > 24 ? Label[..23] + "…" : Label;
    }
    private sealed record DecodedFrame(long Generation, long Timestamp, VideoFrame Image);
    private sealed class Tile
    {
        public readonly int Index;
        public int Position, ColorIndex;
        public ChannelLog? Entry;
        public bool Interrupted, SavingClip;
        public RecordingProfile ActiveProfile;
        public readonly Button Clip = Button("↶ 30 s"), Retry = Button("", true), Lap = Button("");
        public readonly TextBlock ChannelNumber;
        public readonly StackPanel UsbRow = Row();
        public readonly Button FullButton = Button(""), More = Button("");
        public long RecordStart;
        public readonly TextBlock ThumbLabel = Text("", 13, Brushes.White, true);
        public readonly TextBlock ThumbIndex = Text("", 13, Mint, true);
        public readonly TextBlock ThumbStatus = Text("", 12, Muted);
        public readonly TextBlock OutputData = Text("", 16, Brushes.White, true);
        public readonly TextBlock OutputName = Text("", 16, Brushes.White, true);
        public readonly Grid OutputOverlay = new() { Visibility = Visibility.Collapsed };
        public readonly Button Thumb = Button("");
        public readonly Grid OutputCell = new() { Background = Brushes.Black, ClipToBounds = true };
        public readonly Border Surface, Identity;
        public readonly Grid Overlay = new();
        public readonly Image Video = new() { Stretch = Stretch.Uniform };
        public readonly StackPanel Placeholder = new() { VerticalAlignment = VerticalAlignment.Center, HorizontalAlignment = HorizontalAlignment.Center };
        public readonly TextBlock IdleTitle = Text("", 15, Brushes.White, true), IdleSubtitle = Text("", 11, Muted), Status = Text("", 11, Muted), Metrics = Text("", 13, Brushes.White, true);
        public readonly TextBox Name;
        public string? NameBeforeEditing;
        public readonly ComboBox Source = new() { Width = 194, FontSize = 12 };
        public readonly Button Connect = Button("", true), Record = Button(""), Snapshot = Button("PNG");
        public Task Disconnecting = Task.CompletedTask;
        public bool AutoPending, Replay;
        public FfmpegVideoSession? Session;
        public WalksnailEndpoint? Wifi;
        public WalksnailAdapter? ActiveAdapter;
        public WriteableBitmap? Bitmap;
        public DecodedFrame? Latest, Displayed;
        public bool Busy, Recording, Saving, UpdatingChoices;
        public volatile bool HasVideo;
        public long Generation, Frames, LastFrame, Attempt;
        public double Fps, Bitrate;
        public string? Error;
        public Tile(MainWindow owner, int index)
        {
            Index = index;
            ColorIndex = owner.currentLayout?[index].Color ?? index;
            Position = owner.currentLayout?[index].Position ?? index;
            var grid = new Grid { ClipToBounds = true };
            Surface = Rounded(grid, new LinearGradientBrush(Color.FromRgb(28, 30, 34), Color.FromRgb(13, 14, 17), 40)); Surface.Margin = new Thickness(4);
            grid.Children.Add(Video); grid.Children.Add(Placeholder); grid.Children.Add(Overlay);
            var goggles = new System.Windows.Shapes.Path { Width = 46, Height = 28, Stretch = Stretch.Uniform, Fill = new SolidColorBrush(Color.FromArgb(25, 212, 252, 71)), Stroke = Mint, StrokeThickness = 1, Data = Geometry.Parse("M 2 14 C 2 2 13 1 25 1 C 37 1 48 2 48 14 C 48 27 39 30 30 23 C 27 20 23 20 20 23 C 11 30 2 27 2 14 Z"), Margin = new Thickness(0, 0, 0, 14) };
            Placeholder.Children.Add(goggles); Placeholder.Children.Add(IdleTitle); IdleTitle.TextAlignment = TextAlignment.Center;
            IdleSubtitle.Margin = new Thickness(0, 10, 0, 0); IdleSubtitle.TextAlignment = TextAlignment.Center; Placeholder.Children.Add(IdleSubtitle);
            ChannelNumber = Text((index + 1).ToString("00"), 14, Mint, true);
            ChannelNumber.FontFamily = new FontFamily("Consolas");
            ChannelNumber.Margin = new Thickness(0, 0, 8, 0); ChannelNumber.VerticalAlignment = VerticalAlignment.Center;
            Clip.Click += (_, _) => owner.SaveClip(this);
            Retry.Click += async (_, _) => await owner.Reconnect(this);
            Retry.Margin = new Thickness(0, 8, 0, 0); Retry.HorizontalAlignment = HorizontalAlignment.Center;
            Placeholder.Children.Add(Retry);
            UsbRow.HorizontalAlignment = HorizontalAlignment.Center;
            UsbRow.Margin = new Thickness(0, 12, 0, 0);
            Source.Height = 36;
            UsbRow.Children.Add(Source); UsbRow.Children.Add(Connect);
            Placeholder.Children.Add(UsbRow);
            Name = new TextBox { Text = owner.names[index] ?? owner.T("Pilot ", "Piloto ") + (index + 1), Foreground = Brushes.White, Background = Brushes.Transparent, BorderThickness = new Thickness(0), FontSize = 13, FontWeight = FontWeights.SemiBold, VerticalAlignment = VerticalAlignment.Center, MaxLength = 40 };
            AutomationProperties.SetName(Name, "Channel " + (index + 1) + " name"); AutomationProperties.SetName(Source, "Channel " + (index + 1) + " USB");
            // Keep the published label stable until the operator commits the edit.
            Name.GotKeyboardFocus += (_, _) => NameBeforeEditing = Name.Text;
            Name.LostKeyboardFocus += (_, _) =>
            {
                string value = Name.Text.Trim();
                if (value.Length == 0 || value.Any(char.IsControl)) value = NameBeforeEditing ?? "";
                NameBeforeEditing = null;
                Name.Text = value;
                if (Entry != null) Entry.Name = owner.PilotName(this);
                owner.RefreshMonitor(this);
                owner.redrawOutput?.Invoke();
                owner.SavePreferences();
            };
            Name.KeyDown += (_, e) =>
            {
                if (e.Key == Key.Escape) Name.Text = NameBeforeEditing ?? Name.Text;
                if (e.Key is Key.Return or Key.Escape) { Keyboard.ClearFocus(); e.Handled = true; }
            };
            Name.MinWidth = 34; Name.MaxWidth = 186; Name.FontSize = 15;
            var identity = Row(); identity.Children.Add(ChannelNumber); identity.Children.Add(Name);
            Identity = Badge(identity, HorizontalAlignment.Left, VerticalAlignment.Top); Overlay.Children.Add(Identity);
            Record.HorizontalAlignment = HorizontalAlignment.Right; Record.VerticalAlignment = VerticalAlignment.Top;
            Record.Background = OverlayInk; Record.Margin = new Thickness(12); Record.FontFamily = new FontFamily("Consolas");
            Record.Padding = new Thickness(12, 8, 12, 8); Overlay.Children.Add(Record);
            Status.VerticalAlignment = VerticalAlignment.Bottom; Status.HorizontalAlignment = HorizontalAlignment.Left;
            Status.Margin = new Thickness(14, 0, 0, 18); Status.MaxWidth = 270; Status.TextTrimming = TextTrimming.CharacterEllipsis;
            Overlay.Children.Add(Status);
            Metrics.FontFamily = new FontFamily("Consolas");
            Overlay.Children.Add(Badge(Metrics, HorizontalAlignment.Left, VerticalAlignment.Bottom));
            var buttons = Row();
            foreach (var (b, key) in new[] { (Lap, "time"), (Clip, "replay"), (FullButton, "full"), (More, "more") })
            {
                IconButton(b, key, true); b.Padding = new Thickness(6); b.Margin = new Thickness(0);
                b.Height = 34; b.Background = Brushes.Transparent; b.BorderThickness = new Thickness(0);
                buttons.Children.Add(b);
            }
            var flag = Badge(buttons, HorizontalAlignment.Right, VerticalAlignment.Bottom);
            flag.Padding = new Thickness(4, 1, 4, 1);
            Overlay.Children.Add(flag);
            Lap.Click += (_, _) => { if (owner.multi) owner.MarkLap(index, Stopwatch.GetTimestamp()); };
            More.Click += (_, _) => owner.ChannelOptions(this);
            Snapshot.Click += (_, _) => owner.Snapshot(this);
            Surface.PreviewMouseLeftButtonDown += (_, _) =>
            {
                if (!owner.multi || owner.full) return;
                owner.selected = index; owner.RefreshDock();
            };
            Surface.MouseLeftButtonDown += (_, e) =>
            {
                if (owner.full || e.Handled) return;
                for (DependencyObject? node = e.OriginalSource as DependencyObject; node != null && node != Surface;
                    node = node is Visual ? VisualTreeHelper.GetParent(node) : LogicalTreeHelper.GetParent(node))
                    if (node is Control) return;
                if (owner.multi)
                {
                    Keyboard.ClearFocus();
                    owner.SelectCamera(index);
                    e.Handled = true;
                }
                else if (e.ClickCount == 2) owner.Fullscreen(index);
            };
            Source.SelectionChanged += (_, _) =>
            {
                if (UpdatingChoices || Busy || Session != null) return;
                if (Source.SelectedItem is not Choice selected) return;
                if (selected.Id == WifiSetup)
                {
                    owner.RefreshChoices();
                    owner.Dispatcher.BeginInvoke(() => owner.ConfigureWifi(this));
                    return;
                }
                owner.Assign(index, selected.Id);
                Error = null;
                owner.RefreshChoices();
                owner.Refresh();
            };
            Connect.Click += async (_, _) => { if (Session == null) await owner.Connect(this); else await owner.Disconnect(this); };
            Record.Click += async (_, _) => await owner.ToggleRecord(this);
            FullButton.Click += (_, _) => owner.Fullscreen(index);
        }
    }
}
