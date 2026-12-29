using System.Windows.Threading;
using System.IO;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using Goggles3.Core;

namespace Goggles3.Multi.Windows;

public sealed partial class MainWindow
{
    private bool home = true, multi, lowLatency, autoRecord, readyToExit;
    private int selected;
    private int? focus, featured;
    private RecordingProfile profile;
    private TaskCompletionSource allStopped = new(TaskCreationOptions.RunContinuationsAsynchronously);
    private Task updateTask = Task.CompletedTask;
    private readonly CancellationTokenSource updates = new();
    private readonly HashSet<Task> snapshots = [];
    private readonly Button start = Button(""), update = Button(""),
        video = Button(""), output = Button(""), files = Button(""), resume = Button("", true), settings = Button(""),
        times = Button(""), homePilots = Button(""), homeReport = Button(""), usbMenu = Button(""),
        capture = Button(""), rewind = Button(""), mark = Button(""), recordPilot = Button("", true), expand = Button("");
    private readonly Grid stage = new() { Background = StageInk, ClipToBounds = true };
    private readonly UniformGrid rack = new() { Columns = 1, Rows = 3, HorizontalAlignment = HorizontalAlignment.Right };
    private readonly StackPanel landing = new() { VerticalAlignment = VerticalAlignment.Center, MaxWidth = 1360, Margin = new Thickness(42,0,42,0) };
    private readonly TextBlock modeBadge = Text("", 16, Mint, true);
    private readonly TextBlock status = Text("", 15, Muted), rec = Text("", 12, Brushes.Salmon, true);
    private readonly Grid header = new(), cleanGrid = new() { Width = 1920, Height = 1080, Background = Brushes.Black };
    private readonly Border navigation = new(), footer = new(), statusLine = new();
    private readonly DispatcherTimer toastTimer = new() { Interval = TimeSpan.FromSeconds(6) };
    private Window? clean;
    private static StackPanel Row() => new() { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center };
    private static BitmapImage Asset(string name) => new(new Uri($"pack://application:,,,/{name}.png"));
    private static Image Logo(string name, int size) => new() { Source = Asset(name), Width = size, Height = size, Margin = new Thickness(0, 0, 10, 0) };
    private static Visibility ShowIf(bool enabled) => enabled ? Visibility.Visible : Visibility.Collapsed;

