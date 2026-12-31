use anyhow::{Context, Result, ensure};
use emath::{Pos2, pos2};
use rusty_habitat_engine::{
    metrics::Feed,
    model::{Building, LOTS, Motion},
    scene::{Camera, Hit, Raster},
};
use std::{
    io,
    ptr::{null, null_mut},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, w},
};

#[derive(Default)]
struct State {
    stop: AtomicBool,
    ready: AtomicBool,
    district: AtomicUsize,
}

pub(super) struct Wallpaper {
    state: Arc<State>,
    worker: Option<JoinHandle<Result<()>>>,
}

impl Wallpaper {
    pub fn start(feed: Arc<Feed>, district: usize, window: isize, pid: u32) -> Result<Self> {
        ensure!(
            window != 0
                && pid != 0
                && unsafe { GetForegroundWindow() } as isize == window
                && owner(window as HWND) == pid,
            "Bring Habitat to the foreground and review the wallpaper request again."
        );
        let state = Arc::new(State::default());
        state.district.store(district, Relaxed);
        let control = state.clone();
        let worker = thread::Builder::new()
            .name("Habitat desktop view".into())
            .spawn(move || {
                let result = render(&feed, &control);
                feed.wallpaper_visible.store(false, Relaxed);
                result
            })?;
        Ok(Self {
            state,
            worker: Some(worker),
        })
    }

    pub fn status(&self) -> &'static str {
        if self.state.stop.load(Relaxed) {
            "stopping"
        } else if self.state.ready.load(Relaxed) {
            "attached"
        } else {
            "connecting"
        }
    }

    pub fn district(&self) -> usize {
        self.state.district.load(Relaxed)
    }

    pub fn detach(&self) {
        self.state.stop.store(true, Relaxed);
        if let Some(worker) = &self.worker {
            worker.thread().unpark();
        }
    }

    pub fn outcome(&mut self) -> Option<Result<()>> {
        if !self.worker.as_ref()?.is_finished() {
            return None;
        }
        Some(
            self.worker
                .take()?
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("The desktop view stopped unexpectedly."))),
        )
    }
}

impl Drop for Wallpaper {
    fn drop(&mut self) {
        self.detach();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn owner(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    pid
}

struct Desktop {
    parent: HWND,
    icons: HWND,
    host: HWND,
    shell: u32,
}

impl Desktop {
    fn connect(state: &State) -> Result<Self> {
        unsafe {
            ensure!(
                !SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).is_null(),
                "Cannot determine physical coordinates for the desktop view."
            );
            let shell = owner(GetShellWindow());
            let progman = FindWindowW(w!("Progman"), null());
            ensure!(
                shell != 0 && owner(progman) == shell,
                "Explorer is unavailable."
            );
            if let Some(layer) = Self::find(progman, shell) {
                return Ok(layer);
            }
            // Request Explorer's transient WorkerW layer, not a wallpaper setting.
            // Only our own child window is ever shown, positioned or destroyed.
            for flag in [0, 1] {
                ensure!(!state.stop.load(Relaxed), "Desktop view cancelled.");
                ensure!(
                    SendMessageTimeoutW(
                        progman,
                        0x052c,
                        0x0d,
                        flag,
                        SMTO_ABORTIFHUNG | SMTO_BLOCK,
                        650,
                        null_mut()
                    ) != 0,
                    "Explorer did not respond to the desktop layer request."
                );
            }
            Self::find(progman, shell).context(
                "Explorer has no compatible layer behind the icons. Keep using the window view.",
            )
        }
    }

    fn find(progman: HWND, shell: u32) -> Option<Self> {
        unsafe {
            let mut host = progman;
            for _ in 0..64 {
                let icons = FindWindowExW(host, null_mut(), w!("SHELLDLL_DefView"), null());
                if owner(icons) == shell && owner(host) == shell {
                    // On Windows 11's raised desktop the view sits between the icon
                    // layer and WorkerW. Older desktops use the following WorkerW.
                    if host == progman
                        && GetWindowLongPtrW(host, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP
                            != 0
                    {
                        let below = FindWindowExW(host, icons, w!("WorkerW"), null());
                        return (owner(below) == shell).then_some(Self {
                            parent: host,
                            host,
                            icons,
                            shell,
                        });
                    }
                    let parent = FindWindowExW(null_mut(), host, w!("WorkerW"), null());
                    if owner(parent) == shell
                        && IsWindowVisible(parent) != 0
                        && FindWindowExW(parent, null_mut(), w!("SHELLDLL_DefView"), null())
                            .is_null()
                    {
                        return Some(Self {
                            parent,
                            host,
                            icons,
                            shell,
                        });
                    }
                }
                let after = if host == progman { null_mut() } else { host };
                host = FindWindowExW(null_mut(), after, w!("WorkerW"), null());
                if host.is_null() {
                    break;
                }
            }
        }
        None
    }

    fn intact(&self, child: HWND) -> bool {
        unsafe {
            owner(self.parent) == self.shell
                && owner(self.icons) == self.shell
                && GetParent(self.icons) == self.host
                && owner(child) == std::process::id()
                && GetParent(child) == self.parent
        }
    }

    fn desktop_at(&self, point: POINT) -> bool {
        let root = unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) };
        root == self.host || root == self.parent
    }

