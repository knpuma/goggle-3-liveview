using System.Diagnostics;
using System.IO;
using System.Text.Json;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Automation;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using Goggles3.Core;

namespace Goggles3.Multi.Windows;

public sealed partial class MainWindow
{
    private bool hardwareDecoding = true;
    private readonly Queue<string> logs = new();
    private readonly string?[] names = new string?[4];
    private static readonly string SettingsDir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Goggle 3 LiveView");
    private static readonly string SettingsFile = Path.Combine(SettingsDir, "studio.json");
    private sealed record Preferences(bool Spanish, RecordingProfile Profile, bool LowLatency, bool AutoRecord, string?[] Names,
        bool InstantReplay = false, Pilot[]? Current = null, PilotLayout[]? Layouts = null, bool? HardwareDecoding = null);

    private void ReadPreferences()
    {
        try
        {
            if (!File.Exists(SettingsFile)) return;
            var saved = JsonSerializer.Deserialize<Preferences>(File.ReadAllText(SettingsFile));
            if (saved?.Names is not { Length: 4 } || !Enum.IsDefined(saved.Profile.Codec) || !Enum.IsDefined(saved.Profile.Quality)) return;
            profile = saved.Profile.SegmentMinutes is 0 or 5 or 10 ? saved.Profile : saved.Profile with { SegmentMinutes = 0 }; spanish = saved.Spanish; lowLatency = saved.LowLatency; autoRecord = saved.AutoRecord;
            hardwareDecoding = saved.HardwareDecoding ?? true;
            instantReplay = saved.InstantReplay;
            if (saved.Current != null && PilotLayout.Valid(new("Active", saved.Current))) currentLayout = saved.Current;
            if (saved.Layouts != null) layouts.AddRange(saved.Layouts.Where(PilotLayout.Valid));
            for (int i = 0; i < 4; i++) if (saved.Names[i] is { Length: > 0 and <= 40 } name) names[i] = name;
        }
        catch (Exception e) { notice.Text = e.Message; }
    }

    private void SavePreferences()
    {
        try
        {
            Directory.CreateDirectory(SettingsDir);
            var saved = new Preferences(spanish, profile, lowLatency, autoRecord, tiles.Select(t => (string?)PilotName(t)).ToArray(), instantReplay, CurrentPilots(), layouts.ToArray(), hardwareDecoding);
            File.WriteAllText(SettingsFile + ".new", JsonSerializer.Serialize(saved));
            File.Move(SettingsFile + ".new", SettingsFile, true);
        }
        catch (Exception e) { notice.Text = e.Message; }
    }