    private void SetupStudio()
    {
        SetupSessionTools();
        var brand = Row();
        brand.HorizontalAlignment = HorizontalAlignment.Left;
        brand.Children.Add(Logo("FPVStudio", 42));
        brand.Children.Add(Headline("FPV STUDIO", 24));
        brand.Children.Add(Tagline("/  " + StudioUpdate.CurrentVersion, Mint));
        rec.Margin = new Thickness(14, 0, 0, 0); rec.VerticalAlignment = VerticalAlignment.Center; brand.Children.Add(rec);
        header.Children.Add(brand);
        var route = Row();
        IconButton(start, "home");
        route.Children.Add(start);
        modeBadge.Margin = new Thickness(18, 0, 0, 0);
        modeBadge.VerticalAlignment = VerticalAlignment.Center;
        route.Children.Add(modeBadge);
        navigation.Child = route;
        navigation.HorizontalAlignment = HorizontalAlignment.Center; navigation.VerticalAlignment = VerticalAlignment.Center;
        header.Children.Add(navigation);
        var actions = Row(); actions.HorizontalAlignment = HorizontalAlignment.Right;
        foreach (var (b, key) in new[] { (pilots, "group"), (times, "time"), (report, "chart"), (settings, "settings"), (tutorial, "help") })
        {
            IconButton(b, key, b == settings || b == tutorial);
            b.Padding = new Thickness(11, 6, 11, 6);
        }
        settings.Width = settings.Height = tutorial.Width = tutorial.Height = 44;
        settings.Padding = tutorial.Padding = new Thickness(0);
        language.Height = update.Height = 44;
        foreach (var b in new[] { update, language, pilots, times, report, settings, tutorial }) actions.Children.Add(b);
        header.Children.Add(actions);
        body.Children.Add(new Border { Child = header, Padding = new Thickness(34, 0, 34, 0), BorderBrush = Hairline, BorderThickness = new Thickness(0,0,0,1) });
        Grid.SetRow(landing, 1); body.Children.Add(landing);
        var links = Row(); links.HorizontalAlignment = HorizontalAlignment.Right;
        foreach (var (b, key) in new[] { (files, "folder"), (homeReport, "chart"), (homePilots, "group") })
        {
            IconButton(b, key);
            b.Background = Brushes.Transparent; b.BorderThickness = new Thickness(0); b.Foreground = Muted;
            links.Children.Add(b);
        }
        var homeStatus = Row(); homeStatus.HorizontalAlignment = HorizontalAlignment.Left;
        homeStatus.Children.Add(Text("●   ", 15, Mint)); homeStatus.Children.Add(status); homeStatus.Children.Add(resume);
        status.VerticalAlignment = VerticalAlignment.Center;
        resume.Margin = new Thickness(20,0,0,0);
        var homeFooter = new Grid(); homeFooter.Children.Add(homeStatus); homeFooter.Children.Add(links);
        statusLine.Child = homeFooter; statusLine.Margin = new Thickness(44,0,30,0);
        Grid.SetRow(statusLine, 3); body.Children.Add(statusLine);
        stage.SizeChanged += (_, _) => MeasureStage();
        stage.Children.Add(rack);
        for (int i = 0; i < 2; i++) { cleanGrid.RowDefinitions.Add(new()); cleanGrid.ColumnDefinitions.Add(new()); }
        foreach (var tile in tiles) CreateMirrors(tile);
        SetupDock();
        start.Click += (_, _) => { home = true; ApplyLayout(); };
        resume.Click += (_, _) => OpenMode(multi);
        update.Click += (_, _) => updateTask = CheckUpdate();
        video.Click += (_, _) => VideoOptions();
        output.Click += (_, _) => OutputOptions();
        settings.Click += (_, _) => SettingsMenu();
        files.Click += (_, _) => ShowFolder();
        homeReport.Click += (_, _) => ShowReport();
        homePilots.Click += (_, _) => PilotOptions();
        times.Click += (_, _) => ShowLiveTimes();
        notice.TextWrapping = TextWrapping.Wrap; notice.MaxWidth = 740; notice.FontSize = 14; notice.Foreground = Brushes.White;
        var toast = Badge(notice, HorizontalAlignment.Center, VerticalAlignment.Bottom);
        toast.Margin = new Thickness(20, 0, 20, 60); toast.IsHitTestVisible = false;
        toast.Visibility = Visibility.Collapsed; Grid.SetRow(toast, 1); body.Children.Add(toast);
        toastTimer.Tick += (_, _) => { toastTimer.Stop(); toast.Visibility = Visibility.Collapsed; notice.Text = ""; };
        System.ComponentModel.DependencyPropertyDescriptor.FromProperty(TextBlock.TextProperty, typeof(TextBlock)).AddValueChanged(notice, (_, _) =>
        {
            toastTimer.Stop();
            toast.Visibility = ShowIf(!full && !string.IsNullOrEmpty(notice.Text));
            if (toast.Visibility == Visibility.Visible) toastTimer.Start();
        });
        BuildHome(); ApplyLayout();
        Loaded += async (_, _) =>
        {
            var args = Environment.GetCommandLineArgs();
            int replay = Array.IndexOf(args, "--replay");
            if (replay < 0 || replay + 1 >= args.Length) return;
            OpenMode(false);
            try { StartSession(tiles[0], null, Path.GetFullPath(args[replay + 1])); }
            catch (Exception ex) { notice.Text = ex.Message; await Disconnect(tiles[0]); }
        };
    }

    private void OpenMode(bool useMulti)
    {
        if (!home) return;
        if (!useMulti)
        {
            // Leave all reserved Multi inputs and active recordings intact.
            var liveSource = CameraLayout.LiveSource(selected, tiles.Select(t =>
                t.HasVideo ? SourceState.Receiving : t.Session != null ? SourceState.Connected :
                Available(t) ? SourceState.Attached : SourceState.Empty).ToArray(), assignments);
            if (liveSource == null)
            {
                notice.Text = T("LiveView needs a DJI channel. Free one in Multi by selecting Unassigned.",
                    "LiveView necesita un canal DJI. Libera uno en Multi con Sin asignar.");
                return;
            }
            timesWindow?.Close();
            selected = liveSource.Value;
        }
        else lastCaptureScan = -3;
        home = false; multi = useMulti; featured = focus = null;
        RefreshChoices();
        ApplyLayout();
    }