    fn exposed(&self, bounds: Display) -> bool {
        [0.07, 0.5, 0.93].into_iter().any(|x| {
            [0.07, 0.5, 0.88].into_iter().any(|y| {
                self.desktop_at(POINT {
                    x: (bounds.w as f32 * x) as i32,
                    y: (bounds.h as f32 * y) as i32,
                })
            })
        })
    }

    fn pointer(&self, bounds: Display) -> (Option<Pos2>, bool) {
        let mut p = POINT::default();
        unsafe {
            if GetCursorPos(&mut p) == 0
                || !(0..bounds.w).contains(&p.x)
                || !(0..bounds.h).contains(&p.y)
                || !self.desktop_at(p)
            {
                return (None, false);
            }
            let primary = if GetSystemMetrics(SM_SWAPBUTTON) == 0 {
                VK_LBUTTON
            } else {
                VK_RBUTTON
            };
            (
                Some(pos2(p.x as f32, p.y as f32)),
                GetAsyncKeyState(i32::from(primary)) < 0,
            )
        }
    }
}

#[derive(Default)]
struct Click {
    armed: bool,
    start: Option<Pos2>,
}

impl Click {
    fn update(&mut self, cursor: Option<Pos2>, down: bool, threshold: f32) -> bool {
        let Some(point) = cursor else {
            *self = Self::default();
            return false;
        };
        if self
            .start
            .is_some_and(|start| start.distance(point) > threshold)
        {
            self.start = None;
        }
        if down {
            if self.armed {
                self.start = Some(point);
            }
            self.armed = false;
            false
        } else {
            self.armed = true;
            self.start.take().is_some()
        }
    }
}

#[derive(Copy, Clone, PartialEq)]
struct Display {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Display {
    fn primary(parent: HWND) -> Result<Self> {
        let mut bounds = RECT::default();
        let mut origin = POINT::default();
        unsafe {
            let w = GetSystemMetrics(SM_CXSCREEN);
            let h = GetSystemMetrics(SM_CYSCREEN);
            ensure!(
                GetClientRect(parent, &mut bounds) != 0
                    && ScreenToClient(parent, &mut origin) != 0
                    && w > 0
                    && h > 0
                    && origin.x >= 0
                    && origin.y >= 0
                    && origin.x.saturating_add(w) <= bounds.right
                    && origin.y.saturating_add(h) <= bounds.bottom,
                "The Explorer layer does not cover the primary display."
            );
            Ok(Self {
                x: origin.x,
                y: origin.y,
                w,
                h,
            })
        }
    }

    fn camera(self, district: usize) -> Camera {
        let (w, h) = (self.w as f32, self.h as f32);
        let scale = (1360. / w)
            .min(1024. / h)
            .min((880_000. / (w * h)).sqrt())
            .min(1.);
        Camera {
            width: (w * scale).max(1.) as usize,
            height: (h * scale).max(1.) as usize,
            zoom: 1.,
            pan: [0., 0.],
            district,
        }
    }
}

const CLASS: PCWSTR = w!("RustyHabitat.PreviewDesktop");

unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_ERASEBKGND => 1,
        _ => unsafe { DefWindowProcW(window, message, w, l) },
    }
}

