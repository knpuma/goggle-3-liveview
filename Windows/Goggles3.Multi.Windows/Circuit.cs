using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Data;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace Goggles3.Multi.Windows;

public sealed partial class MainWindow
{
    private static readonly Brush OverlayInk = new SolidColorBrush(Color.FromArgb(215, 8, 16, 21));
    private static readonly Brush Hairline = new SolidColorBrush(Color.FromRgb(55, 57, 61));
    private static readonly Brush ControlInk = new SolidColorBrush(Color.FromRgb(32, 34, 38));
    private static readonly Brush StageInk = new SolidColorBrush(Color.FromRgb(7, 8, 9));

    // The line icons use the same 24-unit coordinates as the Circuit design.
    private static readonly Dictionary<string, string> Icons = new()
    {
        ["home"] = "M3 10 12 3l9 7v11h-7v-7h-4v7H3z",
        ["refresh"] = "M20 5v6h-6M4 19v-6h6M5 8a8 8 0 0 1 15 3M4 13a8 8 0 0 0 15 3",
        ["arrow"] = "M4 12h16m-7-7 7 7-7 7",
        ["back"] = "M20 12H4m7-7-7 7 7 7",
        ["chevron"] = "m7 10 5 5 5-5",
        ["help"] = "M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0M9 9a3 3 0 1 1 4 3l-1 1v1m0 3v.2",
        ["rec"] = "M20 12a8 8 0 1 1-16 0 8 8 0 0 1 16 0",
        ["folder"] = "M2 5h8l2 3h10v12H2z",
        ["time"] = "M9 2h6m-3 0v3m6 2 2-2M12 9v4l3 2M21 13A9 9 0 1 1 3 13a9 9 0 0 1 18 0",
        ["monitor"] = "M2 4h20v13H2zm10 13v4m-5 0h10",
        ["close"] = "m5 5 14 14m0-14L5 19",
        ["play"] = "M6 3v18l15-9z",
        ["full"] = "M8 3H3v5m13-5h5v5M3 16v5h5m8 0h5v-5",
        ["camera"] = "M2 7h5l2-3h6l2 3h5v13H2zM16 13a4 4 0 1 1-8 0 4 4 0 0 1 8 0",
        ["replay"] = "M3 4v6h6M3 10a9 9 0 1 1 2 9M12 8v5l3 2",
        ["usb"] = "M12 22V2m-3 3 3-3 3 3m-3 11-6-4V9m6 10 6-4v-5M4 8h4m8 1h4",
        ["chart"] = "M3 20h18M6 16v-6m6 6V3m6 13V8",
        ["settings"] = "M2 5h4m4 0h12M6 3h4v4H6zM2 12h12m4 0h4M14 10h4v4h-4zM2 19h6m4 0h10M8 17h4v4H8z",
        ["group"] = "M12 21v-2a5 5 0 0 0-10 0v2M10 7a3 3 0 1 1-6 0 3 3 0 1 1 6 0m5-3a3 3 0 0 1 0 6m2 4q5 0 5 7",
        ["grid"] = "M3 3h7v7H3zm11 0h7v7h-7zM3 14h7v7H3zm11 0h7v7h-7z",
        ["more"] = "M4 12h1m6.5 0h1m6.5 0h1",
    };
    private static Viewbox Glyph(string key, Brush color, double size = 20)
    {
        var canvas = new Canvas { Width = 24, Height = 24 };
        var shape = new System.Windows.Shapes.Path
        {
            Data = Geometry.Parse(Icons[key]), Stroke = color, StrokeThickness = key == "more" ? 3 : 1.8,
            StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round, StrokeLineJoin = PenLineJoin.Round
        };
        shape.SetBinding(System.Windows.Shapes.Shape.StrokeProperty, new Binding("Foreground")
            { RelativeSource = new RelativeSource(RelativeSourceMode.FindAncestor, typeof(Button), 1), FallbackValue = color });
        canvas.Children.Add(shape);
        return new Viewbox { Width = size, Height = size, Child = canvas };
    }

