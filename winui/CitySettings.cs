using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace RustyPreview;

public sealed partial class MainWindow
{
    private readonly ComboBox settingsSky = new()
    {
        Header = "Lighting", ItemsSource = new[] { "Follow battery charge", "Day", "Sunset", "Night" }, SelectedIndex = 0
    };
    private readonly CheckBox settingsPaused = new() { Content = "Pause motion and sampling", IsEnabled = false };
    private readonly CheckBox settingsEco = new() { Content = "Always use low power" };
    private readonly TextBlock settingsPower = Hint(""), wallpaperState = Heading(""), wallpaperDetail = Note("");
    private readonly Button wallpaperToggle = new() { Content = "Start wallpaper…", IsEnabled = false };
    private readonly Button minimizeCity = new() { Content = "Minimize Habitat", Visibility = Visibility.Collapsed };
    private readonly ProgressRing connecting = new() { Width = 21, Height = 21, Visibility = Visibility.Collapsed };
    private bool FullScreen => AppWindow.Presenter.Kind == AppWindowPresenterKind.FullScreen;

    private void FindBuilding()
    {
        GoTo(1);
        find.Focus(FocusState.Keyboard);
        find.SelectAll();
    }

    private void ShowIslandControls(bool show)
    {
        if (islandLayout == null || show == !controlsHidden) return;
        controlsHidden = !show;
        if (show)
        {
            Root.Children.Remove(island);
            Grid.SetRow(island, 1);
            Grid.SetRowSpan(island, 1);
            islandLayout.Children.Add(island);
            Navigation.Visibility = Visibility.Visible;
        }
        else
        {
            islandLayout.Children.Remove(island);
            Grid.SetRow(island, FullScreen ? 0 : 1);
            Grid.SetRowSpan(island, FullScreen ? 2 : 1);
            Root.Children.Add(island);
            Navigation.Visibility = Visibility.Collapsed;
        }
        if (section == 0) island.Focus(FocusState.Programmatic);
    }

    private Task ToggleFullScreen()
    {
        if (pointer != null || changing) return Task.CompletedTask;
        if (section != 0) GoTo(0);
        ShowIslandControls(true);
        bool enter = !FullScreen;
        AppWindow.SetPresenter(enter ? AppWindowPresenterKind.FullScreen : AppWindowPresenterKind.Default);
        ShowIslandControls(!enter);
        return Task.CompletedTask;
    }

    private MenuFlyout IslandMenu()
    {
        var menu = new MenuFlyout();
        MenuFlyoutItem Command(string name, Action execute)
        {
            var item = new MenuFlyoutItem { Text = name };
            item.Click += (_, _) => execute();
            menu.Items.Add(item);
            return item;
        }
        Command("Find a building    Ctrl+F", FindBuilding);
        Command("City key", () => GoTo(2));
        Command("Wallpaper…", () => GoTo(3));
        Command("Settings", () => GoTo(4));
        menu.Items.Add(new MenuFlyoutSeparator());
        Command("Fit island    Home", FitIsland);
        var pauseCity = Command("Pause", async () => await GuardAsync(StartOrPause));
        var controls = Command("Hide controls", () => ShowIslandControls(controlsHidden));
        var full = Command("Full screen", async () => await GuardAsync(ToggleFullScreen));
        menu.Opening += (_, _) =>
        {
            pauseCity.IsEnabled = latest is { Active: true };
            pauseCity.Text = latest is { Paused: true } ? "Resume    Space" : "Pause    Space";
            controls.Text = controlsHidden ? "Show controls    H" : "Hide controls    H";
            full.Text = FullScreen ? "Leave full screen    F11" : "Full screen    F11";
        };
        return menu;
    }

    private ScrollViewer BuildWallpaper()
    {
        wallpaperToggle.Style = StyleFor("AccentButtonStyle");
        wallpaperToggle.Click += async (_, _) =>
        {
            if (changing || latest is not { Active: true }) return;
            await GuardAsync(() => latest.Wallpaper == "off" ? Change("attach", district) : Change("detach"));
        };
        minimizeCity.Click += (_, _) =>
        {
            if (latest?.Wallpaper != "attached") return;
            if (FullScreen) AppWindow.SetPresenter(AppWindowPresenterKind.Default);
            if (AppWindow.Presenter is OverlappedPresenter window) window.Minimize();
        };
        wallpaperState.TextWrapping = TextWrapping.Wrap;
        var primary = Card(new StackPanel
        {
            Spacing = 10, Children =
            {
                Caption("Primary display"), wallpaperState, wallpaperDetail,
                RustyUi.Toolbar(wallpaperToggle, minimizeCity, connecting,
                    ActionButton("Choose a district on the island", () => { GoTo(0); return Task.CompletedTask; }))
            }
        });
        var pointerHelp = Card(new StackPanel
        {
            Spacing = 8, Children =
            {
                Heading("Behind your icons"),
                Note("Hover a tower to see its app and activity. Click to pin; click again or on the water to clear. Desktop icons and selection still work normally."),
                Hint("Habitat checks the pointer and primary mouse button only over the desktop. An icon click can also pin a tower. No pointer history is saved.")
            }
        });
        var compatibility = Card(new StackPanel
        {
            Spacing = 8, Children =
            {
                Heading("Power and compatibility"),
                Note("The desktop view sleeps when covered and slows on battery. Lighting, pause and low power apply to both views."),
                Hint("Requires a compatible Windows Explorer layer. Reconnect here after Explorer or the display layout changes."),
                ActionButton("Motion and power", () => { GoTo(4); return Task.CompletedTask; })
            }
        });
        return new ScrollViewer { Content = new StackPanel
        {
            Spacing = 12, Children =
            {
                primary,
                Hint("Return from the taskbar to detach. Stop or close Habitat to remove the view. No startup entry or Windows wallpaper setting is changed."),
                RustyUi.Pair(pointerHelp, compatibility, 680)
            }
        } };
    }