struct Surface {
    instance: HINSTANCE,
    window: HWND,
    display: Display,
    buffer: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
}

impl Surface {
    fn open(desktop: &Desktop, display: Display, camera: Camera) -> Result<Self> {
        unsafe {
            let instance = GetModuleHandleW(null());
            let class = WNDCLASSW {
                hInstance: instance,
                lpfnWndProc: Some(procedure),
                lpszClassName: CLASS,
                ..Default::default()
            };
            ensure!(
                RegisterClassW(&class) != 0,
                "Cannot register the desktop view."
            );
            let mut view = Self {
                instance,
                display,
                window: null_mut(),
                buffer: null_mut(),
                bitmap: null_mut(),
                previous: null_mut(),
            };
            let raised = desktop.parent == desktop.host;
            let styles =
                WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | if raised { WS_EX_LAYERED } else { 0 };
            view.window = CreateWindowExW(
                styles,
                CLASS,
                w!("Habitat"),
                WS_CHILD | WS_CLIPSIBLINGS,
                display.x,
                display.y,
                display.w,
                display.h,
                desktop.parent,
                null_mut(),
                instance,
                null(),
            );
            ensure!(
                !view.window.is_null(),
                "Cannot create the desktop view: {}",
                io::Error::last_os_error()
            );
            if raised {
                ensure!(
                    SetLayeredWindowAttributes(view.window, 0, 255, LWA_ALPHA) != 0,
                    "Layered desktop rendering is unavailable."
                );
            }
            let target = GetDC(view.window);
            ensure!(!target.is_null(), "Cannot access the desktop view.");
            view.buffer = CreateCompatibleDC(target);
            view.bitmap = CreateCompatibleBitmap(target, camera.width as i32, camera.height as i32);
            ReleaseDC(view.window, target);
            ensure!(
                !view.buffer.is_null() && !view.bitmap.is_null(),
                "Cannot allocate the desktop scene."
            );
            view.previous = SelectObject(view.buffer, view.bitmap);
            ensure!(
                !view.previous.is_null(),
                "Cannot prepare the desktop scene."
            );
            SelectObject(view.buffer, GetStockObject(DEFAULT_GUI_FONT));
            SelectObject(view.buffer, GetStockObject(DC_PEN));
            SetBkMode(view.buffer, TRANSPARENT as i32);
            Ok(view)
        }
    }

    fn reveal(&self, desktop: &Desktop) -> Result<()> {
        let Display { x, y, w, h } = self.display;
        let after = if desktop.host == desktop.parent {
            desktop.icons
        } else {
            HWND_TOP
        };
        ensure!(
            desktop.intact(self.window)
                && unsafe {
                    SetWindowPos(
                        self.window,
                        after,
                        x,
                        y,
                        w,
                        h,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    )
                } != 0,
            "Cannot display the wallpaper behind the icons."
        );
        Ok(())
    }

