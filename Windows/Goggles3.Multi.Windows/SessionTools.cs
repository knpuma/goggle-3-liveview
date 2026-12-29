using System.Diagnostics;
using System.IO;
using System.Text;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;
using Goggles3.Core;

namespace Goggles3.Multi.Windows;

public sealed partial class MainWindow
{
    private bool instantReplay, readingDisk;
    private double nextDiskCheck;
    private long? freeBytes;
    private int? cleanSolo => obs.ResolveFor(new CameraLayout(multi, selected, featured), focus);
    private bool liveData;
    private RecordingProfile mosaicProfile;
    private readonly List<RecordingResult> mosaicResults = [];
    private readonly List<ChannelLog> history = [];
    private readonly Button pilots = Button(""), report = Button(""), timing = Button("");
    private readonly TextBlock capacity = Text("", 12, Muted);

    private sealed class ChannelLog(int index, string name, bool replay)
    {
        public readonly int Index = index;
        public string Name = name;
        public readonly bool Replay = replay;
        public readonly DateTime Start = DateTime.Now;
        public DateTime? End;
        public readonly VideoStatistics Stats = new();
        public readonly LapClock Timer = new();
        public long EarliestMark = Stopwatch.GetTimestamp();
        public readonly List<RecordingResult> Recordings = [];
    }

    private void SetupSessionTools()
    {
        pilots.Click += (_, _) => PilotOptions();
        report.Click += (_, _) => ShowReport();
        timing.Click += (_, _) => ShowExternalTiming();
        timing.Padding = new Thickness(10,6,10,6);
        timing.Height = 40;
    }

    private void RefreshSessionTools()
    {
        LabelButton(pilots, T("Pilots", "Pilotos"));
        timing.Content = (TimingActive ? "●  " : "") + T("Timing", "Cronometraje");
        timing.Foreground = TimingActive ? Mint : Brushes.White;
        timing.ToolTip = TimingActive ? TimerProvider + " · " + timerStatus : "RotorHazard / FPVTrackside";
        LabelButton(report, T("Report", "Informe"));
        if (freeBytes is not long bytes)
        {
            capacity.Text = T("Disk · —", "Disco · —");
            return;
        }
        var active = tiles.Where(t => t.Recording && !t.Saving).Select(t => t.ActiveProfile);
        if (recording != null) active = active.Append(mosaicProfile);
        var estimate = RecordingBudget.Estimate(bytes, profile, active);
        long minutes = estimate.Minutes;
        string time = minutes == 0 ? "< 1 min" : minutes < 60 ? $"{minutes} min" : $"{minutes / 60} h {minutes % 60:00} min";
        string outputs = estimate.Outputs > 0 ? $"REC ×{estimate.Outputs}" : T("1 file", "1 archivo");
        capacity.Text = $"≈ {time}";
        capacity.Foreground = minutes < 10 ? Brushes.Salmon : Brushes.LightGray;
        capacity.ToolTip = $"{bytes / 1e9:0.#} GB  ·  {outputs}  ·  {estimate.Mbps} Mb/s\n" + T("Estimated time at the target bitrate of active recordings, or one new file when idle. Actual sizes vary.",
            "Tiempo estimado según la tasa de las grabaciones activas o un archivo nuevo en reposo. El tamaño real puede variar.");
    }

    private async Task CheckDisk(double now)
    {
        nextDiskCheck = now + 10;
        readingDisk = true;
        try
        {
            freeBytes = await Task.Run(() =>
            {
                string folder = Path.GetFullPath(Folder);
                // The Videos folder may be redirected to a network share or mounted volume.
                while (!Directory.Exists(folder))
                    folder = Path.GetDirectoryName(folder) ?? throw new DirectoryNotFoundException();
                if (!GetDiskFreeSpaceExW(folder, out ulong available, out _, out _)) throw new IOException();
                return checked((long)available);
            });
        }
        catch (Exception) { freeBytes = null; }
        finally { readingDisk = false; }
        if (!closing) RefreshSessionTools();
    }

    [System.Runtime.InteropServices.DllImport("kernel32.dll", ExactSpelling = true, CharSet = System.Runtime.InteropServices.CharSet.Unicode)]
    private static extern bool GetDiskFreeSpaceExW(string directory, out ulong available, out ulong total, out ulong free);