    private void UpdateWallpaper(Snapshot city)
    {
        int site = Math.Min(city.WallpaperDistrict ?? district, city.Districts - 1) + 1;
        wallpaperState.Text = city.Wallpaper switch
        {
            "connecting" => "Connecting to the Explorer desktop…",
            "attached" => $"Attached behind the icons   ·   District {site}" + (city.Paused ? "   ·   Paused" : ""),
            "stopping" => "Detaching the desktop view…",
            _ => city.Active ? $"District {site}   ·   This session only" : "Start the city before connecting a wallpaper."
        };
        wallpaperDetail.Text = city.WallpaperError ?? (city.Wallpaper == "off"
            ? "Show an interactive island behind your icons while Habitat runs. Your configured wallpaper stays in place."
            : "Detach here before switching the desktop to another district.");
        wallpaperToggle.Content = city.Wallpaper == "off" ? "Start wallpaper…" : "Detach wallpaper";
        wallpaperToggle.IsEnabled = city.Active && city.Wallpaper != "stopping";
        minimizeCity.Visibility = ShowIf(city.Wallpaper == "attached");
        connecting.IsActive = city.Wallpaper is "connecting" or "stopping";
        connecting.Visibility = ShowIf(connecting.IsActive);
    }

    private ScrollViewer BuildSettings()
    {
        settingsSky.SelectionChanged += async (_, _) =>
        {
            if (!applying && settingsSky.SelectedIndex >= 0)
                await GuardAsync(() => Change("sky", settingsSky.SelectedIndex));
        };
        settingsEco.Click += async (_, _) => await GuardAsync(() => Change("power", settingsEco.IsChecked == true));
        settingsPaused.Click += async (_, _) => await GuardAsync(StartOrPause);
        settingsSky.HorizontalAlignment = HorizontalAlignment.Stretch;
        var light = Card(new StackPanel
        {
            Spacing = 10, Children =
            {
                settingsSky,
                Note("Battery follows remaining charge: high is daylight, low is night. Without a reading the sky stays at sunset."),
                Hint("Lighting changes apply to the island and the desktop view.")
            }
        });
        var motion = Card(new StackPanel
        {
            Spacing = 7, Children =
            {
                Heading("Motion and power"), settingsPaused, settingsEco, RustyUi.Inset(settingsPower),
                Hint("Low power is automatic on battery and in Windows energy saver. The window stops rendering when minimized.")
            }
        });
        static Grid Shortcut(string key, string action)
        {
            var text = Note(action);
            text.VerticalAlignment = VerticalAlignment.Center;
            return RustyUi.Cells((RustyUi.Badge(key), 1), (text, 1.75));
        }
        var navigation = new StackPanel
        {
            Spacing = 7, Children =
            {
                Shortcut("Wheel / + / −", "Zoom at the pointer or center"),
                Shortcut("Drag", "Pan the island"),
                Shortcut("Home", "Fit the island"),
                Shortcut("← / →", "Visit towers"),
                Shortcut("Ctrl+F", "Find a building"),
                Shortcut("PgUp / PgDn", "Switch districts")
            }
        };
        var view = new StackPanel
        {
            Spacing = 7, Children =
            {
                Shortcut("Space", "Pause or resume"),
                Shortcut("E", "Toggle low power"),
                Shortcut("H", "Hide or show controls"),
                Shortcut("F11", "Enter or leave full screen"),
                Shortcut("Esc", "Return to the island, leave full screen or clear a pin"),
                Shortcut("Right-click", "Open view options")
            }
        };
        var keys = Card(new StackPanel
        {
            Spacing = 10, Children =
            {
                Heading("Island controls"),
                RustyUi.Pair(navigation, view, 690),
                Hint("Each district has room for 20 apps. Use Page Up and Page Down when the city spans multiple districts.")
            }
        });
        return new ScrollViewer { Content = new StackPanel { Spacing = 12, Children = { RustyUi.Pair(light, motion, 670, .85), keys } } };
    }

    private void UpdateSettings(Snapshot city)
    {
        settingsSky.SelectedIndex = city.Sky;
        settingsPaused.IsEnabled = city.Active;
        settingsPaused.IsChecked = city.Paused;
        settingsEco.IsChecked = city.Eco;
        settingsPower.Text = city.Saving
            ? "Low power   ·   3-second samples   ·   Up to 8 fps in the window and 5 fps on the desktop."
            : "Standard   ·   1-second samples   ·   Up to 30 fps in the window and 15 fps on the desktop.";
    }
}
