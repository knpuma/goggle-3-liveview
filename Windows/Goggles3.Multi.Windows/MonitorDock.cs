using System.Diagnostics;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Media;
using Goggles3.Core;

namespace Goggles3.Multi.Windows;

public sealed partial class MainWindow
{
    private readonly Button gridMode = Button("");
    private readonly OutputDisplay obs = new();

    private void SetupDock()
    {
        var grid = new Grid();
        var left = Row(); left.HorizontalAlignment = HorizontalAlignment.Left;
        usbMenu.BorderThickness = new Thickness(0); usbMenu.Background = Brushes.Transparent;
        usbMenu.FontFamily = new FontFamily("Consolas"); usbMenu.Foreground = Mint; usbMenu.FontSize = 15;
        usbMenu.Padding = new Thickness(6);
        usbMenu.Click += (_, _) => UsbOptions();
        IconButton(gridMode, "grid");
        gridMode.Padding = new Thickness(10, 6, 10, 6);
        gridMode.Foreground = Mint;
        gridMode.Click += (_, _) => { featured = null; ApplyLayout(); };
        left.Children.Add(usbMenu); left.Children.Add(timing); left.Children.Add(gridMode); grid.Children.Add(left);
        var center = Row(); center.HorizontalAlignment = HorizontalAlignment.Center;
        foreach (var (button, icon) in new[] { (output, "monitor"), (video, "settings"), (capture, "camera"),
            (rewind, "replay"), (mark, "time"), (expand, "full") })
        {
            IconButton(button, icon, button == capture || button == expand);
            button.Padding = new Thickness(11, 7, 11, 7);
            center.Children.Add(button);
        }
        capture.Click += (_, _) => Snapshot(tiles[selected]);
        rewind.Click += (_, _) => SaveClip(tiles[selected]);
        mark.Click += (_, _) => MarkLap(selected, Stopwatch.GetTimestamp());
        expand.Click += (_, _) => Fullscreen(null);
        recordPilot.Click += async (_, _) => await ToggleRecord(tiles[selected]);
        grid.Children.Add(center);
        var right = Row(); right.HorizontalAlignment = HorizontalAlignment.Right;
        capacity.FontSize = 14; capacity.VerticalAlignment = VerticalAlignment.Center;
        capacity.Margin = new Thickness(0,0,12,0);
        right.Children.Add(capacity);
        foreach (var b in new[] { recordPilot, recordMosaic })
        {
            b.Height = 44; b.Background = Mint; b.Foreground = Brushes.Black; b.FontWeight = FontWeights.Bold;
            b.BorderThickness = new Thickness(0);
            right.Children.Add(b);
        }
        grid.Children.Add(right);
        footer.Child = grid; footer.Padding = new Thickness(26, 0, 26, 0);
        footer.BorderBrush = Hairline; footer.BorderThickness = new Thickness(0,1,0,0);
        Grid.SetRow(footer, 3); body.Children.Add(footer);
    }

    private void RefreshDock()
    {
        redrawOutput?.Invoke();
        var current = tiles[selected];
        gridMode.Visibility = ShowIf(multi && featured != null);
        LabelButton(gridMode, "2×2", T("Back to 2×2 mosaic", "Volver al mosaico 2×2"));
        timing.Visibility = mark.Visibility = ShowIf(multi);
        usbMenu.Content = multi ? $"●  {T("IN", "ENT")} {tiles.Count(Available)}/4  ▾" : "●   USB  ▾";
        usbMenu.Foreground = (multi ? tiles.Any(Available) : Available(current)) ? Mint : Muted;
        usbMenu.ToolTip = multi
            ? T("Assigned inputs available · Connect or disconnect channels", "Entradas asignadas disponibles · Conectar o desconectar canales")
            : T("Connect or disconnect goggles", "Conectar o desconectar gafas");
        string source = !multi ? "LiveView" : obs.View == OutputView.Follow ? T("Follow", "Visor") :
            cleanSolo is int slot ? PilotName(tiles[slot]) : T("Mosaic", "Mosaico");
        output.MaxWidth = 188; output.Foreground = clean == null ? Brushes.White : Mint;
        LabelButton(output, "OBS · " + (source.Length > 9 ? source[..9] + "…" : source),
            T("Independent output for OBS or TV", "Salida independiente para OBS o TV") + " · " + source);
        LabelButton(video, profile.Codec == RecordingCodec.Avc ? "H.264" : "H.265",
            T("Video, replay and performance test", "Vídeo, repetición y prueba de rendimiento") + $" · {profile.Mbps} Mb/s");
        LabelButton(capture, T("Save PNG", "Guardar PNG") + (multi ? " · " + PilotName(current) : ""));
        LabelButton(expand, T("Fullscreen", "Pantalla completa") + " · F11");
        LabelButton(rewind, current.SavingClip ? "…" : "30 s", (string)current.Clip.ToolTip);
        ToolTipService.SetShowOnDisabled(rewind, true);
        LabelButton(mark, T("Lap", "Vuelta") + (multi ? " " + (selected + 1) : ""),
            T("Mark lap", "Marcar vuelta") + " · " + PilotName(current) + " · L");
        capture.IsEnabled = current.Snapshot.IsEnabled;
        rewind.IsEnabled = current.Clip.IsEnabled;
        mark.IsEnabled = current.Lap.IsEnabled;
        recordPilot.Content = current.Saving ? T("Saving…", "Guardando…") : current.Recording ? "●   " + T("Stop REC", "Parar REC") : "●   " + T("Record", "Grabar");
        recordPilot.IsEnabled = current.Record.IsEnabled;
        recordPilot.Visibility = ShowIf(!multi);
        recordMosaic.Visibility = ShowIf(multi);
        foreach (var t in tiles)
        {
            t.Thumb.BorderBrush = t.Index == selected ? Mint : Brushes.Transparent;
            t.Surface.BorderBrush = multi && !full && selected == t.Index ? palette[t.ColorIndex] : Brushes.Transparent;
        }
    }