    private void RefreshChannel(Tile tile)
    {
        tile.ChannelNumber.Foreground = palette[tile.ColorIndex];
        tile.Name.Foreground = Brushes.White;
        string pilot = PilotName(tile);
        var timer = tile.Entry?.Timer;
        string lapCaption = T("Mark lap", "Marcar vuelta");
        if (timer?.Running(Stopwatch.GetTimestamp()) is { } elapsed)
            lapCaption += $"  ·  {timer.LapCount + 1}  {FormatTime(elapsed, false)}";
        tile.Lap.IsEnabled = timer != null && !tile.Busy && !closing && !stopAllBusy;
        tile.Lap.ToolTip = lapCaption + "   " + T("First press starts the clock. Press again at each crossing. Shift+", "La primera pulsación inicia el cronómetro. Repite al cruzar la meta. Mayús+") + (tile.Index + 1);
        AutomationProperties.SetName(tile.Lap, $"{lapCaption} · {pilot}");
        AutomationProperties.SetName(tile.Name, T("Pilot ", "Piloto ") + (tile.Index + 1));
        tile.Name.ToolTip = T("Edit pilot name · Enter to apply · Esc to cancel", "Editar piloto · Intro para aplicar · Esc para cancelar");
        AutomationProperties.SetName(tile.Source, multi ? T($"Video input · {pilot}", $"Entrada de vídeo · {pilot}") : "USB");
        bool buffered = tile.Session?.ReplayEnabled == true;
        tile.Clip.IsEnabled = buffered && !tile.SavingClip && !tile.Busy && !closing && !stopAllBusy;
        tile.Clip.ToolTip = buffered ? T("Save the last 30 seconds · original H.264", "Guardar los últimos 30 segundos · H.264 original")
            : (IsCapture(tile) || IsWifi(tile)) ? T("Instant replay requires a DJI feed. Use Record for this input.", "La repetición necesita una señal DJI. Usa Grabar para esta entrada.")
            : T("Enable instant replay in Video and reconnect", "Activa la repetición en Vídeo y vuelve a conectar");
        ToolTipService.SetShowOnDisabled(tile.Clip, true);
        AutomationProperties.SetName(tile.Clip, multi ? $"{pilot} · {tile.Clip.ToolTip}" : (string)tile.Clip.ToolTip);
        tile.Retry.Visibility = Visibility.Collapsed;
        tile.Placeholder.Children[0].Visibility = Visibility.Visible;
        tile.IdleTitle.Foreground = Brushes.White;
        long now = Stopwatch.GetTimestamp();
        var summary = tile.Entry?.Stats.Read(now);
        bool frozen = summary?.Frozen == true;
        if (!frozen && !tile.Interrupted) return;
        long last = summary?.Last ?? tile.LastFrame;
        int seconds = (int)Stopwatch.GetElapsedTime(last, now).TotalSeconds;
        string message = frozen ? T("Video frozen", "Vídeo congelado") : T("Signal lost", "Señal perdida");
        tile.Status.Text = $"●  {message}  ·  {seconds} s";
        tile.Status.Foreground = tile.IdleTitle.Foreground = Brushes.Salmon;
        tile.Placeholder.Children[0].Visibility = Visibility.Collapsed;
        tile.Placeholder.Visibility = Visibility.Visible;
        tile.IdleTitle.Text = message;
        bool available = Available(tile);
        tile.IdleSubtitle.Text = T($"Last frame {seconds} s ago", $"Último fotograma hace {seconds} s") +
            (available || tile.Replay ? "" : IsWifi(tile) ? T("  ·  Check Wi-Fi", "  ·  Revisa la Wi-Fi") : T("  ·  Check USB", "  ·  Revisa el USB"));
        tile.Retry.Visibility = ShowIf(!full && !tile.Replay);
        tile.Retry.Content = T("Reconnect", "Reconectar");
        AutomationProperties.SetName(tile.Retry, multi ? $"{tile.Retry.Content} · {pilot}" : (string)tile.Retry.Content);
        tile.Retry.IsEnabled = available && !tile.Busy && !closing && !stopAllBusy && !tile.Saving;
    }

    private async Task Reconnect(Tile tile)
    {
        string? adapter = assignments[tile.Index];
        if (adapter == null || tile.Busy || closing || stopAllBusy || tile.Saving || tile.Replay) return;
        var session = tile.Session;
        long attempt = tile.Attempt;
        if (tile.Recording || (recording != null && tiles.Count(t => t.Session != null) == 1))
        {
            if (MessageBox.Show(this, T("Reconnecting will finish this channel's recording and any mosaic with no other pilot. Continue?",
                "Reconectar cerrará la grabación del canal y el mosaico si no queda otro piloto. ¿Continuar?"),
                "FPV Studio", MessageBoxButton.YesNo, MessageBoxImage.Question) != MessageBoxResult.Yes) return;
        }
        if (tile.Session != session || tile.Attempt != attempt || stopAllBusy || closing) return;
        await Disconnect(tile);
        if (tile.Attempt == attempt && assignments[tile.Index] == adapter) await Connect(tile);
    }