    private void VideoOptions()
    {
        bool single = !home && !multi;
        var stack = new StackPanel { Margin = new Thickness(24) };
        var dialog = new Window { Owner = this, Title = "FPV Studio · " + T("Video", "Vídeo"), Width = 414,
            SizeToContent = SizeToContent.Height, ResizeMode = ResizeMode.NoResize, Background = new SolidColorBrush(Color.FromRgb(16, 17, 20)),
            MaxHeight = SystemParameters.WorkArea.Height * .94,
            Content = new ScrollViewer { Content = stack, VerticalScrollBarVisibility = ScrollBarVisibility.Auto }, WindowStartupLocation = WindowStartupLocation.CenterOwner };
        stack.Children.Add(Text(T("MP4 recording", "Grabación MP4"), 21, Brushes.White, true));
        var codecs = new ComboBox { ItemsSource = new[] { "H.264  ·  AVC", "H.265  ·  HEVC" }, SelectedIndex = (int)profile.Codec };
        var quality = new ComboBox { ItemsSource = new[] { T("Balanced", "Equilibrada"), T("Compact", "Ahorro de espacio"), T("High quality", "Alta calidad") }, SelectedIndex = (int)profile.Quality };
        var segments = new ComboBox
        {
            ItemsSource = new[] { T("Single file", "Archivo único"), T("Split every 5 min", "Dividir cada 5 min"), T("Split every 10 min", "Dividir cada 10 min") },
            SelectedIndex = profile.SegmentMinutes / 5
        };
        AutomationProperties.SetName(codecs, T("Codec", "Códec"));
        AutomationProperties.SetName(quality, T("Quality", "Calidad"));
        AutomationProperties.SetName(segments, T("Recording segments", "Segmentos de grabación"));
        foreach (var choice in new[] { codecs, quality, segments })
        {
            choice.Margin = new Thickness(0, 12, 0, 0); choice.Height = 36; stack.Children.Add(choice);
        }
        var estimate = Text("", 14, Mint); stack.Children.Add(estimate); estimate.Margin = new Thickness(0, 14, 0, 0);
        RecordingProfile Selection() => new((RecordingCodec)codecs.SelectedIndex, (RecordingQuality)quality.SelectedIndex, segments.SelectedIndex * 5);
        void Describe()
        {
            int rate = Selection().Mbps;
            estimate.Text = $"1080p   ·   {rate} Mb/s   ·   ≈ {7.5 * rate:0.#} MB/min";
        }
        Describe(); codecs.SelectionChanged += (_, _) => Describe(); quality.SelectionChanged += (_, _) => Describe();
        void Note(string message)
        {
            var note = Text(message, 13, Brushes.LightGray); note.TextWrapping = TextWrapping.Wrap;
            note.Margin = new Thickness(0, 10, 0, 16); stack.Children.Add(note);
        }
        Note(T("Applies to the next recording. Requires a compatible Windows encoder.",
            "Se aplica a la próxima grabación. Requiere un codificador compatible en Windows."));
        var auto = new CheckBox { Content = T("Record on first video after connecting", "Grabar al recibir imagen tras conectar"), Foreground = Brushes.White, IsChecked = autoRecord };
        var latency = new CheckBox { Content = T("Low latency", "Baja latencia"), Foreground = Brushes.White, IsChecked = lowLatency, Margin = new Thickness(0, 16, 0, 0) };
        stack.Children.Add(auto);
        var hardware = new CheckBox { Content = T("H.264 acceleration · Direct3D 11", "Aceleración H.264 · Direct3D 11"),
            Foreground = Brushes.White, IsChecked = hardwareDecoding, Margin = new Thickness(0, 16, 0, 0) };
        stack.Children.Add(hardware);
        Note(T("On reconnect, use hardware when available. Turn off to use the CPU. UVC inputs are unaffected.",
            "Al reconectar, usa hardware si está disponible. Desactívala para usar la CPU. No afecta a las capturadoras UVC."));
        stack.Children.Add(latency);
        Note(single ? T("Applies on reconnect.", "Se aplica al reconectar.") :
            T("Applies to DJI and Wi-Fi when reconnected. If FPS drops, disable this option and reconnect.",
            "Se aplica a DJI y Wi-Fi al reconectar. Si bajan los FPS, desactívala y vuelve a conectar."));
        var replayCheck = new CheckBox { Content = T("Instant replay · up to 30 s", "Repetición instantánea · hasta 30 s"),
            Foreground = Brushes.White, IsChecked = instantReplay };
        stack.Children.Add(replayCheck);
        Note(single ? T("Reconnect to save the original H.264 as MP4. Uses up to 64 MiB of RAM.",
            "Vuelve a conectar para guardar el H.264 original en MP4. Usa hasta 64 MiB de RAM.") :
            T("DJI only. Reconnect to save original H.264 as MP4. Uses up to 64 MiB per DJI channel. Use Record for UVC and Wi-Fi.",
            "Solo DJI. Reconecta para guardar el H.264 original en MP4. Usa hasta 64 MiB por canal DJI. Para UVC y Wi-Fi usa Grabar."));
        AddBenchmark(stack, dialog, Selection, quality);
        var apply = Button(T("Apply", "Aplicar"), true); apply.IsDefault = true;
        apply.Click += (_, _) => dialog.DialogResult = true; stack.Children.Add(apply);
        if (dialog.ShowDialog() != true) return;
        hardwareDecoding = hardware.IsChecked == true;
        instantReplay = replayCheck.IsChecked == true;
        profile = Selection(); autoRecord = auto.IsChecked == true; lowLatency = latency.IsChecked == true;
        SavePreferences(); Refresh();
    }

