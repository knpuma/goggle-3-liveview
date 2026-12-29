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
        StackPanel Field(string caption, Control control)
        {
            var field = new StackPanel();
            var label = Text(caption, 13, Brushes.White, true);
            label.Margin = new Thickness(0, 8, 0, 6);
            field.Children.Add(label);
            AutomationProperties.SetName(control, caption);
            control.Height = 34;
            control.VerticalContentAlignment = VerticalAlignment.Center;
            field.Children.Add(control);
            return field;
        }
        panel.Children.Add(Text("Walksnail Goggles X  ·  Wi-Fi", 21, Brushes.White, true));
        var mode = new ComboBox
        {
            ItemsSource = new[] { "Individual", T("Router · multiple pilots", "Router · varios pilotos") }, SelectedIndex = 0
        };
        panel.Children.Add(Field(T("Connection", "Conexión"), mode));
        var note = Text("", 13, Brushes.LightGray);
        note.TextWrapping = TextWrapping.Wrap;
        note.Margin = new Thickness(0, 8, 0, 4);
        panel.Children.Add(note);
        var adapters = new ComboBox();
        panel.Children.Add(Field(T("Network adapter", "Adaptador de red"), adapters));
        var scan = Button(T("Refresh adapters", "Actualizar adaptadores"));
        scan.Margin = new Thickness(0, 8, 0, 0);
        scan.HorizontalAlignment = HorizontalAlignment.Left;
        panel.Children.Add(scan);
        var address = new TextBox { MaxLength = 64 };
        var port = new TextBox { MaxLength = 16 };
        var count = new ComboBox
        {
            ItemsSource = Enumerable.Range(2, SlotAssignments.Capacity - tile.Index - 1).ToArray(),
            SelectedIndex = tile.Index < SlotAssignments.Capacity - 1 ? 0 : -1
        };
        var destination = Row();
        var addressField = Field(T("Private IPv4", "IPv4 privada"), address);
        var portField = Field("", port);
        var countField = Field(T("Pilots", "Pilotos"), count);
        addressField.Width = 154;
        portField.Width = 122;
        portField.Margin = new Thickness(12, 0, 12, 0);
        countField.Width = 76;
        destination.Children.Add(addressField);
        destination.Children.Add(portField);
        destination.Children.Add(countField);
        panel.Children.Add(destination);
        var preview = Text("", 14, Mint);
        preview.TextWrapping = TextWrapping.Wrap;
        preview.Margin = new Thickness(0, 14, 0, 0);
        panel.Children.Add(preview);
        var warning = Text("", 13, Brushes.Salmon);
        warning.TextWrapping = TextWrapping.Wrap;
        warning.Margin = new Thickness(0, 10, 0, 0);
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
        bool Batch() => mode.SelectedIndex == 1;
        bool Idle(int index)
        {
            var channel = tiles[index];
            return !channel.Busy && !channel.Recording && !channel.Saving && !channel.SavingClip &&
                channel.Session == null && !channel.HasVideo && channel.Disconnecting.IsCompleted;
        }
        bool Validate(bool commit)
        {
            preview.Text = warning.Text = "";
            if (!scan.IsEnabled || closing || home || !multi) return false;
            if (stopAllBusy || connectAllBusy || !Idle(tile.Index))
            {
                warning.Text = T("Wait for the current operation to finish.", "Espera a que termine la operación en curso.");
                return false;
            }
            if (Batch() && count.SelectedItem == null)
            {
                warning.Text = T("Start on channel 1, 2 or 3. This mode needs at least two consecutive free channels.",
                    "Empieza en el canal 1, 2 o 3. Este modo necesita al menos dos canales libres consecutivos.");
                return false;
            }
            if (!adapters.IsEnabled || adapters.SelectedIndex < 0 || adapters.SelectedIndex >= options.Length)
            {
                warning.Text = !adapters.IsEnabled || options.Length == 0 ? T("Join the network and refresh the adapter list.",
                    "Conéctate a la red y actualiza la lista de adaptadores.") :
                    T("Select the adapter connected to this network.", "Selecciona el adaptador conectado a esta red.");
                return false;
            }
            var adapter = options[adapters.SelectedIndex];
            string ip = address.Text.Trim(), firstPort = port.Text.Trim();
            WalksnailEndpoint[] endpoints;
            if (Batch())
            {
                var result = assignments.PlanRouter(tile.Index, (int)count.SelectedItem, adapter, ip, firstPort,
                    Idle, commit, out endpoints);
                if (result != RouterAssignment.Ready)
                {
                    warning.Text = result switch
                    {
                        RouterAssignment.Duplicate => T("Another pilot already uses one of these ports on this route.",
                            "Otro piloto ya usa uno de estos puertos en esta ruta."),
                        RouterAssignment.InvalidDestination => T("Use a private destination IPv4 and ports from 1 to 65535.",
                            "Usa una IPv4 privada de destino y puertos entre 1 y 65535."),
                        _ => T("All channels starting here must be free. Select fewer pilots or start on a free channel.",
                            "Todos los canales del grupo deben estar libres. Elige menos pilotos o empieza en un canal libre.")
                    };
                    return false;
                }
            }
            else
            {
                if (!WalksnailEndpoint.TryCreate(adapter.Id, ip, firstPort, out var endpoint) ||
                    endpoint.Address.Equals(adapter.LocalAddress))
                {
                    warning.Text = T("Enter a private destination IPv4 and a port from 1 to 65535.",
                        "Introduce una IPv4 privada de destino y un puerto entre 1 y 65535.");
                    return false;
                }
                if (!assignments.Available(endpoint.Id, tile.Index))
                {
                    warning.Text = T("Another pilot uses this input. Choose a different adapter or destination.",
                        "Otro piloto usa esta entrada. Elige otro adaptador o destino.");
                    return false;
                }
                endpoints = [endpoint];
                if (commit) Assign(tile.Index, endpoint.Id);
            }
            if (!commit)
            {
                preview.Text = string.Join("\n", endpoints.Select((endpoint, offset) =>
                    $"{tile.Index + offset + 1:00}   {PilotName(tiles[tile.Index + offset])}   ·   {endpoint.Address}:{endpoint.Port}"));
                return true;
            }
            for (int i = 0; i < endpoints.Length; i++)
            {
                var channel = tiles[tile.Index + i];
                channel.Wifi = endpoints[i];
                channel.Error = null;
                channel.Interrupted = false;
            }
            wifiAdapters = options;
            lastWifiScan = -3;
            return true;
        }

        void Preview() => apply.IsEnabled = Validate(false);
        var individual = (Address: tile.Wifi?.Address.ToString() ?? WalksnailEndpoint.DefaultAddress,
            Port: tile.Wifi?.Port.ToString(CultureInfo.InvariantCulture) ?? WalksnailEndpoint.DefaultPort);
        var router = (Address: "192.168.10.1", Port: "8551");
        void ShowMode()
        {
            note.Text = Batch() ? T(
                "Use a compatible router already set up with one independent stream per pair of goggles on consecutive TCP ports. Assign only reserves free channels. It does not configure the router or connect the feeds.",
                "Necesitas un router compatible ya configurado con una entrada independiente por cada par de gafas y puertos TCP consecutivos. Asignar solo reserva canales libres. No configura el router ni conecta las señales.") :
                T("Join the goggles’ Wi-Fi in Windows. Use a separate adapter per direct link with 192.168.42.1 and port 554. For a router, enter the forwarded address and port for this pilot.",
                    "Conéctate a la Wi-Fi de las gafas en Windows. Usa un adaptador por conexión directa con 192.168.42.1 y el puerto 554. Para un router, indica la dirección y el puerto de este piloto.");
            string label = Batch() ? T("First port", "Primer puerto") : T("Port", "Puerto");
            ((TextBlock)portField.Children[0]).Text = label;
            AutomationProperties.SetName(port, label);
            countField.Visibility = ShowIf(Batch());
            var selected = Batch() ? router : individual;
            address.Text = selected.Address;
            port.Text = selected.Port;
            Preview();
        }
        ShowMode();
        mode.SelectionChanged += (_, _) =>
        {
            if (Batch()) individual = (address.Text, port.Text);
            else router = (address.Text, port.Text);
            ShowMode();
        };
        adapters.SelectionChanged += (_, _) => Preview();
        count.SelectionChanged += (_, _) => Preview();
        address.TextChanged += (_, _) => Preview();
        port.TextChanged += (_, _) => Preview();

        async void Scan()
        {
            if (adapters.SelectedIndex >= 0) preferred = options[adapters.SelectedIndex].Id;
            adapters.IsEnabled = scan.IsEnabled = apply.IsEnabled = false;
            warning.Text = preview.Text = "";
            try
            {
                var found = await Task.Run(WalksnailAdapter.List);
                if (!dialog.IsVisible) return;
                var dji = devices.Select(d => d.Id).ToHashSet(StringComparer.OrdinalIgnoreCase);
                options = found.Where(a => !dji.Contains(a.Id.ToString())).ToArray();
                adapters.ItemsSource = options.Select(a => $"{a.Name}  ·  {a.LocalAddress}").ToArray();
                adapters.SelectedIndex = preferred.HasValue ? Array.FindIndex(options, a => a.Id == preferred)
                    : options.Length == 1 ? 0 : -1;
                adapters.IsEnabled = options.Length > 0;
                scan.IsEnabled = true;
                Preview();
            }
            catch (Exception)
            {
                warning.Text = T("Cannot list adapters.", "No se pueden listar los adaptadores.");
                scan.IsEnabled = true;
            }
        }
        scan.Click += (_, _) => Scan();
        dialog.Loaded += (_, _) => Scan();
        apply.Click += (_, _) =>
        {
            if (Validate(true)) dialog.DialogResult = true;
            else apply.IsEnabled = false;
        };
        dialog.ShowDialog();
        RefreshChoices();
        Refresh();
    }
}
