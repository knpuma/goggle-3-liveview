using System.Diagnostics;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Automation;
using System.Windows.Media;

namespace Goggles3.Multi.Windows;

public sealed partial class MainWindow
{
    private CancellationTokenSource? timingRequest;
    private bool TimingActive => timingRequest != null;
    private string timerHost = "127.0.0.1", timerPort = "5000", timerStatus = "";
    private int[] timerSeats = [1, 0, 0, 0], timerPilots = [1, 0, 0, 0];
    private bool useTrackside;
    private string TimerProvider => useTrackside ? "FPVTrackside" : "RotorHazard";
    private Action? redrawTiming;

    private void StopExternalTiming()
    {
        timingRequest?.Cancel();
        timingRequest = null;
        timerStatus = T("Stopped", "Detenido");
        redrawTiming?.Invoke();
    }

    private void ShowExternalTiming()
    {
        var stack = new StackPanel { Margin = new Thickness(24) };
        var dialog = new Window
        {
            Owner = this, Title = "FPV Studio · " + T("Timing", "Cronometraje"), Width = 520, SizeToContent = SizeToContent.Height,
            MaxHeight = SystemParameters.WorkArea.Height * .94, Background = new SolidColorBrush(Color.FromRgb(16, 17, 20)),
            Content = new ScrollViewer { Content = stack, VerticalScrollBarVisibility = ScrollBarVisibility.Auto },
            WindowStartupLocation = WindowStartupLocation.CenterOwner
        };
        stack.Children.Add(Text(T("External timing", "Cronometraje externo"), 21, Brushes.White, true));
        TextBlock Note(string line)
        {
            var note = Text(line, 13, Brushes.LightGray);
            note.TextWrapping = TextWrapping.Wrap;
            note.Margin = new Thickness(0, 10, 0, 12);
            stack.Children.Add(note); return note;
        }
        Note(T("Read-only JSON API · local IPv4. No pilot names or video are sent.",
               "API JSON de solo lectura · IPv4 local. No se envían nombres ni vídeo."));
        var fields = new StackPanel();
        stack.Children.Add(fields);
        TextBox Field(StackPanel row, string label, string value, int width)
        {
            row.Children.Add(Text(label + "  ", 13, Brushes.White));
            var field = new TextBox { Text = value, Width = width, Height = 28, Margin = new Thickness(0,0,14,0) };
            AutomationProperties.SetName(field, label);
            row.Children.Add(field);
            return field;
        }
        var provider = new ComboBox { ItemsSource = new[] { "RotorHazard", "FPVTrackside" },
            SelectedIndex = useTrackside ? 1 : 0, Height = 34, Margin = new Thickness(0, 0, 0, 10) };
        AutomationProperties.SetName(provider, T("Timing system", "Sistema de cronometraje"));
        fields.Children.Add(provider);
        var address = Row();
        fields.Children.Add(address);
        var host = Field(address, "IP", timerHost, 194);
        var port = Field(address, T("Port", "Puerto"), timerPort, 68);
        var mapping = new ComboBox[4];
        for (int i = 0; i < 4; i++)
        {
            var row = Row();
            row.Margin = new Thickness(0, 8, 0, 0);
            var label = Text($"{i+1}   {PilotName(tiles[i])}", 14, Brushes.White);
            label.Width = 256; label.ToolTip = label.Text;
            label.TextTrimming = TextTrimming.CharacterEllipsis;
            row.Children.Add(label);
            mapping[i] = new ComboBox { Width = 150, Height = 29 };
            AutomationProperties.SetName(mapping[i], label.Text);
            row.Children.Add(mapping[i]);
            fields.Children.Add(row);
        }
        var guidance = Text(T("Use the exact, unique name of each FPVTrackside pilot, including capital letters. A race or pilot change stops timing.",
            "Usa el nombre exacto de cada piloto de FPVTrackside, incluidas las mayúsculas y sin duplicados. Un cambio de manga o de pilotos detiene el cronometraje."), 13, Brushes.LightGray);
        guidance.Margin = new Thickness(0, 10, 0, 0); guidance.TextWrapping = TextWrapping.Wrap;
        stack.Children.Add(guidance);
        Note(T("Connect with video before the heat. Starts a new timer per mapped channel. First new crossing starts the clock. Do not mix with manual marks.",
               "Conecta con vídeo antes de la manga. Reinicia los cronómetros asignados. El primer paso nuevo inicia el tiempo. Evita las marcas manuales."));
        var live = Button("", true);
        stack.Children.Add(live);
        var savedInfo = Note(T("Saved race · view crossing intervals without changing the session. Use this if live JSON is unavailable.",
               "Manga guardada · consulta intervalos sin cambiar la sesión. Usa esta opción si falla el JSON en directo."));
        var query = Row();
        stack.Children.Add(query);
        var heat = Field(query, T("Heat ID", "ID manga"), "1", 50);
        var round = Field(query, T("Round", "Ronda"), "1", 50);
        var load = Button(T("Load", "Consultar"));
        query.Children.Add(load);
        var state = Text("", 13, Mint);
        state.TextWrapping = TextWrapping.Wrap;
        state.Margin = new Thickness(0,12,0,12);
        stack.Children.Add(state);
        var done = Button(T("Close", "Cerrar"));
        done.Click += (_, _) => dialog.Close();
        stack.Children.Add(done);
        void UpdateProvider()
        {
            string off = T("Off", "Apagado");
            string[] options = useTrackside ? [off, T("On", "Activado")] :
                [off, .. Enumerable.Range(1, 16).Select(n => T("Seat ", "Puesto ") + n)];
            for (int i = 0; i < mapping.Length; i++)
            {
                mapping[i].ItemsSource = options;
                mapping[i].SelectedIndex = useTrackside ? timerPilots[i] : timerSeats[i];
            }
            guidance.Visibility = ShowIf(useTrackside);
            savedInfo.Visibility = query.Visibility = ShowIf(!useTrackside);
        }
        provider.SelectionChanged += (_, _) =>
        {
            useTrackside = provider.SelectedIndex == 1;
            port.Text = timerPort = useTrackside ? "8080" : "5000";
            state.Text = timerStatus = "";
            UpdateProvider();
        };
        UpdateProvider();
        redrawTiming = () =>
        {
            live.Content = TimingActive ? T("Stop", "Detener") : T("Connect live", "Conectar en directo");
            fields.IsEnabled = query.IsEnabled = !TimingActive;
            state.Text = timerStatus;
        };
        void Begin(bool saved)
        {
            if (TimingActive) { StopExternalTiming(); return; }
            if (saved && useTrackside) return;
            var choices = mapping.Select(item => item.SelectedIndex).ToArray();
            int[] slots = Enumerable.Range(0,4).Where(i => choices[i] > 0).ToArray();
            timerHost = host.Text.Trim(); timerPort = port.Text.Trim();
            TracksideTiming? trackside = null;
            if (useTrackside)
            {
                timerPilots = choices;
                try { trackside = new TracksideTiming(slots.ToDictionary(i => i, i => tiles[i].Name.Text)); }
                catch (ArgumentException)
                {
                    state.Text = T("Enable at least one channel and use unique pilot names.",
                        "Activa al menos un canal y usa nombres de piloto distintos.");
                    return;
                }
            }
            else
            {
                timerSeats = choices;
                if (slots.Length == 0 || slots.Select(i => timerSeats[i]).Distinct().Count() != slots.Length)
                { state.Text = T("Assign different seats.", "Asigna puestos distintos."); return; }
            }
            if (!saved && slots.Any(i => tiles[i].Entry == null || !tiles[i].HasVideo))
            { state.Text = T("Connect video on each assigned channel.", "Conecta vídeo en cada canal asignado."); return; }
            try
            {
                int p = int.Parse(timerPort);
                int? h = saved ? int.Parse(heat.Text) : null, r = saved ? int.Parse(round.Text) : null;
                if (trackside != null) TracksideTiming.Endpoint(timerHost, p);
                else RotorTiming.Endpoint(timerHost, p, h, r);
                _ = ReadTiming(slots, p, h, r, trackside);
            }
            catch (Exception)
            {
                state.Text = saved ? T("Check local IP, port and race IDs.", "Revisa la IP local, el puerto y los identificadores.") :
                    T("Check the local IP and port.", "Revisa la IP local y el puerto.");
            }
        }
        live.Click += (_, _) => Begin(false);
        load.Click += (_, _) => Begin(true);
        redrawTiming();
        try { dialog.ShowDialog(); }
        finally { redrawTiming = null; }
    }