    fn paint(
        &self,
        camera: Camera,
        frame: &Raster,
        tower: Option<(&Hit, &Building, bool)>,
        when: Instant,
    ) -> Result<()> {
        let (w, h) = (camera.width as i32, camera.height as i32);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biPlanes: 1,
                biBitCount: 32,
                biWidth: w,
                biHeight: -h,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            ensure!(
                SetDIBitsToDevice(
                    self.buffer,
                    0,
                    0,
                    w as u32,
                    h as u32,
                    0,
                    0,
                    0,
                    h as u32,
                    frame.pixels.as_ptr().cast(),
                    &info,
                    DIB_RGB_COLORS
                ) != 0,
                "Cannot draw the island on this display."
            );
            if let Some((hit, building, pinned)) = tower {
                self.inspect(camera, hit, building, pinned, when);
            }
        }
        Ok(())
    }

    fn present(&self, camera: Camera) -> Result<()> {
        unsafe {
            let target = GetDC(self.window);
            ensure!(!target.is_null(), "Cannot access the desktop view.");
            SetStretchBltMode(target, COLORONCOLOR);
            // The source is our in-memory city, never a desktop screenshot.
            let drawn = StretchBlt(
                target,
                0,
                0,
                self.display.w,
                self.display.h,
                self.buffer,
                0,
                0,
                camera.width as i32,
                camera.height as i32,
                SRCCOPY,
            );
            ReleaseDC(self.window, target);
            ensure!(drawn != 0, "The desktop view was lost.");
        }
        Ok(())
    }

    fn inspect(&self, camera: Camera, hit: &Hit, b: &Building, pinned: bool, when: Instant) {
        let dc = self.buffer;
        let accent = u32::from_le_bytes([hit.accent.r(), hit.accent.g(), hit.accent.b(), 0]);
        let anchor = hit.beacon.unwrap_or(hit.hull[0]);
        let x = (anchor.x as i32 - 122).clamp(6, (camera.width as i32 - 250).max(6));
        let y = (anchor.y as i32 + if anchor.y > 96. { -82 } else { 12 })
            .clamp(6, (camera.height as i32 - 74).max(6));
        let panel = RECT {
            left: x,
            top: y,
            right: x + 244,
            bottom: y + 68,
        };
        let app = &b.app;
        let title = if pinned {
            format!("Pinned · {}", app.name())
        } else {
            app.name().to_owned()
        };
        let cpu = app
            .cpu
            .map_or_else(|| "—".into(), |v| format!("{:.1}%", v * 100.));
        let memory = app.memory.map_or_else(
            || "—".into(),
            |v| format!("{:.1} MiB", v as f64 / 1_048_576.),
        );
        let detail = if b.progress(when) < 1. {
            format!("Building · {:.0}%", b.progress(when) * 100.)
        } else {
            format!(
                "{} windows · {}{}",
                app.windows,
                app.process_count(),
                if app.partial { " · Partial" } else { "" }
            )
        };
        unsafe {
            SetDCPenColor(dc, 0x00ff_ffff);
            let points: [POINT; 7] = std::array::from_fn(|i| {
                let p = hit.hull[i % 6];
                POINT {
                    x: p.x as i32,
                    y: p.y as i32,
                }
            });
            Polyline(dc, points.as_ptr(), points.len() as i32);
            let brush = GetStockObject(DC_BRUSH);
            SetDCBrushColor(dc, 0x0032_1b0e);
            FillRect(dc, &panel, brush);
            SetDCBrushColor(dc, accent);
            FrameRect(dc, &panel, brush);
            for (line, text) in [title, format!("CPU {cpu} · {memory}"), detail]
                .iter()
                .enumerate()
            {
                let mut wide: Vec<u16> = text.encode_utf16().collect();
                let top = y + 6 + line as i32 * 19;
                let mut rect = RECT {
                    left: x + 10,
                    top,
                    right: x + 234,
                    bottom: top + 18,
                };
                SetTextColor(dc, if line == 0 { 0x00ff_ffff } else { 0x00e8_d1c3 });
                DrawTextW(
                    dc,
                    wide.as_mut_ptr(),
                    wide.len() as i32,
                    &mut rect,
                    DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX | DT_VCENTER,
                );
            }
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            if !self.previous.is_null() {
                SelectObject(self.buffer, self.previous);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            if !self.buffer.is_null() {
                DeleteDC(self.buffer);
            }
            if !self.window.is_null() && owner(self.window) == std::process::id() {
                DestroyWindow(self.window);
            }
            UnregisterClassW(CLASS, self.instance);
        }
    }
}

