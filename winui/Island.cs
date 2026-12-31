using System.Runtime.InteropServices.WindowsRuntime;
using Microsoft.UI;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Microsoft.UI.Xaml.Shapes;
using Windows.Foundation;
using Windows.System;
using Windows.UI.Core;

namespace RustyPreview;

public sealed partial class MainWindow
{
    private readonly Grid port = new() { Background = new SolidColorBrush(Colors.MidnightBlue), CornerRadius = new(10) };
    private Grid? islandLayout;
    private bool controlsHidden;
    private readonly ContentControl island = new()
    {
        HorizontalContentAlignment = HorizontalAlignment.Stretch,
        VerticalContentAlignment = VerticalAlignment.Stretch,
        UseSystemFocusVisuals = true, IsTabStop = true
    };
    private readonly Image harbor = new() { IsHitTestVisible = false, Stretch = Stretch.Fill };
    private readonly Canvas overlay = new() { IsHitTestVisible = false, Visibility = Visibility.Collapsed };
    private readonly Polygon outline = new() { StrokeThickness = 2 };
    private readonly Border tip = new()
    {
        Width = 238, Padding = new(12, 8, 12, 8), CornerRadius = new(8), BorderThickness = new(1),
        Background = new SolidColorBrush(Windows.UI.Color.FromArgb(240, 14, 27, 50))
    };
    private readonly TextBlock tipName = Label(""), tipUsage = Caption(""), tipCount = Caption("");
    private readonly Button previous = IconButton("\uE76B", "Previous district (Page Up)"),
        following = IconButton("\uE76C", "Next district (Page Down)");
    private readonly TextBlock districtTitle = Label("District 1 / 1"), magnification = Caption("100%");
    private Scene? shown;
    private string? pinned;
    private int district;
    private double zoom = 1, panX, panY, startPanX, startPanY;
    private uint? pointer;
    private Point down;
    private Point? hover;
    private bool dragged;

    private Grid BuildIsland()
    {
        var minus = IconButton("\uE71F", "Zoom out");
        var plus = IconButton("\uE8A3", "Zoom in");
        var fit = IconButton("\uE9A6", "Fit island (Home)");
        var search = IconButton("\uE721", "Find a building (Ctrl+F)");
        var options = IconButton("\uE713", "Settings");
        var wallpaper = IconButton("\uE7F4", "Wallpaper options");
        var full = IconButton("\uE740", "Toggle full screen (F11)");
        previous.IsEnabled = following.IsEnabled = false;
        previous.Click += (_, _) => District(-1);
        following.Click += (_, _) => District(1);
        minus.Click += (_, _) => Zoom(0.8, Center);
        plus.Click += (_, _) => Zoom(1.25, Center);
        fit.Click += (_, _) => FitIsland();
        search.Click += (_, _) => FindBuilding();
        options.Click += (_, _) => GoTo(4);
        wallpaper.Click += (_, _) => GoTo(3);
        full.Click += async (_, _) => await GuardAsync(ToggleFullScreen);
        magnification.VerticalAlignment = VerticalAlignment.Center;
        var toolbar = new ScrollViewer
        {
            Content = Bar(previous, districtTitle, following, search, minus, magnification, plus, fit, sky, eco, wallpaper, options, full),
            HorizontalScrollMode = ScrollMode.Enabled, HorizontalScrollBarVisibility = ScrollBarVisibility.Auto,
            VerticalScrollMode = ScrollMode.Disabled, VerticalScrollBarVisibility = ScrollBarVisibility.Disabled
        };
        tipName.Foreground = tipUsage.Foreground = tipCount.Foreground = new SolidColorBrush(Colors.White);
        tip.Child = new StackPanel { Spacing = 3, Children = { tipName, tipUsage, tipCount } };
        overlay.Children.Add(outline);
        overlay.Children.Add(tip);
        port.Children.Add(harbor);
        port.Children.Add(overlay);
        port.SizeChanged += (_, e) =>
        {
            port.Clip = new RectangleGeometry { Rect = new Rect(0, 0, e.NewSize.Width, e.NewSize.Height) };
            if (section == 0) RefreshCity();
        };
        port.PointerPressed += PressIsland;
        port.PointerMoved += MoveOnIsland;
        port.PointerReleased += ReleaseIsland;
        port.PointerExited += (_, _) => { hover = null; Inspect(); };
        port.PointerCanceled += (_, _) => pointer = null;
        port.PointerCaptureLost += (_, _) => pointer = null;
        port.PointerWheelChanged += (_, e) =>
        {
            if (pointer != null) return;
            var p = e.GetCurrentPoint(port);
            Zoom(p.Properties.MouseWheelDelta > 0 ? 1.2 : 1 / 1.2, p.Position);
            e.Handled = true;
        };
        island.Content = port;
        port.ContextFlyout = IslandMenu();
        AutomationProperties.SetName(island, "Activity island. Drag to pan, scroll to zoom, click a tower to pin it. Use arrow keys to visit towers.");
        return islandLayout = Vertical(toolbar, island, status);
    }