    private async Task ReadTiming(int[] slots, int port, int? heat, int? round, TracksideTiming? trackside)
    {
        using var request = new CancellationTokenSource();
        timingRequest = request;
        var entries = tiles.Select(t => t.Entry).ToArray();
        var cursors = tiles.Select(_ => new RotorCursor()).ToArray();
        var expected = entries.Select(e => e?.EarliestMark ?? 0L).ToArray();
        var pilotNames = tiles.Select(t => t.Name.Text).ToArray();
        int Key(int slot) => trackside == null ? timerSeats[slot] - 1 : slot;
        bool first = true;
        int count = 0;
        timerStatus = T("Connecting…", "Conectando…"); redrawTiming?.Invoke();
        try
        {
            while (true)
            {
                var response = trackside == null
                    ? await RotorTiming.ReadAsync(timerHost, port, heat, round, request.Token)
                    : await trackside.ReadAsync(timerHost, port, request.Token);
                request.Token.ThrowIfCancellationRequested();
                if (heat.HasValue)
                {
                    timerStatus = string.Join("\n", slots.Select(i =>
                    {
                        var stamps = response.GetValueOrDefault(timerSeats[i] - 1) ?? [];
                        var times = stamps.Zip(stamps.Skip(1), (a,b) => $"{(b-a)/1000:0.000} s");
                        return $"{PilotName(tiles[i])}  ·  " + (stamps.Length > 1 ? string.Join("  /  ", times) : "—");
                    }));
                    return;
                }
                if (slots.Any(i => !ReferenceEquals(tiles[i].Entry, entries[i]) || !response.ContainsKey(Key(i)) ||
                    entries[i]!.EarliestMark != expected[i] || (trackside != null && tiles[i].Name.Text != pilotNames[i])))
                    throw new InvalidDataException();
                // Validate all histories before applying marks to any pilot.
                long now = Stopwatch.GetTimestamp();
                var newMarks = slots.ToDictionary(i => i, i => cursors[i].Next(response[Key(i)], now));
                foreach (int i in slots)
                {
                    if (first) NewHeat(i);
                    foreach (long at in newMarks[i])
                    {
                        if (!MarkLap(i, at)) throw new InvalidDataException();
                        count++;
                    }
                    expected[i] = entries[i]!.EarliestMark;
                }
                first = false;
                timerStatus = T($"Connected  ·  {count} new crossings", $"Conectado  ·  {count} pasos nuevos");
                redrawTiming?.Invoke();
                await Task.Delay(1000, request.Token);
            }
        }
        catch (OperationCanceledException) when (request.IsCancellationRequested) { }
        catch (Exception)
        {
            if (request != timingRequest) return;
            if (!first)
                timerStatus = T("Timing stopped. Check the connection, pilots, manual marks and race before restarting.",
                    "Cronometraje detenido. Revisa la conexión, los pilotos, las marcas manuales y la manga antes de reiniciar.");
            else if (trackside != null)
                timerStatus = T("Check the address, current race and exact pilot names in FPVTrackside.",
                    "Revisa la dirección, la manga actual y los nombres exactos en FPVTrackside.");
            else
                timerStatus = T("JSON unavailable. Check address and seats, or load a saved race.",
                    "JSON no disponible. Revisa dirección y puestos o consulta una manga guardada.");
            if (home || multi) notice.Text = TimerProvider + " · " + timerStatus;
        }
        finally
        {
            if (!first)
                foreach (int i in slots)
                    if (entries[i] is { } entry && entry.EarliestMark == expected[i] && entry.Timer.Running(Stopwatch.GetTimestamp()) != null)
                        entry.Timer.NextHeat();
            if (timingRequest == request) { timingRequest = null; redrawTiming?.Invoke(); }
        }
    }
}