fn dispatch() -> Result<bool> {
    let mut redraw = false;
    let mut msg = MSG::default();
    for _ in 0..64 {
        unsafe {
            if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) == 0 {
                break;
            }
            ensure!(msg.message != WM_QUIT, "The desktop view was closed.");
            redraw |= msg.message == WM_PAINT;
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(redraw)
}

fn render(feed: &Feed, state: &State) -> Result<()> {
    let desktop = Desktop::connect(state)?;
    if state.stop.load(Relaxed) {
        return Ok(());
    }
    let display = Display::primary(desktop.parent)?;
    let mut camera = display.camera(state.district.load(Relaxed));
    let surface = Surface::open(&desktop, display, camera)?;
    let threshold = 5. * unsafe { GetDpiForWindow(surface.window) }.max(96) as f32 / 96.;
    let mut click = Click::default();
    let mut visible = false;
    let mut check = Instant::now();
    let mut motion = Motion::default();
    let mut when = check;
    let mut frame: Option<Raster> = None;
    let mut settings = feed.settings();
    let mut pinned: Option<String> = None;
    let mut shown = None;
    while !state.stop.load(Relaxed) {
        let mut redraw = dispatch()?;
        let now = Instant::now();
        if now >= check {
            ensure!(
                desktop.intact(surface.window) && Display::primary(desktop.parent)? == display,
                "The Explorer layer or display configuration changed. Start the wallpaper again to reconnect."
            );
            let exposed = desktop.exposed(display);
            feed.wallpaper_visible.store(exposed, Relaxed);
            redraw |= exposed && !visible;
            visible = exposed;
            check = now + Duration::from_millis(650);
        }
        if !visible && state.ready.load(Relaxed) {
            click = Click::default();
            thread::park_timeout(Duration::from_millis(250));
            continue;
        }
        let current = feed.settings();
        let city = feed.latest();
        let elapsed = now.saturating_duration_since(when);
        redraw |= frame.is_none()
            || settings != current
            || (!current.paused && elapsed >= current.interval(city.signals, true, true));
        settings = current;
        let mut selected = pinned.as_deref().and_then(|exe| city.find(exe));
        if let Some(index) = selected {
            camera.district = index / LOTS;
        } else {
            pinned = None;
        }
        if redraw {
            if settings.paused {
                motion.advance(city.signals, settings.light, 0.);
                motion.daylight = settings.light.level(city.signals.battery);
            } else {
                motion.advance(city.signals, settings.light, elapsed.as_secs_f32());
                when = now;
            }
            let next = camera.raster(&city, &motion, when)?;
            camera.district = next.district;
            state.district.store(next.district, Relaxed);
            frame = Some(next);
        }
        let image = frame
            .as_ref()
            .context("Cannot prepare the wallpaper frame.")?;
        let (cursor, down) = desktop.pointer(display);
        let hover = cursor.and_then(|p| {
            image.pick(pos2(
                p.x * camera.width as f32 / display.w as f32,
                p.y * camera.height as f32 / display.h as f32,
            ))
        });
        if click.update(cursor, down, threshold) {
            selected = hover.filter(|&i| selected != Some(i));
            pinned = selected
                .and_then(|i| city.lookup(i))
                .map(|b| b.app.exe.clone());
        }
        let focus = hover.or(selected).map(|i| (i, selected == Some(i)));
        if redraw || focus != shown {
            let tower = focus.and_then(|(index, pin)| {
                let hit = image.hits.iter().find(|h| h.lot == Some(index))?;
                Some((hit, city.lookup(index)?, pin))
            });
            if state.stop.load(Relaxed) {
                break;
            }
            surface.paint(camera, image, tower, when)?;
            if !state.ready.load(Relaxed) {
                if state.stop.load(Relaxed) {
                    break;
                }
                surface.reveal(&desktop)?;
            }
            ensure!(
                desktop.intact(surface.window),
                "The Explorer layer changed. Reconnect from Wallpaper."
            );
            surface.present(camera)?;
            state.ready.store(true, Relaxed);
            shown = focus;
        }
        thread::park_timeout(Duration::from_millis(if settings.saving(city.signals) {
            33
        } else {
            20
        }));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_complete_desktop_click_can_toggle_a_pin() {
        let mut click = Click::default();
        let point = Some(pos2(130., 212.));
        assert!(!click.update(point, true, 5.));
        assert!(!click.update(point, false, 5.));
        click.update(point, true, 5.);
        assert!(click.update(point, false, 5.));
        click.update(point, true, 5.);
        click.update(Some(pos2(143., 212.)), true, 5.);
        assert!(!click.update(point, false, 5.));
        click.update(point, true, 5.);
        click.update(None, true, 5.);
        assert!(!click.update(point, false, 5.));
    }

    #[test]
    fn large_primary_displays_keep_the_scene_bounded_and_proportional() {
        for (w, h) in [(7680, 4320), (1440, 2560), (3440, 1440), (800, 600)] {
            let camera = Display { w, h, x: 0, y: 0 }.camera(3);
            assert!(camera.width * camera.height <= 880_000);
            assert!(
                (camera.width as f32 / camera.height as f32 - w as f32 / h as f32).abs() < 0.01
            );
        }
    }
}