    private void CreateMirrors(Tile tile)
    {
        Image Mirror()
        {
            var image = new Image { Stretch = Stretch.Uniform };
            image.SetBinding(Image.SourceProperty, new Binding("Source") { Source = tile.Video });
            return image;
        }
        var thumb = tile.Thumb;
        thumb.Padding = new Thickness(0); thumb.BorderThickness = new Thickness(2);
        thumb.Margin = new Thickness(0, 4, 0, 4); thumb.Background = Brushes.Black;
        var surface = new Grid { ClipToBounds = true, Background = new SolidColorBrush(Color.FromRgb(20, 22, 25)) };
        surface.Children.Add(Mirror());
        tile.ThumbStatus.HorizontalAlignment = HorizontalAlignment.Center;
        tile.ThumbStatus.VerticalAlignment = VerticalAlignment.Center;
        tile.ThumbStatus.Margin = new Thickness(0,0,0,16);
        surface.Children.Add(tile.ThumbStatus);
        var title = Row(); title.Children.Add(tile.ThumbIndex); title.Children.Add(tile.ThumbLabel);
        tile.ThumbLabel.MaxWidth = 140; tile.ThumbLabel.TextTrimming = TextTrimming.CharacterEllipsis;
        var tag = Badge(title, HorizontalAlignment.Left, VerticalAlignment.Bottom);
        tag.Margin = new Thickness(7); tag.Padding = new Thickness(7,4,7,4);
        surface.Children.Add(tag);
        thumb.Content = surface; thumb.Style = (Style)FindResource("MonitorTile");
        thumb.Click += (_, _) => { if (multi) SelectCamera(tile.Index); };
        rack.Children.Add(thumb);

        tile.OutputName.TextTrimming = TextTrimming.CharacterEllipsis;
        tile.OutputName.FontSize = tile.OutputData.FontSize = 22;
        tile.OutputCell.Children.Add(Mirror());
        tile.OutputOverlay.Children.Add(Badge(tile.OutputName, HorizontalAlignment.Left, VerticalAlignment.Top));
        tile.OutputOverlay.Children.Add(Badge(tile.OutputData, HorizontalAlignment.Left, VerticalAlignment.Bottom));
        tile.OutputCell.Children.Add(tile.OutputOverlay);
        cleanGrid.Children.Add(tile.OutputCell);
    }

    private void RefreshMonitor(Tile t)
    {
        var name = PilotName(t);
        t.ThumbIndex.Text = $"{t.Index+1:00}  "; t.ThumbIndex.Foreground = palette[t.ColorIndex];
        t.ThumbLabel.Text = (t.Recording ? "● " : "") + name;
        t.ThumbLabel.Foreground = t.Recording ? Brushes.Salmon : Brushes.White;
        t.ThumbStatus.Text = t.HasVideo ? "" : T("No video", "Sin imagen");
        t.Thumb.ToolTip = $"{t.Index + 1} · {name}";
        AutomationProperties.SetName(t.Thumb, (string)t.Thumb.ToolTip);
        t.UsbRow.Visibility = ShowIf(!t.HasVideo && !full && (t.Retry.Visibility != Visibility.Visible || t.Session == null));
        t.Status.Visibility = ShowIf(!t.HasVideo || t.Error != null);
        ((Border)t.Metrics.Parent).Visibility = ShowIf(t.HasVideo);
        t.Record.ToolTip = multi ? T("Record channel", "Grabar canal") + " · " + name : T("Record", "Grabar");
        t.Record.Visibility = ShowIf(t.Recording || t.Saving || (multi && t.HasVideo));
        LabelButton(t.FullButton, T("Fullscreen", "Pantalla completa") + (multi ? " · " + name : ""));
        LabelButton(t.More, multi ? T("Channel options", "Opciones del canal") + " · " + name : T("Options", "Opciones"));
        ToolTipService.SetShowOnDisabled(t.Clip, true);
        if (t.Session == null && !t.Retry.IsEnabled) t.Retry.Visibility = Visibility.Collapsed;
        bool show = multi ? obs.ShowOverlay(t.Index, cleanSolo, t.HasVideo) : liveData && t.Index == selected && t.HasVideo;
        t.OutputOverlay.Visibility = ShowIf(show);
        if (!show) return;
        bool namesOnly = multi && obs.NamesOnly;
        ((Border)t.OutputData.Parent).Visibility = ShowIf(!namesOnly);
        t.OutputName.Text = !multi ? "LiveView" : namesOnly ? name : $"{t.Index+1:00}   {name}";
        t.OutputName.Foreground = multi ? palette[t.ColorIndex] : Mint;
        var clock = multi ? t.Entry?.Timer : null;
        string lap = clock?.Running(Stopwatch.GetTimestamp()) is { } elapsed ?
            "   ·   " + T("Lap", "Vuelta") + $" {clock.LapCount + 1}  {FormatTime(elapsed, false)}" : "";
        t.OutputData.Text = t.Metrics.Text + lap;
    }
}