    private void AddBenchmark(StackPanel stack, Window dialog, Func<RecordingProfile> selection, ComboBox quality)
    {
        bool idle = !closing && !stopAllBusy && !connectAllBusy && !mosaicSaving && recording == null &&
            tiles.All(t => t.Session == null && !t.Busy && !t.Recording && !t.Saving && !t.SavingClip);
        var row = Row();
        bool single = !home && !multi;
        var channelsToTest = new ComboBox { ItemsSource = new[] { "1", "2", "3", "4" }, Width = 60,
            Height = 34, SelectedIndex = multi ? 3 : 0 };
        string label = T("Channels", "Canales");
        AutomationProperties.SetName(channelsToTest, label);
        var caption = Text(label, 12, Brushes.LightGray);
        caption.VerticalAlignment = VerticalAlignment.Center; caption.Margin = new Thickness(0, 0, 8, 0);
        if (!single) { row.Children.Add(caption); row.Children.Add(channelsToTest); }
        var test = Button(T("Test performance", "Probar rendimiento"));
        test.IsEnabled = idle;
        row.Children.Add(test); stack.Children.Add(row);
        var details = Text(idle ? T("Encodes 1 s of synthetic 1080p60 video per channel with the selected settings. No USB input or decoding.",
            "Codifica 1 s de vídeo sintético 1080p60 por canal con los ajustes elegidos. Sin USB ni decodificación.") :
            T("Disconnect all channels and finish saving before testing.", "Desconecta todos los canales y espera al guardado antes de probar."), 12, Brushes.LightGray);
        if (single) details.Text = idle
            ? T("Encodes 1 s of synthetic 1080p60 video with your settings. No USB input or decoding.",
                "Codifica 1 s de vídeo sintético 1080p60 con tus ajustes. Sin USB ni decodificación.")
            : T("End active sessions before testing.", "Termina las sesiones activas antes de hacer la prueba.");
        details.TextWrapping = TextWrapping.Wrap; details.Margin = new Thickness(0, 8, 0, 16); stack.Children.Add(details);
        bool testing = false;
        dialog.Closing += (_, e) => { if (testing) e.Cancel = true; };
        test.Click += async (_, _) =>
        {
            if (testing || !idle) return;
            testing = true; stack.IsEnabled = false;
            details.Text = T("Encoding synthetic frames…", "Codificando fotogramas sintéticos…");
            try
            {
                var result = await RecordingBenchmark.RunAsync(channelsToTest.SelectedIndex + 1, selection());
                string codec = result.Profile.Codec == RecordingCodec.Hevc ? "H.265" : "H.264";
                string advice = result.MeetsTarget ? T("Keep", "Mantén") : single ? T("Try", "Prueba") : T("Try fewer channels or test", "Reduce canales o prueba");
                details.Text = $"{result.Channels} × {codec} · {result.Profile.Mbps} Mb/s · {result.Elapsed.TotalSeconds:0.00} s" +
                    $" · {result.FpsPerChannel:0.0} {T("FPS per channel", "FPS por canal")}. {advice} {quality.Items[(int)result.Recommended]}. " +
                    T("Synthetic MP4 including startup. Live performance may vary.", "MP4 sintético con arranque incluido. El rendimiento en directo puede variar.");
                details.Foreground = result.MeetsTarget ? Mint : Brushes.Khaki;
            }
            catch (Exception ex)
            {
                details.Text = T("Could not encode. Check the codec or try H.264. ", "No se pudo codificar. Comprueba el códec o prueba H.264. ") + ex.Message;
                details.Foreground = Brushes.Salmon;
            }
            finally { testing = false; stack.IsEnabled = true; }
        };
    }

