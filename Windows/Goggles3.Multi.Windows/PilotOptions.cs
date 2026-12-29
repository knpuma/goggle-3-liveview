using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;

namespace Goggles3.Multi.Windows;

public sealed partial class MainWindow
{
    private Pilot[]? currentLayout;
    private readonly List<PilotLayout> layouts = [];
    private static readonly Brush[] palette = [
        new SolidColorBrush(Color.FromRgb(95, 239, 206)), new SolidColorBrush(Color.FromRgb(115, 182, 255)),
        new SolidColorBrush(Color.FromRgb(255, 186, 100)), new SolidColorBrush(Color.FromRgb(236, 157, 234)),
        Brushes.Salmon, Brushes.PaleGreen, Brushes.Gold, Brushes.White ];

    private string PilotName(Tile tile) => (tile.NameBeforeEditing ?? tile.Name.Text).Trim() is { Length: > 0 } name ? name :
        T("Pilot ", "Piloto ") + (tile.Index + 1);
    private Pilot[] CurrentPilots() => tiles.Select(t => new Pilot(PilotName(t), t.ColorIndex, t.Position)).ToArray();

    private void PilotOptions()
    {
        bool editing = tiles.All(t => t.Session == null && !t.Busy) && !connectAllBusy && !stopAllBusy;
        var stack = new StackPanel { Margin = new Thickness(22) };
        string title = T("Pilot profiles", "Perfiles de pilotos");
        var dialog = new Window
        {
            Owner = this, Title = "FPV Studio · " + title, Width = 650, SizeToContent = SizeToContent.Height,
            MaxHeight = SystemParameters.WorkArea.Height * .94, ResizeMode = ResizeMode.NoResize,
            WindowStartupLocation = WindowStartupLocation.CenterOwner, Background = new SolidColorBrush(Color.FromRgb(16, 17, 20)),
            Content = new ScrollViewer { Content = stack, VerticalScrollBarVisibility = ScrollBarVisibility.Auto }
        };
        stack.Children.Add(Text(title, 22, Brushes.White, true));
        var note = Text(editing ?
            T("Names, colours and positions apply to fixed channels. Check each video input before connecting.",
                "Los nombres, colores y posiciones se aplican por canal. Verifica cada entrada de vídeo antes de conectar.") :
            T("Edit names on each video feed. Disconnect all pilots before changing colours, positions or loading a profile.",
                "Edita el nombre en cada canal. Desconecta a todos los pilotos para cambiar colores, posiciones o cargar un perfil."), 13, Brushes.LightGray);
        note.TextWrapping = TextWrapping.Wrap; note.Margin = new Thickness(0, 10, 0, 16); stack.Children.Add(note);
        var select = new ComboBox { Width = 276, Height = 34, IsEnabled = editing };
        AutomationProperties.SetName(select, T("Saved profiles", "Perfiles guardados"));
        var name = new TextBox { Width = 276, MaxLength = 40, Padding = new Thickness(7) };
        string label = T("Profile name", "Nombre del perfil");
        AutomationProperties.SetName(name, label);
        var captions = Row();
        void Label(StackPanel row, string value, int width)
        {
            var text = Text(value, 12, Muted); text.Width = width; row.Children.Add(text);
        }
        Label(captions, T("Load profile", "Cargar perfil"), 286); Label(captions, label, 276); stack.Children.Add(captions);
        var headerRow = Row(); headerRow.Margin = new Thickness(0, 6, 0, 20);
        headerRow.Children.Add(select); name.Margin = new Thickness(10, 0, 0, 0); headerRow.Children.Add(name); stack.Children.Add(headerRow);
        var headers = Row();
        Label(headers, "#", 28); Label(headers, T("Name", "Nombre"), 198); Label(headers, T("Colour", "Color"), 136);
        Label(headers, T("Mosaic position", "Posición en mosaico"), 180); stack.Children.Add(headers);
        var fields = new TextBox[4]; var colors = new ComboBox[4]; var positions = new ComboBox[4];
        string[] labels = spanish ? ["Turquesa", "Azul", "Naranja", "Violeta", "Coral", "Verde", "Amarillo", "Blanco"]
            : ["Turquoise", "Blue", "Orange", "Purple", "Coral", "Green", "Yellow", "White"];
        string[] grid = spanish ? ["Arriba izquierda", "Arriba derecha", "Abajo izquierda", "Abajo derecha"]
            : ["Top left", "Top right", "Bottom left", "Bottom right"];
        for (int i = 0; i < 4; i++)
        {
            var line = Row(); line.Margin = new Thickness(0, 8, 0, 0); line.IsEnabled = editing;
            Label(line, (i + 1).ToString("00"), 28);
            fields[i] = new TextBox { Width = 188, MaxLength = 40, Padding = new Thickness(7) };
            colors[i] = new ComboBox { Width = 126, Height = 33, Margin = new Thickness(10, 0, 0, 0), ItemsSource = labels };
            positions[i] = new ComboBox { Width = 180, Height = 33, Margin = new Thickness(10, 0, 0, 0), ItemsSource = grid };
            AutomationProperties.SetName(fields[i], T("Pilot ", "Piloto ") + (i + 1));
            AutomationProperties.SetName(colors[i], T("Colour ", "Color ") + (i + 1));
            AutomationProperties.SetName(positions[i], T("Position ", "Posición ") + (i + 1));
            line.Children.Add(fields[i]); line.Children.Add(colors[i]); line.Children.Add(positions[i]); stack.Children.Add(line);
        }
        var buttons = Row(); buttons.Margin = new Thickness(0, 20, 0, 0); stack.Children.Add(buttons);
        var save = Button(editing ? T("Save and apply", "Guardar y aplicar") : T("Save", "Guardar"), true);
        var apply = Button(T("Apply only", "Solo aplicar")); apply.IsEnabled = editing;
        var remove = Button(T("Delete profile", "Eliminar perfil"));
        foreach (var b in new[] { save, apply, remove }) buttons.Children.Add(b);
        void Reload()
        {
            select.ItemsSource = new[] { T("Current layout", "Distribución actual") }.Concat(layouts.Select(l => l.Name)).ToArray();
            select.SelectedIndex = 0;
        }
        select.SelectionChanged += (_, _) =>
        {
            if (select.SelectedIndex < 0) return;
            var saved = select.SelectedIndex > 0 ? layouts[select.SelectedIndex - 1] : null;
            var pilotsToLoad = saved?.Pilots ?? CurrentPilots();
            remove.IsEnabled = saved != null;
            name.Text = saved?.Name ?? "";
            for (int i = 0; i < 4; i++)
            {
                fields[i].Text = pilotsToLoad[i].Name;
                colors[i].SelectedIndex = pilotsToLoad[i].Color;
                positions[i].SelectedIndex = pilotsToLoad[i].Position;
            }
        };
        Reload();
        void Commit(bool persist)
        {
            var values = Enumerable.Range(0, 4).Select(i =>
                new Pilot(fields[i].Text.Trim(), colors[i].SelectedIndex, positions[i].SelectedIndex)).ToArray();
            var layout = new PilotLayout(persist ? name.Text.Trim() : "Active", values);
            if (!PilotLayout.Valid(layout))
            {
                MessageBox.Show(dialog, T("Fill in the names and choose four different mosaic positions.",
                    "Completa los nombres y elige cuatro posiciones distintas en el mosaico."), title);
                return;
            }
            if (persist)
            {
                int slot = layouts.FindIndex(l => string.Equals(l.Name, layout.Name, StringComparison.OrdinalIgnoreCase));
                if (slot < 0) layouts.Add(layout);
                else
                {
                    if (MessageBox.Show(dialog, T("Replace profile ", "¿Sustituir el perfil ") + layout.Name + "?", title,
                        MessageBoxButton.YesNo) != MessageBoxResult.Yes) return;
                    layouts[slot] = layout;
                }
            }
            if (editing)
            {
                foreach (var t in tiles)
                {
                    var pilot = values[t.Index];
                    t.Name.Text = pilot.Name; t.Position = pilot.Position; t.ColorIndex = pilot.Color;
                }
                ApplyLayout();
            }
            SavePreferences(); dialog.Close();
        }
        save.Click += (_, _) => Commit(true);
        apply.Click += (_, _) => Commit(false);
        remove.Click += (_, _) =>
        {
            if (select.SelectedIndex <= 0 || MessageBox.Show(dialog, T("Delete this profile?", "¿Eliminar este perfil?"),
                title, MessageBoxButton.YesNo) != MessageBoxResult.Yes) return;
            layouts.RemoveAt(select.SelectedIndex - 1); Reload(); SavePreferences();
        };
        dialog.ShowDialog();
    }
}