    private async void SaveClip(Tile tile)
    {
        if (tile.Session is not { ReplayEnabled: true } session || tile.SavingClip || closing) return;
        tile.SavingClip = true;
        Refresh();
        var task = WriteClip(session, tile.Index);
        snapshots.Add(task);
        try { await task; }
        finally { snapshots.Remove(task); tile.SavingClip = false; Refresh(); }
    }

    private async Task WriteClip(FfmpegVideoSession session, int index)
    {
        try
        {
            string path = RecordingPath($"Replay-{index + 1}");
            await session.SaveReplayAsync(path);
            notice.Text = T("Saved · ", "Guardado · ") + path;
        }
        catch (InvalidOperationException) { notice.Text = T("Waiting for a keyframe. Try again shortly.", "Esperando fotograma clave. Vuelve a intentarlo en unos segundos."); }
        catch (Exception error) { notice.Text = T("Could not save replay · ", "No se pudo guardar la repetición · ") + error.Message; }
    }

    private bool SwitchPilot(KeyEventArgs e)
    {
        if (home || !multi || closing || Keyboard.Modifiers is not (ModifierKeys.None or ModifierKeys.Shift) ||
            Keyboard.FocusedElement is TextBoxBase or ComboBox or ComboBoxItem || tiles.Any(t => t.Source.IsDropDownOpen)) return false;
        int channel = e.Key switch
        {
            >= Key.D1 and <= Key.D4 => e.Key - Key.D1,
            >= Key.NumPad1 and <= Key.NumPad4 => e.Key - Key.NumPad1,
            _ => -1
        };
        if ((channel >= 0 && Keyboard.Modifiers == ModifierKeys.Shift) || (e.Key == Key.L && Keyboard.Modifiers == ModifierKeys.None))
        {
            e.Handled = true;
            if (!e.IsRepeat && !MarkLap(channel >= 0 ? channel : focus ?? selected, Stopwatch.GetTimestamp()))
                notice.Text = T("Connect the pilot to mark a lap.", "Conecta al piloto para marcar una vuelta.");
            return true;
        }
        if (channel < 0) return false;
        e.Handled = true;
        if (e.IsRepeat) return true;
        SelectCamera(channel);
        return true;
    }

    private void SelectCamera(int channel)
    {
        if (!multi || home) return;
        var view = new CameraLayout(multi, selected, focus ?? featured).Select(channel);
        (selected, featured) = (view.Selected, view.Featured);
        focus = null;
        ApplyLayout();
    }

    private static string FormatTime(TimeSpan time, bool milliseconds = true) =>
        $"{(int)time.TotalMinutes:00}:{time.Seconds:00}" + (milliseconds ? $".{time.Milliseconds:000}" : "");

    // Dispatcher entry point. Slots are zero-based, timestamps are Stopwatch ticks.
    public bool MarkLap(int slot, long monotonicTimestamp)
    {
        VerifyAccess();
        if (closing || stopAllBusy || (uint)slot >= (uint)tiles.Length || tiles[slot].Busy ||
            tiles[slot].Entry is not { } entry || monotonicTimestamp < entry.EarliestMark ||
            monotonicTimestamp > Stopwatch.GetTimestamp()) return false;
        entry.EarliestMark = monotonicTimestamp + 1;
        var completed = entry.Timer.Mark(monotonicTimestamp);
        if (multi) notice.Text = entry.Name + "   ·   " + (completed is { } duration
            ? T("Lap ", "Vuelta ") + entry.Timer.LapCount + "   ·   " + FormatTime(duration)
            : T("Timer started", "Cronómetro iniciado"));
        RefreshChannel(tiles[slot]);
        return true;
    }

    public void NewHeat(int slot)
    {
        VerifyAccess();
        if ((uint)slot >= (uint)tiles.Length || tiles[slot].Entry is not { } entry) return;
        entry.Timer.NextHeat();
        entry.EarliestMark = Stopwatch.GetTimestamp();
        RefreshChannel(tiles[slot]);
    }

    private static void Place(UIElement cell, Tile tile, int? solo)
    {
        cell.Visibility = ShowIf(solo == null || solo == tile.Index);
        Grid.SetRow(cell, solo == null ? tile.Position / 2 : 0);
        Grid.SetColumn(cell, solo == null ? tile.Position % 2 : 0);
        Grid.SetRowSpan(cell, solo == null ? 1 : 2);
        Grid.SetColumnSpan(cell, solo == null ? 1 : 2);
    }