    private Point Center => new(port.ActualWidth / 2, port.ActualHeight / 2);
    private double Scale => Math.Max(0.001, Math.Min(port.ActualWidth / 1060, port.ActualHeight / 712) * zoom);

    private object Camera()
    {
        double w = port.ActualWidth, h = port.ActualHeight;
        double density = Math.Min(Root.XamlRoot.RasterizationScale,
            Math.Min(Math.Min(1360 / w, 1024 / h), Math.Sqrt(880_000 / (w * h))));
        return new
        {
            width = Math.Max(1, (int)(w * density)), height = Math.Max(1, (int)(h * density)),
            zoom, pan = new[] { panX, panY }, district
        };
    }

    private void Present(Scene frame)
    {
        if (harbor.Source is not WriteableBitmap bitmap || bitmap.PixelWidth != frame.Width || bitmap.PixelHeight != frame.Height)
            harbor.Source = bitmap = new WriteableBitmap(frame.Width, frame.Height);
        using (var stream = bitmap.PixelBuffer.AsStream()) stream.Write(frame.Pixels);
        bitmap.Invalidate();
        shown = frame;
        district = frame.District;
        int count = latest?.Districts ?? 1;
        previous.IsEnabled = following.IsEnabled = count > 1;
        districtTitle.Text = $"District {district + 1} / {count}";
        magnification.Text = $"{zoom * 100:0}%";
        Inspect();
    }

    private void ResetIsland()
    {
        pointer = null;
        pinned = null;
        hover = null;
        district = 0;
        zoom = 1;
        panX = panY = 0;
        shown = null;
        harbor.Source = null;
        previous.IsEnabled = following.IsEnabled = false;
        districtTitle.Text = "District 1 / 1";
        magnification.Text = "100%";
        tipName.Text = tipUsage.Text = tipCount.Text = "";
        overlay.Visibility = Visibility.Collapsed;
    }

    private void FitIsland()
    {
        panX = panY = 0;
        zoom = 1;
        hover = null;
        viewId++;
        RefreshCity();
    }

    private void Pan(double x, double y)
    {
        panX = Math.Clamp(x, -420, 420);
        panY = Math.Clamp(y, -238, 305);
        RefreshCity();
    }

    private void Zoom(double factor, Point anchor)
    {
        double before = Scale;
        zoom = Math.Clamp(zoom * factor, 0.72, 3.8);
        double step = 1 / Scale - 1 / before;
        Pan(panX + (anchor.X - Center.X) * step, panY + (anchor.Y - port.ActualHeight * 0.585) * step);
    }

    private void District(int delta)
    {
        if (latest is not { Districts: > 1 }) return;
        district = (district + delta + latest.Districts) % latest.Districts;
        pinned = null;
        FitIsland();
    }

    private void Locate(string exe)
    {
        if (latest?.Residents.FirstOrDefault(a => a.Exe == exe) is not { } resident) return;
        pinned = exe;
        district = resident.District;
        if (section != 0) GoTo(0);
        FitIsland();
        island.Focus(FocusState.Keyboard);
    }

    private void Visit(int step)
    {
        if (latest?.Residents is not { Length: > 0 } apps) return;
        int old = Array.FindIndex(apps, a => a.Exe == pinned);
        if (old < 0) old = step > 0 ? apps.Length - 1 : 0;
        Locate(apps[(old + step + apps.Length) % apps.Length].Exe);
    }

    private async void IslandKey(object sender, KeyRoutedEventArgs e)
    {
        static bool Held(VirtualKey key) =>
            (InputKeyboardSource.GetKeyStateForCurrentThread(key) & CoreVirtualKeyStates.Down) != 0;
        if (hostDialog || hostClosing || hostCheckingClose || changing || Held(VirtualKey.Control) || Held(VirtualKey.Menu)) return;
        if (e.Key == VirtualKey.Escape)
        {
            e.Handled = true;
            if (pointer != null)
            {
                port.ReleasePointerCaptures();
                pointer = null;
                Pan(startPanX, startPanY);
            }
            else if (section != 0) GoTo(0);
            else if (FullScreen) await GuardAsync(ToggleFullScreen);
            else
            {
                ShowIslandControls(true);
                pinned = null;
                hover = null;
                Inspect();
            }
            return;
        }
        if (section != 0 || pointer != null || FocusManager.GetFocusedElement(Root.XamlRoot) is TextBox or ComboBox) return;
        switch (e.Key)
        {
            case VirtualKey.Home: FitIsland(); break;
            case VirtualKey.PageUp: District(-1); break;
            case VirtualKey.PageDown: District(1); break;
            case VirtualKey.Left: Visit(-1); break;
            case VirtualKey.Right: Visit(1); break;
            case VirtualKey.H:
                if (!e.KeyStatus.WasKeyDown) ShowIslandControls(controlsHidden);
                break;
            case VirtualKey.Add or (VirtualKey)187: Zoom(1.25, Center); break;
            case VirtualKey.Subtract or (VirtualKey)189: Zoom(0.8, Center); break;
            case VirtualKey.Space when latest is { Active: true }:
                e.Handled = true;
                if (!e.KeyStatus.WasKeyDown) await GuardAsync(StartOrPause);
                return;
            case VirtualKey.E:
                e.Handled = true;
                if (!e.KeyStatus.WasKeyDown) await GuardAsync(() => Change("power", eco.IsChecked != true));
                return;
            default: return;
        }
        e.Handled = true;
    }