    private void ApplyLayout()
    {
        landing.Visibility = statusLine.Visibility = update.Visibility = language.Visibility = ShowIf(home);
        stage.Visibility = ShowIf(!home);
        rack.Visibility = ShowIf(!home && multi && featured != null && !full);
        navigation.Visibility = footer.Visibility = ShowIf(!home && !full);
        pilots.Visibility = report.Visibility = times.Visibility = ShowIf(!home && multi && !full);
        modeBadge.Text = multi ? "Multi" : "LiveView";
        navigation.Margin = new Thickness(0, 0, multi ? 100 : 0, 0);
        header.Visibility = notice.Visibility = ShowIf(!full);
        ((FrameworkElement)header.Parent).Visibility = ShowIf(!full);
        rec.Visibility = ShowIf(home);
        var layout = new CameraLayout(multi, selected, featured);
        int? solo = multi ? focus ?? layout.Main : layout.Main;
        foreach (var tile in tiles)
        {
            tile.Thumb.Visibility = ShowIf(layout.Thumbnail(tile.Index));
            tile.Identity.Visibility = tile.Lap.Visibility = ShowIf(multi);
            tile.Overlay.Visibility = ShowIf(!full);
            tile.Surface.Margin = new Thickness(full ? 0 : 2);
            tile.Surface.CornerRadius = new CornerRadius(full ? 0 : 6);
            Place(tile.Surface, tile, solo);
            Place(tile.OutputCell, tile, cleanSolo);
        }
        MeasureStage(); Refresh();
    }

    private void RefreshStudio()
    {
        string[] active = tiles.Where(t => t.Recording || t.Saving).Select(t => (t.Index + 1).ToString()).ToArray();
        if (recording != null || mosaicSaving) active = [.. active, "2×2"];
        rec.Text = active.Length > 0 ? "● REC  " + string.Join(" · ", active) : "";
        resume.Visibility = ShowIf(tiles.Any(t => t.Session != null || t.Busy) || active.Length > 0);
        resume.Content = T("Resume session", "Volver a la sesión");
        status.Text = tiles.Any(t => t.Session != null)
            ? T($"Active inputs · {tiles.Count(t => t.Session != null)}", $"Entradas activas · {tiles.Count(t => t.Session != null)}")
            : devices.Length == 0 ? T("Connect goggles or capture devices", "Conecta gafas o capturadoras") :
                T($"DJI goggles detected · {devices.Length}", $"Gafas DJI detectadas · {devices.Length}");
        LabelButton(start, T("Home", "Inicio"));
        LabelButton(settings, T("Settings", "Ajustes")); LabelButton(tutorial, T("Help", "Ayuda"));
        LabelButton(files, T("Recordings", "Grabaciones")); LabelButton(homePilots, T("Pilots", "Pilotos"));
        LabelButton(homeReport, T("Session report", "Informe de sesión")); LabelButton(times, T("Live timing", "Tiempos"));
        if (update.IsEnabled) update.Content = "↻   " + T("Update", "Actualizar");
        language.ToolTip = spanish ? "English" : "Español";
        RefreshSessionTools();
    }

    private void ShowOutput()
    {
        if (clean != null) return;
        ApplyLayout();
        var view = new Viewbox { Child = cleanGrid, Stretch = Stretch.Uniform };
        clean = new Window { Title = "FPV Studio · OBS", Width = 960, Height = 540,
            WindowStyle = WindowStyle.None, ResizeMode = ResizeMode.CanResize, Background = Brushes.Black, Content = view, ShowActivated = false };
        clean.MouseLeftButtonDown += (_, e) =>
        {
            if (clean == null) return;
            if (e.ClickCount == 2) clean.WindowState = clean.WindowState == WindowState.Normal ? WindowState.Maximized : WindowState.Normal;
            else if (e.LeftButton == MouseButtonState.Pressed) clean.DragMove();
        };
        clean.KeyDown += (_, e) => { if (e.Key == Key.Escape) clean?.Close(); };
        clean.Closed += (_, _) => { view.Child = null; clean = null; Refresh(); };
        clean.Show(); Refresh();
    }
}
