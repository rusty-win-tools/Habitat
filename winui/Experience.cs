using System.Text.Json;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Windows.System;

namespace RustyPreview;

public sealed partial class MainWindow
{
    private sealed record Resident(int Lot, int District, string Exe, string Name, long? Memory,
        double? Cpu, int Windows, int Processes, bool Partial, double Progress);
    private sealed record Target(int? Lot, double[][] Hull, double[]? Beacon, int[] Accent);
    private sealed record Scene(int Width, int Height, int District, Target[] Hits, byte[] Pixels);
    private sealed record Snapshot(bool Active, bool Paused, bool Eco, bool Saving, int Sky,
        bool Sampled, bool Failed, int Districts, Resident[] Residents, double? Cpu, int? Battery,
        bool Unplugged, bool Saver, long? Received, long? Sent, long? Disk, Scene? Frame,
        string Wallpaper, int? WallpaperDistrict, string? WallpaperError, string? SamplerError);
    private sealed record Residence(Button Button, TextBlock Site, TextBlock Details, TextBlock Usage);

    private readonly JsonSerializerOptions jsonOptions = new() { PropertyNameCaseInsensitive = true };
    private readonly DispatcherTimer clock = new();
    private readonly List<(Button Action, Button Stop, TextBlock Status)> commands = [];
    private readonly Dictionary<string, Residence> rows = new(StringComparer.OrdinalIgnoreCase);
    private readonly StackPanel directory = new() { Spacing = 5 };
    private readonly TextBox find = new() { PlaceholderText = "Find an app or executable" };
    private readonly ComboBox sort = new() { ItemsSource = new[] { "Site", "Name", "Memory", "CPU" }, SelectedIndex = 1, Width = 132 };
    private readonly ComboBox sky = new() { ItemsSource = new[] { "Battery sky", "Day", "Sunset", "Night" }, SelectedIndex = 0, Width = 137 };
    private readonly ToggleButton eco = new() { Content = "Low power" };
    private readonly TextBlock directoryStatus = Caption(""), status = Caption("Drawing the island…");
    private readonly TextBlock power = Caption("");
    private readonly TextBlock[] readings = Enumerable.Range(0, 6).Select(_ => Heading("—")).ToArray();
    private Snapshot? latest;
    private int section = -1, viewId;
    private bool drawing, pending, framePending, changing, applying, finished, background;

