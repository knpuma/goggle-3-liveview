using System.Globalization;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;
using Goggles3.Core;

namespace Goggles3.Multi.Windows;

public sealed partial class MainWindow
{
    private const string WifiSetup = "configure-walksnail";
    private WalksnailAdapter[] wifiAdapters = [];
    private bool scanningWifi;
    private double lastWifiScan = -3;

    private static bool IsWifi(Tile tile) => tile.Wifi != null;

    private async Task RefreshWifi(double now)
    {
        scanningWifi = true;
        lastWifiScan = now;
        try
        {
            WalksnailAdapter[] found;
            try { found = await Task.Run(WalksnailAdapter.List); }
            catch (Exception) { return; }
            if (closing) return;
            if (!wifiAdapters.SequenceEqual(found))
            {
                wifiAdapters = found;
                RefreshChoices();
                Refresh();
            }
            foreach (var tile in tiles)
            {
                if (closing) return;
                if (tile.Session != null && !tile.Busy && tile.ActiveAdapter != null &&
                    tile.Wifi?.Resolve(wifiAdapters) != tile.ActiveAdapter)
                {
                    tile.Error = T("Network adapter changed. Check Wi-Fi and reconnect.",
                        "Ha cambiado el adaptador de red. Revisa la Wi-Fi y vuelve a conectar.");
                    await Disconnect(tile, unexpected: true);
                }
            }
        }
        finally { scanningWifi = false; }
    }

    private string WifiFailure(string detail) =>
        T("Check the Wi-Fi network and address. Close other viewers, wait a few seconds and reconnect.",
            "Revisa la red Wi-Fi y la dirección. Cierra otros visores, espera unos segundos y vuelve a conectar.")
        + " " + detail;