    private void ShowReport()
    {
        string title = T("Session report", "Informe de sesión");
        var text = new StringBuilder($"FPV Studio   ·   {title}   ·   {DateTime.Now:g}\n\n");
        long now = Stopwatch.GetTimestamp();
        void RecordingSummary(List<RecordingResult> results)
        {
            if (results.Count == 0) { text.AppendLine(T("No finished recording", "Sin grabación finalizada")); return; }
            text.AppendLine($"MP4  ·  {T("Saved", "Guardados")} {results.Sum(r => r.Segments)}   ·   {T("Errors", "Errores")} {results.Count(r => r.Error != null)}   ·   {T("Dropped frames", "Fotogramas omitidos")} {results.Sum(r => r.Dropped)}");
        }
        if (history.Count == 0) text.AppendLine(T("No connections yet.", "Todavía no hay conexiones."));
        foreach (var row in history)
        {
            var sample = row.Stats.Read(now);
            text.Append($"{row.Index + 1:00}   {row.Name}   ·   {row.Start:T} – {row.End?.ToString("T") ?? T("now", "ahora")}");
            if (row.Replay) text.Append(T("  ·  Local replay", "  ·  Reproducción local"));
            text.AppendLine();
            text.AppendLine($"{sample.Frames} {T("frames", "fotogramas")}   ·   {sample.Fps:0.0} FPS   ·   {T("Interruptions", "Cortes")} {sample.Interruptions}");
            RecordingSummary(row.Recordings);
            foreach (var heat in row.Timer.Laps.GroupBy(l => l.Heat))
            {
                text.AppendLine($"{T("Heat", "Manga")} {heat.Key}   ·   {T("Best lap", "Mejor vuelta")} {FormatTime(heat.Min(l => l.Duration))}");
                text.AppendLine(string.Join("    ", heat.Select((lap, i) => $"#{i + 1}  {FormatTime(lap.Duration)}")));
            }
            if (row.End == null && row.Timer.Running(now) is { } current)
                text.AppendLine(T("In progress · ", "En curso · ") + FormatTime(current));
            text.AppendLine();
        }
        if (mosaicResults.Count > 0) { text.AppendLine(T("Mosaic", "Mosaico")); RecordingSummary(mosaicResults); }
        text.AppendLine(T(
            "\nOne row per connection since startup. Average decoded FPS from the first frame, including pauses. Interruptions count gaps ≥3 s or unexpected disconnects after video starts. Dropped frames are queue losses in finished MP4 recordings only. USB packet loss is not measured. Lap times are measured between successive marks for each pilot.",
            "\nUna fila por conexión desde el inicio. FPS medios decodificados desde el primer fotograma, incluidas las pausas. Los cortes cuentan pausas ≥3 s o desconexiones imprevistas tras recibir vídeo. Los fotogramas omitidos se miden en la cola de los MP4 finalizados. No se mide la pérdida de paquetes USB. Las vueltas se cronometran entre marcas sucesivas de cada piloto."));
        var panel = new DockPanel { Margin = new Thickness(22) };
        var save = Button(T("Save report · TXT", "Guardar informe · TXT"), true);
        var dialog = new Window { Owner = this, Width = 620, Height = 470, WindowStartupLocation = WindowStartupLocation.CenterOwner,
            Background = new SolidColorBrush(Color.FromRgb(16, 17, 20)), Title = "FPV Studio · " + title, Content = panel };
        save.Click += (_, _) =>
        {
            try
            {
                string path = Path.ChangeExtension(RecordingPath("Session"), ".txt");
                using (var file = new StreamWriter(new FileStream(path, FileMode.CreateNew))) file.Write(text.ToString());
                notice.Text = T("Saved · ", "Guardado · ") + path;
                dialog.Close();
            }
            catch (Exception ex) { MessageBox.Show(dialog, ex.Message, title); }
        };
        var next = Button(T("New heat", "Nueva manga"));
        next.IsEnabled = tiles.Any(t => t.Entry != null);
        next.Click += (_, _) =>
        {
            if (MessageBox.Show(dialog, T("Reset all pilot clocks? Completed laps stay in the report.",
                "¿Reiniciar los cronómetros de todos los pilotos? Se conservan las vueltas completadas en el informe."),
                title, MessageBoxButton.YesNo) != MessageBoxResult.Yes) return;
            foreach (var tile in tiles) NewHeat(tile.Index);
            notice.Text = T("New heat · mark the first crossing to start each timer.", "Nueva manga · marca el primer paso para iniciar cada cronómetro.");
            Refresh(); dialog.Close();
        };
        var actions = Row(); actions.Children.Add(save); actions.Children.Add(next);
        DockPanel.SetDock(actions, Dock.Bottom); panel.Children.Add(actions);
        var content = new TextBox { IsReadOnly = true, Text = text.ToString(), VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
            TextWrapping = TextWrapping.Wrap, Background = Brushes.Transparent, Foreground = Brushes.White, BorderThickness = new Thickness(0),
            FontSize = 14, Margin = new Thickness(0, 0, 0, 16) };
        AutomationProperties.SetName(content, title);
        panel.Children.Add(content);
        dialog.ShowDialog();
    }
}