    private static void IconButton(Button button, string key, bool iconOnly = false)
    {
        var icon = Glyph(key, Brushes.White);
        icon.IsHitTestVisible = false;
        button.Height = 44;
        if (iconOnly)
        {
            button.Content = icon;
            return;
        }
        var row = Row(); row.Children.Add(icon);
        var label = new TextBlock { FontWeight = FontWeights.SemiBold, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(8, 0, 0, 0) };
        row.Children.Add(label); button.Tag = label; button.Content = row;
    }

    private static void LabelButton(Button button, string label, string? tooltip = null)
    {
        if (button.Tag is TextBlock block) block.Text = label;
        AutomationProperties.SetName(button, tooltip ?? label);
        button.ToolTip = tooltip ?? label;
    }

    private static Border Badge(UIElement content, HorizontalAlignment x, VerticalAlignment y)
    {
        var badge = Rounded(content, OverlayInk, 5);
        badge.Margin = new Thickness(12); badge.Padding = new Thickness(10, 7, 10, 7);
        badge.HorizontalAlignment = x; badge.VerticalAlignment = y;
        return badge;
    }

    private static TextBlock Headline(string title, double size)
    {
        var label = Text(title, size, Brushes.White, true);
        label.FontFamily = new FontFamily("Arial"); label.FontWeight = FontWeights.Black;
        label.FontStyle = FontStyles.Italic; label.Padding = new Thickness(0, 0, 8, 0);
        label.VerticalAlignment = VerticalAlignment.Center;
        return label;
    }

    private static TextBlock Tagline(string value, Brush ink)
    {
        var tag = Text(value, 14, ink, true);
        tag.FontFamily = new FontFamily("Consolas"); tag.VerticalAlignment = VerticalAlignment.Center;
        return tag;
    }