    private async Task CheckUpdate()
    {
        update.IsEnabled = false; update.Content = T("Checking…", "Buscando…");
        try
        {
            var latest = await StudioUpdate.CheckAsync(updates.Token);
            if (closing) return;
            if (latest == null)
            {
                MessageBox.Show(this, T("No newer compatible version found.", "No hay una versión compatible más reciente."), "FPV Studio " + StudioUpdate.CurrentVersion);
                return;
            }
            if (MessageBox.Show(this, T($"Download {latest.Name} from GitHub?", $"¿Descargar {latest.Name} de GitHub?"),
                "FPV Studio " + latest.Version, MessageBoxButton.YesNo, MessageBoxImage.Question) != MessageBoxResult.Yes) return;
            update.Content = T("Downloading…", "Descargando…");
            string zip = await latest.DownloadAsync(updates.Token);
            if (closing) return;
            MessageBox.Show(this, T("Verified ZIP. Close FPV Studio, extract all files to a new folder and open FPV Studio.exe.",
                "ZIP verificado. Cierra FPV Studio, extrae todo en una carpeta nueva y abre FPV Studio.exe.") + "\n\n" + zip, "FPV Studio");
            Process.Start(new ProcessStartInfo("explorer.exe") { ArgumentList = { "/select,", zip } });
        }
        catch (Exception e)
        {
            if (closing) return;
            string info = e is InvalidDataException ? T("Package verification failed.", "Ha fallado la verificación del paquete.") :
                T("Could not complete the update.", "No se pudo completar la actualización.");
            MessageBox.Show(this, info + "\n" + e.Message, "FPV Studio", MessageBoxButton.OK, MessageBoxImage.Warning);
        }
        finally { update.IsEnabled = true; Refresh(); }
    }

    private void ShowFolder()
    {
        try
        {
            Directory.CreateDirectory(Folder);
            Process.Start(new ProcessStartInfo(Folder) { UseShellExecute = true });
        }
        catch (Exception error) { notice.Text = error.Message; }
    }

    private async void Snapshot(Tile tile)
    {
        if (tile.Displayed == null || closing || !tile.HasVideo) return;
        using var frame = tile.Displayed.Image.Retain();
        var task = SaveImage(tile.Index, frame.Pixels);
        snapshots.Add(task);
        try { await task; }
        finally { snapshots.Remove(task); }
    }

    private async Task SaveImage(int index, byte[] pixels)
    {
        try
        {
            string filename = Path.ChangeExtension(RecordingPath($"Channel-{index + 1}"), ".png");
            await Task.Run(() =>
            {
                var image = BitmapSource.Create(1920, 1080, 96, 96, PixelFormats.Bgr32, null, pixels, 1920 * 4);
                var png = new PngBitmapEncoder(); png.Frames.Add(BitmapFrame.Create(image));
                using var file = new FileStream(filename, FileMode.CreateNew);
                png.Save(file);
            });
            notice.Text = T("Saved · ", "Guardado · ") + filename;
        }
        catch (Exception error) { notice.Text = error.Message; }
    }

    private void Log(int index, string message)
    {
        lock (logs)
        {
            while (logs.Count >= 60) logs.Dequeue();
            logs.Enqueue($"{DateTime.Now:HH:mm:ss} · CH {index + 1} · {message}");
        }
    }

    private void ShowDiagnostics()
    {
        string messages;
        lock (logs) messages = string.Join(Environment.NewLine, logs);
        if (messages.Length == 0) messages = T("No session events.", "Sin eventos de sesión.");
        try
        {
            Directory.CreateDirectory(SettingsDir);
            File.WriteAllText(Path.Combine(SettingsDir, "diagnostic.txt"), messages);
        }
        catch (Exception e) { notice.Text = e.Message; }
        var box = new TextBox { IsReadOnly = true, Text = messages, VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
            TextWrapping = TextWrapping.Wrap, Padding = new Thickness(16), Background = Brushes.Black, Foreground = Brushes.White };
        new Window { Owner = this, Width = 670, Height = 470, WindowStartupLocation = WindowStartupLocation.CenterOwner,
            Title = T("USB diagnostics", "Diagnóstico USB"), Content = box }.ShowDialog();
    }
}
