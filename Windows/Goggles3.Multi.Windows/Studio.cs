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
    private readonly Button start = Button(""), liveTab = Button(""), multiTab = Button(""), update = Button(""),
        video = Button(""), output = Button(""), files = Button(""), resume = Button("", true), settings = Button(""),
        times = Button(""), homePilots = Button(""), homeReport = Button(""), usbMenu = Button(""),
        capture = Button(""), rewind = Button(""), mark = Button(""), recordPilot = Button("", true), expand = Button("");
    private readonly Grid stage = new() { Background = StageInk, ClipToBounds = true };
    private readonly UniformGrid rack = new() { Columns = 1, Rows = 4, HorizontalAlignment = HorizontalAlignment.Right };
    private readonly StackPanel landing = new() { VerticalAlignment = VerticalAlignment.Center, MaxWidth = 1360, Margin = new Thickness(42,0,42,0) };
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
        var brandLink = Button(""); brandLink.Content = brand; brandLink.Background = Brushes.Transparent;
        brandLink.Padding = new Thickness(0); brandLink.BorderThickness = new Thickness(0);
        brandLink.HorizontalAlignment = HorizontalAlignment.Left;
        brandLink.Click += (_, _) => { home = true; ApplyLayout(); };
        AutomationProperties.SetName(brandLink, "FPV Studio");
        header.Children.Add(brandLink);
        var tabs = Row();
        foreach (var (b, key) in new[] { (start, "home"), (liveTab, "monitor"), (multiTab, "grid") })
        {
            IconButton(b, key, b == start);
            b.BorderThickness = new Thickness(0); b.Margin = new Thickness(2, 0, 2, 0);
            b.Padding = new Thickness(15, 5, 15, 5);
            tabs.Children.Add(b);
        }
        navigation.Background = ControlInk; navigation.Child = tabs;
        navigation.CornerRadius = new CornerRadius(5); navigation.Padding = new Thickness(2, 4, 2, 4);
        navigation.HorizontalAlignment = HorizontalAlignment.Center; navigation.VerticalAlignment = VerticalAlignment.Center;
        navigation.Margin = new Thickness(0, 0, 100, 0);
        header.Children.Add(navigation);
        var actions = Row(); actions.HorizontalAlignment = HorizontalAlignment.Right;
        foreach (var (b, key) in new[] { (pilots, "group"), (times, "time"), (report, "chart"), (settings, "settings"), (tutorial, "help") })
        {
            IconButton(b, key, b == settings || b == tutorial);
            b.Padding = new Thickness(11, 6, 11, 6);
        }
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
        liveTab.Click += (_, _) => OpenMode(false);
        multiTab.Click += (_, _) => OpenMode(true);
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
        if (!useMulti && tiles[selected].Session == null)
            selected = tiles.FirstOrDefault(t => t.Session != null)?.Index ??
                tiles.FirstOrDefault(t => devices.Any(d => d.Id == assignments[t.Index]))?.Index ?? selected;
        home = false; multi = useMulti; featured = null; ApplyLayout();
    }

    private void ApplyLayout()
    {
        landing.Visibility = statusLine.Visibility = update.Visibility = language.Visibility = ShowIf(home);
        stage.Visibility = ShowIf(!home);
        rack.Visibility = ShowIf(!home && (!multi || featured != null) && !full);
        rack.Rows = multi ? 3 : 4;
        navigation.Visibility = footer.Visibility = pilots.Visibility = report.Visibility = times.Visibility = ShowIf(!home && !full);
        header.Visibility = notice.Visibility = ShowIf(!full);
        ((FrameworkElement)header.Parent).Visibility = ShowIf(!full);
        rec.Visibility = ShowIf(home);
        foreach (var b in new[] { start, liveTab, multiTab })
        {
            bool on = b == (multi ? multiTab : liveTab);
            b.Background = on ? Mint : ControlInk;
            b.Foreground = on ? Brushes.Black : Muted;
        }
        var layout = new CameraLayout(multi, selected, featured);
        int? solo = focus ?? layout.Main;
        foreach (var tile in tiles)
        {
            tile.Thumb.Visibility = ShowIf(layout.Thumbnail(tile.Index));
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
        status.Text = devices.Length == 0 ? T("Connect your goggles via USB", "Conecta tus gafas por USB") :
            T($"USB goggles detected · {devices.Length}", $"Gafas detectadas por USB · {devices.Length}");
        LabelButton(start, T("Home", "Inicio")); LabelButton(liveTab, "LiveView"); LabelButton(multiTab, "Multi");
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