    private static StackPanel Bar(params UIElement[] controls)
    {
        var bar = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 7 };
        foreach (var control in controls) bar.Children.Add(control);
        return bar;
    }

    private static Grid Vertical(FrameworkElement top, FrameworkElement body, FrameworkElement bottom)
    {
        var grid = new Grid { RowSpacing = 10 };
        grid.RowDefinitions.Add(new() { Height = GridLength.Auto });
        grid.RowDefinitions.Add(new());
        grid.RowDefinitions.Add(new() { Height = GridLength.Auto });
        Grid.SetRow(body, 1);
        Grid.SetRow(bottom, 2);
        grid.Children.Add(top);
        grid.Children.Add(body);
        grid.Children.Add(bottom);
        return grid;
    }

    private static TextBlock Note(string message) => new() { Text = message, TextWrapping = TextWrapping.Wrap };

    private void BuildPages()
    {
        CanClosePreviewAsync = () => Task.FromResult(!changing);
        clock.Tick += (_, _) => RefreshCity(false);
        Activated += (_, args) => background = args.WindowActivationState == WindowActivationState.Deactivated;
        AddCityPage(0, "Island", "\uE81E", BuildIsland());
        AddCityPage(1, "Buildings", "\uE8FD", BuildDirectory());
        AddCityPage(2, "City key", "\uE9D9", BuildKey());
        AddCityPage(3, "Wallpaper", "\uE7F4", BuildWallpaper());
        AddCityPage(4, "Settings", "\uE713", BuildSettings());
        AddAccelerator(VirtualKey.F, VirtualKeyModifiers.Control, FindBuilding);
        AddAccelerator(VirtualKey.F11, VirtualKeyModifiers.None, async () => await GuardAsync(ToggleFullScreen));
        Root.KeyDown += IslandKey;
        AutomationProperties.SetName(sky, "Island lighting");
        sky.SelectionChanged += async (_, _) =>
        {
            if (!applying && sky.SelectedIndex >= 0)
                await GuardAsync(() => Change("sky", sky.SelectedIndex));
        };
        eco.Click += async (_, _) => await GuardAsync(() => Change("power", eco.IsChecked == true));
    }

    private void AddCityPage(int index, string title, string icon, FrameworkElement body)
    {
        var action = ActionButton("Start city", StartOrPause, true);
        var stop = ActionButton("Stop", () => Change("stop"));
        stop.Visibility = Visibility.Collapsed;
        ToolTipService.SetToolTip(stop, "Detach the wallpaper, stop sampling and clear app names and readings");
        var label = Caption("Off");
        label.VerticalAlignment = VerticalAlignment.Center;
        commands.Add((action, stop, label));
        AddPage(title, icon, body, () =>
        {
            section = index;
            viewId++;
            if (index != 0) ShowIslandControls(true);
            if (index == 1) UpdateDirectory();
            RefreshCity();
            return Task.CompletedTask;
        }, Bar(label, action, stop));
    }

    private Task StartOrPause() => Change(latest is not { Active: true } ? "start" : latest.Paused ? "resume" : "pause");

    private async Task Change(string op, object? value = null)
    {
        if (changing || finished) return;
        changing = true;
        viewId++;
        clock.Stop();
        try
        {
            if (op == "start" && !await ConfirmAsync("Build a city from this PC?",
                "Habitat will read windowed app names, process counts, CPU, memory, network and disk rates, and battery level locally. " +
                "Names may be visible on your screen. No document contents, network requests or history. Stop clears the city.", "Start city")) return;
            if (op == "attach" && !await ConfirmAsync("Start wallpaper for this session?",
                $"A separate view of district {district + 1} will appear behind the icons of the primary display. " +
                "Hovering and clicking can reveal app names and activity. Habitat checks pointer position and the primary button only over the desktop. " +
                "An icon click can also pin a tower. No clicks are recorded. Detach here, stop the city or close Habitat to remove the view. " +
                "Your Windows wallpaper setting and startup apps stay unchanged.", "Start wallpaper")) return;
            var next = await ReadCity(new
            {
                op, value, confirmed = op is "start" or "attach", window = Hwnd.ToInt64(), owner = Environment.ProcessId
            });
            if (!finished) Apply(next);
        }
        finally
        {
            changing = false;
            RefreshCity();
        }
    }

    private async Task<Snapshot> ReadCity(object request) =>
        (await CallAsync(request)).Deserialize<Snapshot>(jsonOptions)
            ?? throw new InvalidOperationException("No city data was returned.");

    // Only one read or frame can be outstanding. Drag and resize events coalesce
    // to the newest camera instead of queuing bitmaps on the engine pipe.
    private async void RefreshCity(bool forceFrame = true)
    {
        if (finished || section < 0) return;
        clock.Stop();
        pending = true;
        framePending |= forceFrame;
        if (drawing || changing) return;
        drawing = true;
        try
        {
            await GuardAsync(async () =>
            {
                long started = Environment.TickCount64;
                while (pending && !finished && !changing)
                {
                    pending = false;
                    if (AppWindow.Presenter is OverlappedPresenter { State: OverlappedPresenterState.Minimized }) break;
                    int id = viewId;
                    bool needsFrame = framePending || latest is { Active: true, Paused: false };
                    framePending = false;
                    object request = section == 0 && needsFrame && port.ActualWidth >= 1 && port.ActualHeight >= 1
                        ? new { op = "frame", camera = Camera(), focus = pinned }
                        : new { op = "report" };
                    var next = await ReadCity(request);
                    if (!finished && !changing && id == viewId) Apply(next);
                }
                if (finished || changing || latest is not { Active: true } || (latest.Paused && latest.Wallpaper == "off")) return;
                int delay = AppWindow.Presenter is OverlappedPresenter { State: OverlappedPresenterState.Minimized } ? 900
                    : latest.Wallpaper is "connecting" or "stopping" ? 140
                    : section != 0 || latest.Paused ? (latest.Saving ? 1900 : 800)
                    : latest.Saving ? 125 : background ? 84 : 34;
                clock.Interval = TimeSpan.FromMilliseconds(Math.Max(12, delay - (Environment.TickCount64 - started)));
                clock.Start();
            });
        }
        finally { drawing = false; }
    }

    private void Apply(Snapshot next)
    {
        bool stopped = latest is { Active: true } && !next.Active;
        if (next.WallpaperError is string error && latest?.WallpaperError != error)
            Notify(error, InfoBarSeverity.Warning);
        if (next.SamplerError is string failure && latest?.SamplerError != failure)
            Notify(failure, InfoBarSeverity.Warning);
        latest = next;
        if (stopped)
        {
            ShowIslandControls(true);
            directory.Children.Clear();
            rows.Clear();
            find.Text = "";
            ResetIsland();
        }
        string state = !next.Active ? "Off" : next.Paused ? "Paused" : next.Failed ? "Last known apps"
            : !next.Sampled ? "Starting…" : next.Saving ? "Live · low power" : "Live";
        foreach (var (action, stop, label) in commands)
        {
            action.Content = !next.Active ? "Start city" : next.Paused ? "Resume" : "Pause";
            stop.Visibility = ShowIf(next.Active);
            label.Text = state;
        }
        applying = true;
        try
        {
            sky.SelectedIndex = next.Sky;
            eco.IsChecked = next.Eco;
            UpdateSettings(next);
            UpdateWallpaper(next);
        }
        finally { applying = false; }
        if (pinned != null && !next.Residents.Any(a => a.Exe == pinned)) pinned = null;
        if (next.Frame is { } frame) Present(frame);
        status.Text = next switch
        {
            { Active: false } => "Start city to turn your open apps into towers. The island is local and nothing is recorded.",
            { Failed: true } => "Windows couldn't refresh the app list. Showing the last available buildings.",
            { Sampled: false, Paused: false } => "Locating windowed apps… Rates need a second reading.",
            _ => $"{next.Residents.Length} apps   ·   CPU {Percent(next.Cpu)}   ·   ↓ {Rate(next.Received)}   ↑ {Rate(next.Sent)}   ·   Disk {Rate(next.Disk)}"
        };
        if (section == 1) UpdateDirectory();
        if (section == 2 || stopped) UpdateKey(next);
    }

    private static string Percent(double? value) => value is double number ? $"{number * 100:0.0}%" : "—";
    private static string Bytes(long? bytes)
    {
        if (bytes == null) return "—";
        double number = bytes.Value;
        string[] units = ["B", "KiB", "MiB", "GiB", "TiB"];
        int i = 0;
        while (number >= 1024 && i < units.Length - 1) { number /= 1024; i++; }
        return $"{number:0.#} {units[i]}";
    }

    private static string Rate(long? value) => value == null ? "—" : Bytes(value) + "/s";
    private static string Usage(Resident app) => $"{Percent(app.Cpu)} CPU   ·   {Bytes(app.Memory)}";
    private static string Details(Resident app) => $"{app.Windows} window{(app.Windows == 1 ? "" : "s")}  ·  " +
        $"{app.Processes} process{(app.Processes == 1 ? "" : "es")}" + (app.Partial ? "  ·  partial" : "");

    private Grid BuildDirectory()
    {
        AutomationProperties.SetName(find, "Find an app or executable");
        AutomationProperties.SetName(sort, "Sort buildings by");
        find.TextChanged += (_, _) => UpdateDirectory();
        sort.SelectionChanged += (_, _) => UpdateDirectory();
        find.KeyDown += (_, e) =>
        {
            if (e.Key == VirtualKey.Enter && directory.Children.FirstOrDefault() is Button { Tag: string exe })
            {
                Locate(exe);
                e.Handled = true;
            }
        };
        var top = new Grid { ColumnSpacing = 8 };
        top.ColumnDefinitions.Add(new());
        top.ColumnDefinitions.Add(new() { Width = GridLength.Auto });
        Grid.SetColumn(sort, 1);
        top.Children.Add(find);
        top.Children.Add(sort);
        return Vertical(top, new ScrollViewer { Content = directory }, directoryStatus);
    }

    private Residence NewResidence(Resident app)
    {
        string exe = app.Exe;
        var site = Caption("");
        site.VerticalAlignment = VerticalAlignment.Center;
        var details = Caption("");
        var usage = Label("");
        var title = new StackPanel { Spacing = 4, Children = { Label(exe), details } };
        var button = new Button
        {
            Content = Row(site, title, Bar(usage, new FontIcon { Glyph = "\uE76C", FontSize = 13 })),
            HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Stretch,
            Padding = new(14, 10, 14, 10), Tag = exe
        };
        button.Click += (_, _) => Locate(exe);
        return new(button, site, details, usage);
    }

    private void UpdateDirectory()
    {
        if (section != 1 || latest == null) return;
        var terms = find.Text.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        var apps = latest.Residents.Where(a => terms.All(t => a.Exe.Contains(t, StringComparison.OrdinalIgnoreCase)));
        var visible = (sort.SelectedIndex switch
        {
            1 => apps.OrderBy(a => a.Exe, StringComparer.OrdinalIgnoreCase),
            2 => apps.OrderByDescending(a => a.Memory),
            3 => apps.OrderByDescending(a => a.Cpu),
            _ => apps.OrderBy(a => a.Lot),
        }).ToArray();
        directoryStatus.Text = !latest.Active ? "Start city to locate your windowed apps."
            : latest.Failed ? "Windows couldn't refresh the app list. Showing the last available buildings."
            : !latest.Sampled ? "Waiting for an app list…" : visible.Length == 0 ? "No matching windowed apps."
            : $"{visible.Length} of {latest.Residents.Length} buildings   ·   Select a row to pin its tower.";
        var names = visible.Select(a => a.Exe).ToArray();
        bool reorder = !directory.Children.OfType<Button>().Select(b => b.Tag as string).SequenceEqual(names);
        if (reorder) directory.Children.Clear();
        foreach (string unused in rows.Keys.Except(names, StringComparer.OrdinalIgnoreCase).ToArray()) rows.Remove(unused);
        foreach (var app in visible)
        {
            if (!rows.TryGetValue(app.Exe, out var row)) rows.Add(app.Exe, row = NewResidence(app));
            row.Site.Text = $"D{app.District + 1}  ·  {app.Lot + 1:00}" + (app.Exe == pinned ? "  •  Pinned" : "");
            row.Details.Text = Details(app) + (app.Progress < 1 ? $"  ·  Building {app.Progress:P0}" : "");
            row.Usage.Text = Usage(app);
            AutomationProperties.SetName(row.Button, $"Locate {app.Exe}, district {app.District + 1}, {Details(app)}, {Usage(app)}");
            if (reorder) directory.Children.Add(row.Button);
        }
    }

    private ScrollViewer BuildKey()
    {
        var grid = new Grid { RowSpacing = 10, ColumnSpacing = 10 };
        grid.ColumnDefinitions.Add(new());
        grid.ColumnDefinitions.Add(new());
        string[] titles = ["Towers", "Lit windows", "Road traffic", "Cargo ships", "Freight train", "Sky"];
        string[] descriptions =
        [
            "One tower per windowed executable. Memory adds height; new sites take five seconds to build.",
            "CPU lights rooms across the city. Each app can brighten its own building.",
            "Combined send and receive rates put cars on the road.",
            "Incoming bytes bring ships into the harbor. Adapter counts may overlap.",
            "Physical disk reads and writes drive the train. It parks at idle.",
            "Battery sky follows the charge level. Without a reading, the island stays at sunset."
        ];
        for (int i = 0; i < readings.Length; i++)
        {
            if (i % 2 == 0) grid.RowDefinitions.Add(new() { Height = GridLength.Auto });
            var tile = Card(new StackPanel { Spacing = 5, Children = { Caption(titles[i]), readings[i], Note(descriptions[i]) } });
            Grid.SetRow(tile, i / 2);
            Grid.SetColumn(tile, i % 2);
            grid.Children.Add(tile);
        }
        var help = Card(new StackPanel
        {
            Spacing = 8, Children =
            {
                Heading("Exploring the harbor"),
                Note("Drag to pan, wheel to zoom, Home to fit. Hover or click a tower to inspect it. Use Ctrl+F to find a building. " +
                     "On the island, use ← and → to visit towers, Page Up and Page Down for districts, or Esc to clear a pin."),
                power,
                Note("A dash means unavailable or warming up. Pause freezes the current readings. Stop discards the list. " +
                     "No packet contents, file contents or command lines are collected.")
            }
        });
        return new ScrollViewer { Content = new StackPanel { Spacing = 12, Children = { grid, help } } };
    }

    private void UpdateKey(Snapshot s)
    {
        readings[0].Text = s.Sampled ? $"{s.Residents.Length} apps · {s.Districts} district{(s.Districts == 1 ? "" : "s")}" : "—";
        readings[1].Text = Percent(s.Cpu);
        readings[2].Text = Rate(s.Received + s.Sent);
        readings[3].Text = Rate(s.Received);
        readings[4].Text = Rate(s.Disk);
        readings[5].Text = $"{sky.SelectedItem}  ·  {(s.Battery == null ? "—" : $"{s.Battery}%")}";
        power.Text = (s.Saving ? "Low power · 3-second samples" : "Standard · 1-second samples")
            + (s.Saver ? " · Windows energy saver" : s.Unplugged ? " · On battery" : "");
    }

    partial void OnPreviewClosed()
    {
        finished = true;
        clock.Stop();
    }
}