    private void PressIsland(object sender, PointerRoutedEventArgs e)
    {
        var point = e.GetCurrentPoint(port);
        if (pointer != null || !point.Properties.IsLeftButtonPressed || !port.CapturePointer(e.Pointer)) return;
        pointer = e.Pointer.PointerId;
        down = point.Position;
        startPanX = panX;
        startPanY = panY;
        dragged = false;
        island.Focus(FocusState.Pointer);
        e.Handled = true;
    }

    private void MoveOnIsland(object sender, PointerRoutedEventArgs e)
    {
        var point = e.GetCurrentPoint(port).Position;
        if (pointer == e.Pointer.PointerId)
        {
            double dx = point.X - down.X, dy = point.Y - down.Y;
            dragged |= dx * dx + dy * dy > 9;
            if (dragged)
            {
                hover = null;
                Pan(startPanX + dx / Scale, startPanY + dy / Scale);
            }
        }
        else if (pointer == null)
        {
            hover = point;
            Inspect();
        }
    }

    private void ReleaseIsland(object sender, PointerRoutedEventArgs e)
    {
        if (pointer != e.Pointer.PointerId) return;
        pointer = null;
        port.ReleasePointerCapture(e.Pointer);
        if (!dragged)
        {
            var hit = Pick(e.GetCurrentPoint(port).Position);
            pinned = hit?.Exe == pinned ? null : hit?.Exe;
            hover = null;
            Inspect();
        }
    }

    private Resident? Pick(Point p)
    {
        if (shown == null || latest == null || p.X < 0 || p.Y < 0 || p.X >= port.ActualWidth || p.Y >= port.ActualHeight) return null;
        double x = p.X * shown.Width / port.ActualWidth, y = p.Y * shown.Height / port.ActualHeight;
        // Reverse painter's order, including non-residential occluders.
        for (int i = shown.Hits.Length - 1; i >= 0; i--)
        {
            var hit = shown.Hits[i];
            bool beacon = hit.Beacon is { } light && Math.Pow(light[0] - x, 2) + Math.Pow(light[1] - y, 2) < 81;
            bool inside = true;
            for (int j = 0; j < hit.Hull.Length; j++)
            {
                var a = hit.Hull[j];
                var b = hit.Hull[(j + 1) % hit.Hull.Length];
                if ((b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]) >= -0.01) continue;
                inside = false;
                break;
            }
            if (beacon || inside) return latest.Residents.FirstOrDefault(r => r.Lot == hit.Lot);
        }
        return null;
    }

    private void Inspect()
    {
        var app = (hover is { } p ? Pick(p) : null) ?? latest?.Residents.FirstOrDefault(a => a.Exe == pinned);
        if (app == null || shown == null || shown.Hits.FirstOrDefault(h => h.Lot == app.Lot) is not { } target)
        {
            overlay.Visibility = Visibility.Collapsed;
            return;
        }
        Point Project(double[] xy) => new(xy[0] * port.ActualWidth / shown.Width, xy[1] * port.ActualHeight / shown.Height);
        var points = new PointCollection();
        foreach (var xy in target.Hull) points.Add(Project(xy));
        outline.Points = points;
        var rgb = target.Accent;
        SolidColorBrush Tint(byte a) => new(Windows.UI.Color.FromArgb(a, (byte)rgb[0], (byte)rgb[1], (byte)rgb[2]));
        tip.BorderBrush = outline.Stroke = Tint(255);
        outline.Fill = Tint(54);
        tipName.Text = (app.Exe == pinned ? "Pinned · " : "") + app.Name;
        tipUsage.Text = Usage(app);
        tipCount.Text = app.Progress < 1 ? $"Building · {app.Progress:P0}" : Details(app);
        var anchor = Project(target.Beacon ?? target.Hull[0]);
        Canvas.SetLeft(tip, Math.Clamp(anchor.X - tip.Width / 2, 6, Math.Max(6, port.ActualWidth - tip.Width - 6)));
        Canvas.SetTop(tip, Math.Clamp(anchor.Y > 112 ? anchor.Y - 103 : anchor.Y + 11, 6, Math.Max(6, port.ActualHeight - 100)));
        overlay.Visibility = Visibility.Visible;
    }
}
