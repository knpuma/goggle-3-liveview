using System.Diagnostics;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Threading;

namespace Goggles3.Multi.Windows;

public sealed partial class MainWindow
{
    private Window? timesWindow;

    // Modeless, separate from OBS and the timing-provider configuration.
    private void ShowLiveTimes()
    {
        if (timesWindow is { } existing)
        {
            if (existing.WindowState == WindowState.Minimized) existing.WindowState = WindowState.Normal;
            existing.Activate();
            return;
        }

        var lime = new SolidColorBrush(Color.FromRgb(212, 252, 71));
        var surface = new SolidColorBrush(Color.FromRgb(31, 33, 37));
        var frame = new StackPanel { Width = 900, Margin = new Thickness(22) };
        var title = Text("", 26, Brushes.White, true);
        title.FontStyle = FontStyles.Italic;
        frame.Children.Add(title);
        var cells = new TextBlock[5, 5];
        for (int row = 0; row < 5; row++)
        {
            var grid = new Grid { Height = row == 0 ? 44 : 66 };
            foreach (var width in new[] { 250, 96, 182, 180, 180 })
                grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(width) });
            for (int col = 0; col < 5; col++)
            {
                var cell = cells[row,col] = Text("", row == 0 ? 13 : 21,
                    row == 0 ? Brushes.LightGray : col == 4 ? lime : Brushes.White, row != 0);
                if (row > 0 && col > 0) cell.FontFamily = new FontFamily("Consolas");
                cell.TextTrimming = TextTrimming.CharacterEllipsis;
                cell.HorizontalAlignment = col == 0 ? HorizontalAlignment.Left : HorizontalAlignment.Right;
                cell.VerticalAlignment = VerticalAlignment.Center;
                cell.Margin = new Thickness(14, 0, 14, 0);
                Grid.SetColumn(cell, col);
                grid.Children.Add(cell);
            }
            var line = Rounded(grid, row == 0 ? Brushes.Transparent : surface, 6);
            line.BorderThickness = new Thickness(0);
            line.Margin = new Thickness(0, 0, 0, 5);
            frame.Children.Add(line);
        }
        var tip = Text("", 14, Brushes.LightGray);
        tip.Margin = new Thickness(10, 14, 0, 0);
        frame.Children.Add(tip);
        var board = timesWindow = new Window
        {
            Title = "FPV Studio · " + T("Live timing", "Tiempos"), Owner = this, Width = 950, Height = 485,
            MinWidth = 500, MinHeight = 270, WindowStartupLocation = WindowStartupLocation.CenterOwner,
            Background = new SolidColorBrush(Color.FromRgb(16, 17, 20)), Content = new Viewbox { Child = frame }
        };

        static string Stamp(TimeSpan? time, bool live = false) => time is not { } t ? "—" :
            live ? $"{(int)t.TotalMinutes:00}:{t.Seconds:00}.{t.Milliseconds / 100}" :
                   $"{(int)t.TotalMinutes:00}:{t.Seconds:00}.{t.Milliseconds:000}";

        void Paint()
        {
            long now = Stopwatch.GetTimestamp();
            title.Text = T("LIVE TIMING", "TIEMPOS EN DIRECTO");
            string[] headings = spanish ? ["PILOTO", "VUELTAS", "EN CURSO", "ÚLTIMA", "MEJOR"] :
                ["PILOT", "LAPS", "CURRENT", "LAST", "BEST"];
            for (int i = 0; i < 5; i++) cells[0,i].Text = headings[i];
            foreach (var tile in tiles)
            {
                int row = tile.Index + 1;
                var clock = tile.Entry?.Timer;
                cells[row, 0].Text = $"{row:00}   {PilotName(tile)}";
                cells[row, 0].Foreground = palette[tile.ColorIndex];
                cells[row, 1].Text = clock?.LapCount.ToString() ?? "—";
                cells[row, 2].Text = Stamp(clock?.Running(now), true);
                bool hasLap = clock is { LapCount: > 0 };
                cells[row, 3].Text = hasLap ? Stamp(clock!.Laps[^1].Duration) : "—";
                cells[row, 4].Text = hasLap ? Stamp(clock!.Laps.Where(l => l.Heat == clock.Heat).Min(l => l.Duration)) : "—";
            }
            tip.Text = TimingActive ? TimerProvider + "   ·   " + timerStatus :
                T("Current heat   /   Mark the first crossing to start each pilot’s clock.",
                  "Manga actual   /   Marca el primer paso por meta para iniciar el tiempo de cada piloto.");
        }

        var ticker = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(100) };
        ticker.Tick += (_, _) => { if (board.WindowState != WindowState.Minimized) Paint(); };
        board.Closed += (_, _) => { ticker.Stop(); timesWindow = null; };
        Paint();
        board.Show();
        ticker.Start();
    }
}
