using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;

namespace Goggles3.Multi.Windows;

public sealed partial class MainWindow
{
    private Window? outputPanel;
    private Action? redrawOutput;

    private void OutputOptions()
    {
        if (outputPanel is { } existing) { existing.Activate(); return; }
        const int width = 820, height = 472;
        var panel = new Grid { Margin = new Thickness(22, 10, 22, 20) };
        panel.RowDefinitions.Add(new RowDefinition { Height = new GridLength(55) });
        panel.RowDefinitions.Add(new RowDefinition());
        var border = new Border { Width = width, Height = height, Child = panel, BorderThickness = new Thickness(1),
            BorderBrush = Hairline, Background = new SolidColorBrush(Color.FromRgb(16, 17, 20)) };
        double scale = Math.Min(1, Math.Min(SystemParameters.WorkArea.Width / width, SystemParameters.WorkArea.Height / height) * .96);
        var dialog = outputPanel = new Window
        {
            Owner = this, Title = "FPV Studio · OBS", Width = width * scale, Height = height * scale, Background = border.Background,
            WindowStyle = WindowStyle.None, ResizeMode = ResizeMode.NoResize, WindowStartupLocation = WindowStartupLocation.CenterOwner,
            ShowInTaskbar = false, Content = new Viewbox { Child = border }, FontFamily = FontFamily
        };
        var title = Headline("", 23);
        var state = Text("", 13, Muted, true); state.Margin = new Thickness(14, 0, 0, 0);
        state.VerticalAlignment = VerticalAlignment.Center;
        var close = Button(""); IconButton(close, "close", true);
        close.Width = 36; close.Height = 34; close.Padding = new Thickness(5);
        close.Click += (_, _) => dialog.Close();
        var headerRow = new DockPanel { Background = Brushes.Transparent, Margin = new Thickness(0,0,0,8) };
        DockPanel.SetDock(close, Dock.Right); headerRow.Children.Add(close);
        headerRow.Children.Add(title); headerRow.Children.Add(state);
        headerRow.MouseLeftButtonDown += (_, e) => { if (!e.Handled && e.LeftButton == MouseButtonState.Pressed) dialog.DragMove(); };
        panel.Children.Add(headerRow);
        var bodyRow = new Grid();
        bodyRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(405) });
        bodyRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(26) });
        bodyRow.ColumnDefinitions.Add(new ColumnDefinition());
        Grid.SetRow(bodyRow, 1); panel.Children.Add(bodyRow);

        // Both views draw exactly the same fixed-size scene. The visual brush
        // also lays out the scene when the independent window is closed.
        var previewBrush = new VisualBrush(cleanGrid) { Stretch = Stretch.Uniform, AutoLayoutContent = true };
        var preview = new Border { Width = 400, Height = 225, Background = previewBrush };
        var left = new StackPanel();
        var previewTitle = Tagline("", Muted); previewTitle.Margin = new Thickness(1, 3, 0, 10); left.Children.Add(previewTitle);
        left.Children.Add(new Border { BorderBrush = Hairline, BorderThickness = new Thickness(1), Child = preview,
            Background = Brushes.Black, HorizontalAlignment = HorizontalAlignment.Left });
        var summary = Text("", 16, Brushes.White, true);
        summary.Margin = new Thickness(0, 13, 0, 0); summary.TextTrimming = TextTrimming.CharacterEllipsis;
        var note = Text("", 13, Muted);
        note.TextWrapping = TextWrapping.Wrap; note.LineHeight = 18; note.Margin = new Thickness(0, 7, 0, 0);
        left.Children.Add(summary); left.Children.Add(note); bodyRow.Children.Add(left);

        var right = new DockPanel();
        Grid.SetColumn(right, 2); bodyRow.Children.Add(right);
        var action = Button("", true);
        action.Height = 43; action.FontWeight = FontWeights.Bold;
        action.Click += (_, _) => { if (clean == null) ShowOutput(); else clean.Close(); };
        DockPanel.SetDock(action, Dock.Bottom); right.Children.Add(action);
        var controls = new StackPanel(); right.Children.Add(controls);
        var heading = Text("", 17, Brushes.White, true); controls.Children.Add(heading);
        var modes = new UniformGrid { Rows = 1, Columns = 3, Margin = new Thickness(0, 10, 0, 8) };
        controls.Children.Add(modes);
        var buttons = new Button[3];
        foreach (var mode in Enum.GetValues<OutputView>())
        {
            var button = buttons[(int)mode] = Button("");
            button.Height = 39; button.FontSize = 13; button.FontWeight = FontWeights.SemiBold;
            button.Padding = new Thickness(2); button.Margin = new Thickness(2, 0, 2, 0);
            button.Click += (_, _) =>
            {
                if (!multi) return;
                if (mode == OutputView.Pilot) obs.FixedPilot ??= cleanSolo ?? selected;
                obs.View = mode; ApplyLayout();
            };
            modes.Children.Add(button);
        }
        var choose = new ComboBox { Height = 34, Margin = new Thickness(2, 0, 2, 6), FontSize = 14 };
        controls.Children.Add(choose);
        bool updating = false;
        choose.SelectionChanged += (_, _) =>
        {
            if (!multi || updating || choose.SelectedIndex < 0 || obs.View != OutputView.Pilot) return;
            obs.FixedPilot = choose.SelectedIndex; ApplyLayout();
        };

        ToggleButton Switch(TextBlock label, Action<bool> set)
        {
            var toggle = new ToggleButton { Style = (Style)FindResource("OutputSwitch"), Content = label, Height = 32 };
            toggle.Click += (_, _) =>
            {
                set(toggle.IsChecked == true);
                foreach (var tile in tiles) RefreshMonitor(tile);
                redrawOutput?.Invoke();
            };
            controls.Children.Add(toggle);
            return toggle;
        }
        var masterText = Text("", 15, Brushes.White, true);
        var master = Switch(masterText, value => liveData = value);
        master.Height = 40;
        var overlays = new UniformGrid { Rows = 1, Columns = 3, Margin = new Thickness(0, 3, 0, 4) };
        controls.Children.Add(overlays);
        var overlayButtons = new Button[3];
        for (int i = 0; i < overlayButtons.Length; i++)
        {
            int mode = i;
            var button = overlayButtons[i] = Button("");
            button.Height = 38; button.FontSize = 13; button.FontWeight = FontWeights.SemiBold;
            button.Padding = new Thickness(2); button.Margin = new Thickness(2, 0, 2, 0);
            button.Click += (_, _) =>
            {
                if (!multi) return;
                obs.ShowData = mode != 0;
                obs.NamesOnly = mode == 1;
                foreach (var tile in tiles) RefreshMonitor(tile);
                redrawOutput?.Invoke();
            };
            overlays.Children.Add(button);
        }
        var detail = Text("", 13, Muted);
        detail.TextWrapping = TextWrapping.Wrap;
        detail.Margin = new Thickness(5, 6, 8, 8);
        controls.Children.Add(detail);
        var captions = new TextBlock[4];
        var switches = new ToggleButton[4];
        foreach (var tile in tiles)
        {
            int i = tile.Index;
            var caption = captions[i] = Text("", 14, Brushes.LightGray, true);
            caption.TextTrimming = TextTrimming.CharacterEllipsis;
            caption.Margin = new Thickness(0, 0, 8, 0);
            switches[i] = Switch(caption, value => obs.PilotData[i] = value);
        }

        string[] names = [];
        redrawOutput = () =>
        {
            title.Text = T("OBS / TV OUTPUT", "SALIDA OBS / TV");
            state.Text = clean == null ? T("○  Window closed", "○  Ventana cerrada") : T("●  Window open", "●  Ventana abierta");
            state.Foreground = clean == null ? Muted : Mint;
            LabelButton(close, T("Close settings panel", "Cerrar panel de ajustes"));
            previewTitle.Text = T("PREVIEW   /   16:9", "VISTA PREVIA   /   16:9");
            AutomationProperties.SetName(preview, previewTitle.Text);
            heading.Text = multi ? T("Output view", "Vista de salida") : "LiveView";
            modes.Visibility = ShowIf(multi);
            string[] labels = spanish ? ["Mosaico", "Un piloto", "Seguir visor"] : ["Mosaic", "One pilot", "Follow viewer"];
            for (int i = 0; i < buttons.Length; i++)
            {
                bool active = i == (int)obs.View;
                buttons[i].Content = labels[i];
                buttons[i].Background = active ? Mint : ControlInk;
                buttons[i].Foreground = active ? Brushes.Black : Brushes.White;
                AutomationProperties.SetName(buttons[i], labels[i] + (active ? T(" · selected", " · seleccionado") : ""));
            }
            buttons[2].ToolTip = T("Follow the main pilot or 2×2 grid without the app controls.",
                "Sigue al piloto destacado o la cuadrícula 2×2 sin los controles de la aplicación.");
            updating = true;
            var updated = tiles.Select(t => $"{t.Index+1:00}   {PilotName(t)}").ToArray();
            if (!names.SequenceEqual(updated)) choose.ItemsSource = names = updated;
            choose.SelectedIndex = obs.FixedPilot ?? selected;
            updating = false;
            choose.Visibility = ShowIf(multi && obs.View == OutputView.Pilot);
            AutomationProperties.SetName(choose, T("Output pilot", "Piloto de salida"));
            masterText.Text = T("Show data", "Mostrar datos");
            AutomationProperties.SetName(master, masterText.Text);
            master.Visibility = ShowIf(!multi);
            master.IsChecked = liveData;
            overlays.Visibility = ShowIf(multi);
            string[] styles = spanish ? ["Solo imagen", "Solo nombres", "Con datos"] : ["Image only", "Names only", "Full data"];
            int style = !obs.ShowData ? 0 : obs.NamesOnly ? 1 : 2;
            for (int i = 0; i < overlayButtons.Length; i++)
            {
                bool active = style == i;
                overlayButtons[i].Content = styles[i];
                overlayButtons[i].Background = active ? Mint : ControlInk;
                overlayButtons[i].Foreground = active ? Brushes.Black : Brushes.White;
                AutomationProperties.SetName(overlayButtons[i], styles[i] + (active ? T(" · selected", " · seleccionado") : ""));
            }
            int? solo = cleanSolo;
            bool data = !multi && liveData;
            for (int i = 0; i < tiles.Length; i++)
            {
                captions[i].Text = names[i]; captions[i].Foreground = palette[tiles[i].ColorIndex];
                switches[i].Visibility = ShowIf(multi && obs.ShowData && (solo == null || solo == i));
                switches[i].IsChecked = obs.PilotData[i];
                AutomationProperties.SetName(switches[i], styles[style] + " · " + names[i]);
                data |= switches[i].Visibility == Visibility.Visible && obs.PilotData[i];
            }
            detail.Text = !obs.ShowData ? T("No Studio overlays on the video.", "Vídeo sin rótulos de Studio.") :
                obs.NamesOnly ? T("Choose whose name to show.", "Elige qué nombres mostrar.") :
                    T("Pilot, video statistics and lap timer", "Piloto, métricas de vídeo y cronómetro");
            if (!multi) detail.Text = T("The output follows your goggles. Show video statistics or keep the image clean.",
                "La salida muestra la imagen de tus gafas. Puedes añadir las métricas de vídeo o dejar solo la imagen.");
            string source = !multi ? "LiveView" : solo is int n ? PilotName(tiles[n]) : T("Mosaic 2×2", "Mosaico 2×2");
            summary.Text = source + "  ·  " + (!data ? styles[0] : multi ? styles[style] : T("With data", "Con datos"));
            summary.ToolTip = summary.Text;
            note.Text = T("Only FPV Studio overlays can be hidden. The goggles’ OSD stays in the video.",
                "Solo se ocultan los datos de FPV Studio. El OSD de las gafas permanece en el vídeo.");
            action.Content = clean == null ? T("Open output", "Abrir salida") : T("Close output", "Cerrar salida");
            action.Background = clean == null ? Mint : ControlInk; action.Foreground = clean == null ? Brushes.Black : Brushes.White;
        };
        dialog.KeyDown += (_, e) => { if (e.Key == Key.Escape && !choose.IsDropDownOpen) dialog.Close(); };
        dialog.Closed += (_, _) =>
        {
            previewBrush.Visual = null;
            redrawOutput = null;
            outputPanel = null;
        };
        redrawOutput();
        dialog.Show();
    }
}
