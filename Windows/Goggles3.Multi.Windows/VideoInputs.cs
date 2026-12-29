using Goggles3.Core;

namespace Goggles3.Multi.Windows;

public sealed partial class MainWindow
{
    private CaptureDevice[] captures = [];
    private bool scanningCaptures, captureScanFailed;
    private double lastCaptureScan = -3;

    private bool IsCapture(Tile tile) => CaptureDevice.IsCapture(assignments[tile.Index]);

    private bool Available(Tile tile) => tile.Wifi is { } wifi ? wifi.Resolve(wifiAdapters) != null : IsCapture(tile)
        ? captures.Any(d => SameInput(d.Id, assignments[tile.Index]))
        : devices.Any(d => SameInput(d.Id, assignments[tile.Index]));

    private static bool SameInput(string? first, string? second) =>
        string.Equals(first, second, StringComparison.OrdinalIgnoreCase);

    // Independent polling keeps DJI discovery and playback running if a video driver stalls.
    private async Task RefreshCaptures(double now)
    {
        scanningCaptures = true;
        lastCaptureScan = now;
        try
        {
            CaptureDevice[] found;
            try { found = await Task.Run(CaptureDevice.List); }
            catch (Exception)
            {
                if (!captureScanFailed && !closing && multi)
                    notice.Text = T("Cannot list video inputs. Check camera access and the capture driver.",
                        "No se pueden listar las entradas de vídeo. Revisa el permiso de cámara y el controlador de la capturadora.");
                captureScanFailed = true;
                return;
            }
            if (closing) return;
            captureScanFailed = false;
            if (!captures.SequenceEqual(found))
            {
                captures = found;
                RefreshChoices();
                Refresh();
            }
            foreach (var tile in tiles)
            {
                if (closing) return;
                if (IsCapture(tile) && tile.Session != null && !tile.Replay && !tile.Busy && !Available(tile))
                {
                    tile.Error = T("Capture device disconnected", "Capturadora desconectada");
                    await Disconnect(tile, unexpected: true);
                }
            }
        }
        finally { scanningCaptures = false; }
    }

    private string CaptureFailure(string detail) =>
        T("Check the capture device, video signal and Windows camera permissions. Close other camera apps.",
            "Revisa la capturadora, la señal y el permiso de cámara de Windows. Cierra otras aplicaciones de cámara.")
        + " " + detail;

    private void RefreshChoices()
    {
        foreach (var tile in tiles)
        {
            tile.UpdatingChoices = true;
            string? selected = assignments[tile.Index];
            var choices = new List<Choice> { new(null, T("Unassigned", "Sin asignar")) };
            choices.AddRange(devices.Where(d => CanAssign(tile.Index, d.Id))
                .Select(d => new Choice(d.Id, multi ? $"DJI · USB {d.Index}" : d.Label)));
            if (multi)
            {
                if (tile.Wifi is { } wifi)
                {
                    var route = wifi.Resolve(wifiAdapters);
                    choices.Add(new Choice(wifi.Id, route == null ? T("Wi-Fi disconnected", "Wi-Fi desconectada") :
                        $"X · {route.Name} · {wifi.Host}"));
                }
                // Capture devices can also be webcams. Never select one without the user's choice.
                choices.AddRange(captures.Where(d => assignments.Available(d.Id, tile.Index))
                    .Select(d => new Choice(d.Id, $"UVC · {d.Name}")));
                choices.Add(new Choice(WifiSetup, "Walksnail X · Wi-Fi…"));
            }
            if (selected != null && !choices.Any(c => SameInput(c.Id, selected)) && (multi || (!IsCapture(tile) && !IsWifi(tile))))
                choices.Add(new Choice(selected, IsCapture(tile) ? T("UVC disconnected", "UVC desconectada") :
                    T("USB disconnected", "USB desconectado")));
            var current = choices.FirstOrDefault(c => SameInput(c.Id, selected)) ?? choices[0];
            tile.Source.ItemsSource = choices;
            tile.Source.SelectedItem = current;
            tile.Source.ToolTip = multi
                ? current.Label + "\n" + T("DJI via USB · Walksnail via Wi-Fi or HDMI capture · Analog via composite capture. Unassign an input to move it.",
                    "DJI por USB · Walksnail por Wi-Fi o capturadora HDMI · Analógico por capturadora de vídeo compuesto. Libera una entrada con Sin asignar para moverla.")
                : current.Label;
            tile.UpdatingChoices = false;
        }
    }

    private string InputHint(Tile tile)
    {
        if (tile.Wifi is { } wifi)
            return wifi.Resolve(wifiAdapters) is { } adapter ? $"{adapter.Name}  ·  {wifi.Host}" :
                T("Reconnect the assigned adapter or select Walksnail X · Wi-Fi…", "Reconecta el adaptador o elige Walksnail X · Wi-Fi…");
        if (tile.Session != null)
            return IsCapture(tile) ? T("Check the video output and capture device.", "Comprueba la salida de vídeo y la capturadora.") :
                T("Enable LiveView sharing on the goggles.", "Activa LiveView en las gafas.");
        if (!multi) return T("Connect your goggles with a USB data cable.", "Conecta tus gafas con un cable USB de datos.");
        return T("DJI USB  ·  Walksnail Wi-Fi  ·  HDMI / AV via UVC", "DJI USB  ·  Walksnail Wi-Fi  ·  HDMI / AV por UVC");
    }
}
