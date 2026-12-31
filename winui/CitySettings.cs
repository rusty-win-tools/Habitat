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
    private readonly TextBlock settingsPower = Note(""), wallpaperState = Note(""), wallpaperDetail = Note("");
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
        var primary = Card(new StackPanel
        {
            Spacing = 11, Children =
            {
                Heading("Primary display"), wallpaperState, wallpaperDetail,
                Bar(wallpaperToggle, minimizeCity, connecting),
                ActionButton("Choose a district on the island", () => { GoTo(0); return Task.CompletedTask; })
            }
        });
        var pointerHelp = Card(new StackPanel
        {
            Spacing = 8, Children =
            {
                Heading("Behind your icons"),
                Note("Hover a tower to see its app and activity. Click to pin; click again or on the water to clear. Desktop icons and selection still work normally."),
                Note("Habitat checks the pointer and primary mouse button only over the desktop. An icon click can also pin a tower. No pointer history is saved."),
                Note("Return from the taskbar to detach. Stop or close Habitat to remove the view. No startup entry or Windows wallpaper setting is changed.")
            }
        });
        var compatibility = Card(new StackPanel
        {
            Spacing = 8, Children =
            {
                Heading("Power and compatibility"),
                Note("Requires a compatible Windows Explorer layer. Reconnect here after Explorer or the display layout changes."),
                Note("The desktop view sleeps when covered and slows on battery. Lighting, pause and low power apply to both views.")
            }
        });
        return new ScrollViewer { Content = new StackPanel { Spacing = 12, Children = { primary, pointerHelp, compatibility } } };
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
        var light = Card(new StackPanel
        {
            Spacing = 8, Children =
            {
                settingsSky,
                Note("Battery follows remaining charge: high is daylight, low is night. Without a reading the sky stays at sunset.")
            }
        });
        var motion = Card(new StackPanel
        {
            Spacing = 7, Children =
            {
                Heading("Motion and power"), settingsPaused, settingsEco, settingsPower,
                Note("Low power is automatic on battery and in Windows energy saver. The window stops rendering when minimized.")
            }
        });
        var keys = Card(new StackPanel
        {
            Spacing = 8, Children =
            {
                Heading("Island controls"),
                Note("Wheel or + / −   ·   Zoom around the pointer or center\nDrag or Home   ·   Pan or fit the island"),
                Note("← / →   ·   Visit towers     Ctrl+F   ·   Find an app\nPage Up / Page Down   ·   Switch districts when there are more than 20 apps"),
                Note("Space   ·   Pause or resume     E   ·   Toggle low power\nH   ·   Hide controls     F11   ·   Full screen     Esc   ·   Back to city, exit full screen or clear a pin"),
                Note("Right-click the island for view options.")
            }
        });
        return new ScrollViewer { Content = new StackPanel { Spacing = 12, Children = { light, motion, keys } } };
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