    private void ConfigureWifi(Tile tile)
    {
        if (closing || home || !multi || tile.Session != null || tile.Busy) return;
        var panel = new StackPanel { Margin = new Thickness(24) };
        var dialog = new Window
        {
            Owner = this, Title = "FPV Studio · Walksnail Goggles X", Width = 460,
            SizeToContent = SizeToContent.Height, ResizeMode = ResizeMode.NoResize,
            MaxHeight = SystemParameters.WorkArea.Height * .94,
            Background = new SolidColorBrush(Color.FromRgb(16, 17, 20)),
            Content = new ScrollViewer { Content = panel, VerticalScrollBarVisibility = ScrollBarVisibility.Auto },
            WindowStartupLocation = WindowStartupLocation.CenterOwner
        };
        void Note(string message)
        {
            var text = Text(message, 13, Brushes.LightGray);
            text.TextWrapping = TextWrapping.Wrap;
            text.Margin = new Thickness(0, 8, 0, 12);
            panel.Children.Add(text);
        }
        void Field(string caption, Control control)
        {
            var label = Text(caption, 13, Brushes.White, true);
            label.Margin = new Thickness(0, 8, 0, 6);
            panel.Children.Add(label);
            AutomationProperties.SetName(control, caption);
            control.Height = 34;
            control.VerticalContentAlignment = VerticalAlignment.Center;
            panel.Children.Add(control);
        }
        panel.Children.Add(Text("Walksnail Goggles X  ·  Wi-Fi", 21, Brushes.White, true));
        Note(T("Enable Wi-Fi streaming on the goggles. Join their network in Windows. Use a separate Wi-Fi adapter for each direct connection.",
            "Activa la emisión Wi-Fi de las gafas. Conéctate a su red en Windows. Usa un adaptador Wi-Fi distinto para cada conexión directa."));
        var adapters = new ComboBox();
        Field(T("Network adapter", "Adaptador de red"), adapters);
        var scan = Button(T("Refresh adapters", "Actualizar adaptadores"));
        scan.Margin = new Thickness(0, 8, 0, 0);
        scan.HorizontalAlignment = HorizontalAlignment.Left;
        panel.Children.Add(scan);
        var address = new TextBox { Text = tile.Wifi?.Address.ToString() ?? WalksnailEndpoint.DefaultAddress, MaxLength = 15 };
        var port = new TextBox { Text = tile.Wifi?.Port.ToString(CultureInfo.InvariantCulture) ?? WalksnailEndpoint.DefaultPort, MaxLength = 5 };
        Field(T("Private IPv4", "IPv4 privada"), address);
        Field(T("Port", "Puerto"), port);
        Note(T("Keep 192.168.42.1 and port 554 for a direct connection. For a router, enter the forwarded address and port for this pilot.",
            "Para conexión directa usa 192.168.42.1 y el puerto 554. Si usas un router, indica la dirección y el puerto redirigidos para este piloto."));
        var warning = Text("", 13, Brushes.Salmon);
        warning.TextWrapping = TextWrapping.Wrap;
        panel.Children.Add(warning);
        var buttons = Row();
        buttons.HorizontalAlignment = HorizontalAlignment.Right;
        buttons.Margin = new Thickness(0, 14, 0, 0);
        var cancel = Button(T("Cancel", "Cancelar"));
        cancel.IsCancel = true;
        var apply = Button(T("Assign", "Asignar"), true);
        apply.IsDefault = true;
        buttons.Children.Add(cancel);
        buttons.Children.Add(apply);
        panel.Children.Add(buttons);

        WalksnailAdapter[] options = [];
        Guid? preferred = tile.Wifi?.AdapterId;
        async void Scan()
        {
            if (adapters.SelectedIndex >= 0) preferred = options[adapters.SelectedIndex].Id;
            adapters.IsEnabled = scan.IsEnabled = apply.IsEnabled = false;
            warning.Text = "";
            try
            {
                var found = await Task.Run(WalksnailAdapter.List);
                if (!dialog.IsVisible) return;
                var dji = devices.Select(d => d.Id).ToHashSet(StringComparer.OrdinalIgnoreCase);
                options = found.Where(a => !dji.Contains(a.Id.ToString())).ToArray();
                adapters.ItemsSource = options.Select(a => $"{a.Name}  ·  {a.LocalAddress}").ToArray();
                adapters.SelectedIndex = preferred.HasValue ? Array.FindIndex(options, a => a.Id == preferred)
                    : options.Count(a => a.Wireless) == 1 ? Array.FindIndex(options, a => a.Wireless) : -1;
                if (options.Length == 0 || preferred.HasValue && adapters.SelectedIndex < 0)
                    warning.Text = T("Adapter unavailable. Join the network and refresh.",
                        "Adaptador no disponible. Conéctate a la red y actualiza la lista.");
                adapters.IsEnabled = apply.IsEnabled = options.Length > 0;
            }
            catch (Exception) { warning.Text = T("Cannot list adapters.", "No se pueden listar los adaptadores."); }
            finally { scan.IsEnabled = true; }
        }
        scan.Click += (_, _) => Scan();
        dialog.Loaded += (_, _) => Scan();
        apply.Click += (_, _) =>
        {
            if (adapters.SelectedIndex < 0)
            {
                warning.Text = T("Select the adapter connected to this pilot.", "Selecciona el adaptador conectado a este piloto.");
                return;
            }
            var adapter = options[adapters.SelectedIndex];
            if (!WalksnailEndpoint.TryCreate(adapter.Id, address.Text.Trim(), port.Text.Trim(), out var endpoint) ||
                endpoint.Address.Equals(adapter.LocalAddress))
            {
                warning.Text = T("Enter a private destination IPv4 and a port from 1 to 65535.",
                    "Introduce una IPv4 privada de destino y un puerto entre 1 y 65535.");
                return;
            }
            if (!assignments.Available(endpoint.Id, tile.Index))
            {
                warning.Text = T("Another pilot uses this input. Choose a different adapter or destination.",
                    "Otro piloto usa esta entrada. Elige otro adaptador o destino.");
                return;
            }
            if (closing || home || !multi || tile.Session != null || tile.Busy) return;
            Assign(tile.Index, endpoint.Id);
            tile.Wifi = endpoint;
            tile.Error = null;
            wifiAdapters = options;
            lastWifiScan = -3;
            dialog.DialogResult = true;
        };
        dialog.ShowDialog();
        RefreshChoices();
        Refresh();
    }
}