    private void BuildHome()
    {
        landing.Children.Clear();
        var title = new DockPanel { Margin = new Thickness(4, 0, 4, 24) };
        var system = Tagline("FPV  /  WINDOWS", Muted);
        DockPanel.SetDock(system, Dock.Right); title.Children.Add(system);
        title.Children.Add(Headline(T("SELECT AN APPLICATION", "SELECCIONA UNA APLICACIÓN"), 37));
        landing.Children.Add(title);
        var sheet = Asset("Modes");
        int w = sheet.PixelWidth / 2, h = sheet.PixelHeight / 2;
        void Strip(int index, string logo, string title, string type, string description)
        {
            bool available = index != 2;
            var grid = new Grid { Height = 154, ClipToBounds = true };
            foreach (double width in new[] { 290, 330, 0, 204 })
                grid.ColumnDefinitions.Add(new ColumnDefinition { Width = width == 0 ? new GridLength(1, GridUnitType.Star) : new GridLength(width) });
            var crop = new CroppedBitmap(sheet, new Int32Rect(index % 2 * w + 2, index / 2 * h + 2, w - 4, h - 4));
            ImageSource ImageFor(BitmapSource input) => available ? input : new FormatConvertedBitmap(input, PixelFormats.Gray8, null, 0);
            var viewport = new Border
            {
                Background = new ImageBrush(ImageFor(crop)) { Stretch = Stretch.UniformToFill }, Width = 290, Height = 154,
                Clip = Geometry.Parse("M 10,0 L 290,0 246,154 10,154 Q 0,154 0,144 L 0,10 Q 0,0 10,0 Z"),
                Opacity = available ? 1 : .37
            };
            grid.Children.Add(viewport);
            var name = Row(); name.Margin = new Thickness(20, 0, 0, 0);
            var mark = Logo(logo, 48); if (!available) mark.Opacity = .7; name.Children.Add(mark);
            var words = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            words.Children.Add(Tagline($"0{index + 1}  /  {type}", Mint));
            words.Children.Add(Headline(title, 38)); name.Children.Add(words);
            Grid.SetColumn(name, 1); grid.Children.Add(name);
            var info = Text(description, 16, new SolidColorBrush(Color.FromRgb(196, 198, 204)));
            info.Margin = new Thickness(18, 0, 24, 0); info.LineHeight = 24; info.TextWrapping = TextWrapping.Wrap;
            info.VerticalAlignment = VerticalAlignment.Center; Grid.SetColumn(info, 2); grid.Children.Add(info);
            var action = new DockPanel { LastChildFill = true };
            if (available)
            {
                var arrow = Glyph("arrow", Brushes.Black); DockPanel.SetDock(arrow, Dock.Right); action.Children.Add(arrow);
            }
            string caption = available ? T("Enter", "Entrar") : T("Only available on Mac", "Solo disponible en Mac");
            var prompt = Text(caption, available ? 15 : 13, available ? Brushes.Black : Muted, true);
            prompt.VerticalAlignment = VerticalAlignment.Center; action.Children.Add(prompt);
            var cta = new Border { Background = available ? Mint : Brushes.Transparent, Margin = new Thickness(0, 0, 22, 0),
                Padding = new Thickness(available ? 18 : 2, 0, available ? 18 : 2, 0), Child = action, CornerRadius = new CornerRadius(5),
                Height = 46, VerticalAlignment = VerticalAlignment.Center };
            Grid.SetColumn(cta, 3); grid.Children.Add(cta);
            var surface = Rounded(grid, new LinearGradientBrush(Color.FromRgb(37, 40, 45), Color.FromRgb(25, 26, 30), 10), 10);
            if (!available)
            {
                name.Opacity = info.Opacity = .5;
                surface.IsEnabled = false;
                AutomationProperties.SetName(surface, title + " · " + caption);
                surface.Margin = new Thickness(1);
                landing.Children.Add(surface);
                return;
            }
            var button = Button(""); button.Content = surface; button.Padding = new Thickness(0);
            button.Style = (Style)FindResource("ModeCard"); button.Foreground = Brushes.Black;
            button.Margin = new Thickness(0, 0, 0, 12);
            AutomationProperties.SetName(button, title + " · " + description);
            button.Click += (_, _) => OpenMode(index == 1);
            landing.Children.Add(button);
        }
        Strip(0, "AppIcon", "LiveView", T("LIVE", "DIRECTO"),
            T("Watch your goggles feed live, take snapshots and record your flight.", "Mira la señal de tus gafas en directo, haz capturas y graba el vuelo."));
        Strip(1, "Multi", "Multi", T("MOSAIC", "MOSAICO"),
            T("Mix up to four DJI, Walksnail or analog feeds. Record each pilot or the mosaic.", "Combina hasta cuatro señales DJI, Walksnail o analógicas. Graba cada piloto o el mosaico."));
        Strip(2, "SimIcon", "SimView", T("SIMULATOR", "SIMULADOR"),
            T("Send your FPV simulator video to your goggles over USB.", "Envía la imagen de tu simulador FPV a las gafas por USB."));
    }

    private void SizeStudio()
    {
        double virtualScale = full || ActualWidth <= 0 || ActualHeight <= 0 ? 1 :
            Math.Max(1, Math.Max(1240 / ActualWidth, 798 / ActualHeight));
        root.Width = ActualWidth * virtualScale;
        root.Height = ActualHeight * virtualScale;
    }

    private void MeasureStage()
    {
        if (stage.ActualHeight <= 0 || stage.ActualWidth <= 0) return;
        bool sidebar = multi && featured != null && !full;
        double inset = full ? 0 : 12;
        double height = Math.Max(0, stage.ActualHeight - inset * 2);
        double width = Math.Max(0, stage.ActualWidth - inset * 2);
        double aside = sidebar ? Math.Min(width * .245, height * .56) : 0;
        double room = Math.Max(0, width - (sidebar ? aside + 8 : 0));
        panels.Width = Math.Min(room, height * 16 / 9);
        panels.Height = panels.Width * 9 / 16;
        panels.Margin = new Thickness(0, 0, sidebar ? aside + 8 : 0, 0);
        rack.Width = aside;
        rack.Height = height;
        rack.Margin = new Thickness(0, 0, inset, 0);
    }

