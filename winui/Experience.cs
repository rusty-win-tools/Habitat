using System.Text.Json;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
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
    private sealed record Residence(Button Button, TextBlock Site, TextBlock Details, TextBlock Windows,
        TextBlock Processes, TextBlock Cpu, TextBlock Memory);

    private readonly JsonSerializerOptions jsonOptions = new() { PropertyNameCaseInsensitive = true };
    private readonly DispatcherTimer clock = new();
    private readonly List<(Button Action, Button Stop, TextBlock Status)> commands = [];
    private readonly Dictionary<string, Residence> rows = new(StringComparer.OrdinalIgnoreCase);
    private readonly StackPanel directory = new() { Spacing = 2 };
    private readonly Border directoryHeader = new() { Style = StyleFor("Inset"), Padding = new(13, 6, 13, 6), Visibility = Visibility.Collapsed };
    private readonly ContentControl directoryEmpty = new() { HorizontalContentAlignment = HorizontalAlignment.Stretch, IsTabStop = false };
    private bool wideDirectory;
    private readonly TextBox find = new() { PlaceholderText = "Find an app or executable" };
    private readonly ComboBox sort = new() { ItemsSource = new[] { "Site", "Name", "Memory", "CPU" }, SelectedIndex = 1, Width = 132 };
    private readonly ComboBox sky = new() { ItemsSource = new[] { "Battery sky", "Day", "Sunset", "Night" }, SelectedIndex = 0, Width = 137 };
    private readonly ToggleButton eco = new() { Content = "Low power" };
    private readonly TextBlock directoryStatus = Hint(""), status = Hint("Drawing the island…");
    private readonly TextBlock power = Hint("");
    private readonly TextBlock[] readings = Enumerable.Range(0, 6).Select(_ => Heading("—")).ToArray();
    private Snapshot? latest;
    private int section = -1, viewId;
    private bool drawing, pending, framePending, changing, applying, finished, background;

    private static TextBlock Hint(string text)
    {
        var hint = Caption(text);
        hint.TextWrapping = TextWrapping.Wrap;
        hint.TextTrimming = TextTrimming.None;
        return hint;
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

    private static Border ToolbarLabel(TextBlock value) => new() { MinHeight = 34, Child = value };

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
        }, RustyUi.Toolbar(ToolbarLabel(label), action, stop));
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
        if (section == 0 || stopped) UpdateIslandReadings(next);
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
        var filters = RustyUi.Cells((find, 1), (sort, 1));
        filters.ColumnDefinitions[1].Width = GridLength.Auto;
        directoryHeader.Child = BuildingHeader();
        var top = new StackPanel { Spacing = 10, Children = { filters, directoryHeader } };
        var body = new StackPanel { Children = { directoryEmpty, directory } };
        var page = Vertical(top, new ScrollViewer { Content = body }, directoryStatus);
        page.SizeChanged += (_, e) =>
        {
            bool wide = e.NewSize.Width >= 744;
            if (e.NewSize.Width <= 0 || wide == wideDirectory) return;
            wideDirectory = wide;
            directoryHeader.Child = BuildingHeader();
            UpdateDirectory(rebuild: true);
        };
        return page;
    }

    private Grid BuildingHeader() => BuildingColumns(Caption("Executable"), RustyUi.Cell("Site", true, true),
        RustyUi.Cell("Windows", true, true), RustyUi.Cell("Processes", true, true),
        RustyUi.Cell("CPU", true, true), RustyUi.Cell("Memory", true, true), new Border());

    private Grid BuildingColumns(FrameworkElement title, TextBlock site, TextBlock windows, TextBlock processes,
        TextBlock cpu, TextBlock memory, FrameworkElement indicator)
    {
        var line = wideDirectory
            ? RustyUi.Cells((title, 3.4), (site, 1.15), (windows, 1), (processes, 1.1), (cpu, .95), (memory, 1.35), (indicator, 1))
            : RustyUi.Cells((title, 3.5), (cpu, 1), (memory, 1.4), (indicator, 1));
        line.ColumnDefinitions[^1].Width = new GridLength(14);
        return line;
    }

    private Residence NewResidence(Resident app)
    {
        string exe = app.Exe;
        var site = RustyUi.Cell("", true, true);
        var details = RustyUi.Cell("", muted: true);
        var windows = RustyUi.Cell("", true);
        var processes = RustyUi.Cell("", true);
        var cpu = RustyUi.Cell("", true);
        var memory = RustyUi.Cell("", true);
        var title = new StackPanel { Spacing = 3, Children = { Label(exe), details } };
        var button = new Button
        {
            Content = BuildingColumns(title, site, windows, processes, cpu, memory, new FontIcon { Glyph = "\uE76C", FontSize = 12 }),
            Style = StyleFor("SubtleButtonStyle"),
            HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Stretch,
            Padding = new(12, 8, 12, 8), Tag = exe
        };
        button.Click += (_, _) => Locate(exe);
        return new(button, site, details, windows, processes, cpu, memory);
    }

    private void ShowDirectoryState(Snapshot city, int visible)
    {
        directoryHeader.Visibility = directoryStatus.Visibility = ShowIf(visible != 0);
        directoryEmpty.Visibility = ShowIf(visible == 0);
        if (visible != 0)
        {
            directoryStatus.Text = city.Failed ? "Windows couldn't refresh the app list. Showing the last available buildings."
                : $"{visible} of {city.Residents.Length} buildings   ·   Select a row to pin its tower.";
            return;
        }
        var (title, message) = city switch
        {
            { Active: false } => ("City is off", "Choose Start city to build towers from your windowed apps. Stop removes the list and readings."),
            { Failed: true } => ("App list unavailable", "Windows couldn't refresh the list. Habitat will try again when sampling resumes."),
            { Sampled: false, Paused: true } => ("Sampling paused", "Resume the city to locate windowed apps."),
            { Sampled: false } => ("Locating apps…", "The first sample will populate the building directory."),
            { Residents.Length: 0 } => ("No windowed apps", "Open an app window and check again after the next sample."),
            _ => ("No matching buildings", "Clear the search or try another executable name.")
        };
        if (directoryEmpty.Tag as string == title) return;
        directoryEmpty.Tag = title;
        directoryEmpty.Content = RustyUi.Empty("\uE8FD", title, message);
    }

    private void UpdateDirectory(bool rebuild = false)
    {
        if (section != 1 || latest == null)
        {
            if (rebuild) { rows.Clear(); directory.Children.Clear(); }
            return;
        }
        var terms = find.Text.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        var apps = latest.Residents.Where(a => terms.All(t => a.Exe.Contains(t, StringComparison.OrdinalIgnoreCase)));
        var visible = (sort.SelectedIndex switch
        {
            1 => apps.OrderBy(a => a.Exe, StringComparer.OrdinalIgnoreCase),
            2 => apps.OrderByDescending(a => a.Memory),
            3 => apps.OrderByDescending(a => a.Cpu),
            _ => apps.OrderBy(a => a.Lot),
        }).ToArray();
        ShowDirectoryState(latest, visible.Length);
        var names = visible.Select(a => a.Exe).ToArray();
        bool reorder = rebuild || !directory.Children.OfType<Button>().Select(b => b.Tag as string).SequenceEqual(names);
        var focused = reorder && FocusManager.GetFocusedElement(Root.XamlRoot) is Button { Tag: string exe } && rows.ContainsKey(exe)
            ? exe : null;
        if (reorder) directory.Children.Clear();
        if (rebuild) rows.Clear();
        foreach (string unused in rows.Keys.Except(names, StringComparer.OrdinalIgnoreCase).ToArray()) rows.Remove(unused);
        foreach (var app in visible)
        {
            if (!rows.TryGetValue(app.Exe, out var row)) rows.Add(app.Exe, row = NewResidence(app));
            row.Site.Text = $"D{app.District + 1} · {app.Lot + 1:00}";
            row.Windows.Text = app.Windows.ToString("N0");
            row.Processes.Text = app.Processes.ToString("N0");
            row.Cpu.Text = Percent(app.Cpu);
            row.Memory.Text = Bytes(app.Memory);
            var states = new List<string>();
            if (app.Exe == pinned) states.Add("Pinned");
            if (app.Progress < 1) states.Add($"Building {app.Progress:P0}");
            if (!wideDirectory) states.Add($"{row.Site.Text}  ·  {Details(app)}");
            else if (app.Partial) states.Add("Partial reading");
            row.Details.Text = string.Join("  ·  ", states);
            row.Details.Visibility = ShowIf(states.Count > 0);
            string description = $"{app.Exe}, district {app.District + 1}, site {app.Lot + 1}, {Details(app)}, {Usage(app)}";
            if (!description.Equals(ToolTipService.GetToolTip(row.Button)))
            {
                AutomationProperties.SetName(row.Button, "Locate " + description);
                ToolTipService.SetToolTip(row.Button, description);
            }
            if (reorder) directory.Children.Add(row.Button);
        }
        if (focused != null && rows.TryGetValue(focused, out var current)) current.Button.Focus(FocusState.Keyboard);
    }

    private ScrollViewer BuildKey()
    {
        var tiles = new List<FrameworkElement>();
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
            readings[i].TextWrapping = TextWrapping.Wrap;
            tiles.Add(Card(new StackPanel { Spacing = 6, Children = { Caption(titles[i]), readings[i], Note(descriptions[i]) } }));
        }
        var help = Card(new StackPanel
        {
            Spacing = 8, Children =
            {
                Heading("Exploring the harbor"),
                Note("Drag to pan, wheel to zoom, Home to fit. Hover or pin a tower to inspect it. Use Ctrl+F to find a building."),
                Hint("Use ← and → to visit towers, Page Up and Page Down for districts, or Esc to clear a pin."),
                ActionButton("Find a building", () => { FindBuilding(); return Task.CompletedTask; })
            }
        });
        var sampling = Card(new StackPanel
        {
            Spacing = 8, Children =
            {
                Heading("Sampling"), power,
                Note("A dash means unavailable or warming up. Pause freezes readings. Stop discards the list."),
                Hint("No packet contents, file contents or command lines are collected.")
            }
        });
        return new ScrollViewer { Content = new StackPanel
        {
            Spacing = 12, Children = { RustyUi.Tiles(tiles, 248, 3), RustyUi.Pair(help, sampling, 660) }
        } };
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