    private static MenuItem Option(ContextMenu menu, string title, Action run, bool enabled = true, bool? selected = null)
    {
        var item = new MenuItem { Header = title.Replace("_", "__"), IsEnabled = enabled,
            IsCheckable = selected.HasValue, IsChecked = selected == true };
        item.Click += (_, _) => run();
        menu.Items.Add(item);
        return item;
    }

    private static void InvokeButton(Button button)
    {
        if (button.IsEnabled) button.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Primitives.ButtonBase.ClickEvent));
    }

    private void SettingsMenu()
    {
        var menu = new ContextMenu { PlacementTarget = settings, Placement = PlacementMode.Bottom };
        Option(menu, T("Video and recording", "Vídeo y grabación"), VideoOptions);
        if (home || multi) Option(menu, T("Timing", "Cronometraje") + " · RotorHazard / FPVTrackside", ShowExternalTiming);
        Option(menu, T("Recordings folder", "Carpeta de grabaciones"), ShowFolder);
        if (!home)
        {
            Option(menu, T("Fullscreen", "Pantalla completa") + "    F11", () => Fullscreen(null));
            Option(menu, T("Output for OBS or TV", "Salida para OBS o TV"), OutputOptions);
        }
        if (!home && multi)
        {
            Option(menu, T("Connect all", "Conectar todas"), () => InvokeButton(connectAll), connectAll.IsEnabled);
            Option(menu, T("Disconnect all", "Desconectar todas"), () => InvokeButton(disconnectAll), disconnectAll.IsEnabled);
        }
        menu.Items.Add(new Separator());
        Option(menu, T("USB diagnostics", "Diagnóstico USB"), ShowDiagnostics);
        Option(menu, spanish ? "English" : "Español", () => InvokeButton(language));
        Option(menu, T("Update", "Actualizar"), () => InvokeButton(update), update.IsEnabled);
        menu.IsOpen = true;
    }

    private void ChannelOptions(Tile tile)
    {
        var menu = new ContextMenu { PlacementTarget = tile.More, Placement = PlacementMode.Top };
        if (multi) Option(menu, T("Edit pilot name", "Editar nombre del piloto"), () =>
            Dispatcher.BeginInvoke(() => { tile.Name.Focus(); tile.Name.SelectAll(); }));
        Option(menu, T("Save PNG", "Guardar PNG"), () => Snapshot(tile), tile.Snapshot.IsEnabled);
        Option(menu, tile.Connect.Content.ToString()!, () => InvokeButton(tile.Connect), tile.Connect.IsEnabled);
        if (multi) Option(menu, T("Pilot profiles", "Perfiles de pilotos"), PilotOptions);
        menu.IsOpen = true;
    }

    private void UsbOptions()
    {
        var menu = new ContextMenu { PlacementTarget = usbMenu, Placement = PlacementMode.Top };
        if (multi)
        {
            Option(menu, T("Connect all", "Conectar todas"), () => InvokeButton(connectAll), connectAll.IsEnabled);
            Option(menu, T("Disconnect all", "Desconectar todas"), () => InvokeButton(disconnectAll), disconnectAll.IsEnabled);
            menu.Items.Add(new Separator());
            foreach (var t in tiles)
                Option(menu, $"{t.Index+1}   {PilotName(t)}   ·   {t.Source.SelectedItem}   ·   {t.Connect.Content}", () => InvokeButton(t.Connect), t.Connect.IsEnabled);
        }
        else
        {
            var current = tiles[selected];
            Option(menu, current.Connect.Content.ToString()!, () => InvokeButton(current.Connect), current.Connect.IsEnabled);
        }
        Option(menu, T("USB diagnostics", "Diagnóstico USB"), ShowDiagnostics);
        menu.IsOpen = true;
    }
}
