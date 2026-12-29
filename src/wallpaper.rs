use crate::{
    metrics::Feed,
    scene::{Input, Scene},
};
use pulse_ui::{
    eframe::{egui_glow, glow},
    egui::{Context, LayerId, Pos2, RawInput, Rect, ViewportId, pos2, vec2},
};
use std::{
    ffi::{CString, c_void},
    io,
    ptr::{null, null_mut},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Gdi::*, OpenGL::*},
        System::LibraryLoader::{GetModuleHandleW, GetProcAddress},
        UI::{HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, w},
};

type Outcome = Result<(), String>;

#[derive(Default)]
struct State {
    stop: AtomicBool,
    ready: AtomicBool,
}

pub struct Wallpaper {
    state: Arc<State>,
    thread: Option<JoinHandle<Outcome>>,
}

impl Wallpaper {
    pub fn start(feed: Arc<Feed>, district: usize, ctx: Context) -> io::Result<Self> {
        let state = Arc::new(State::default());
        let worker = state.clone();
        let handle = thread::Builder::new()
            .name("Habitat desktop".into())
            .spawn(move || {
                let outcome = run(&feed, district, &worker, &ctx);
                feed.wallpaper_visible.store(false, Ordering::Relaxed);
                ctx.request_repaint();
                outcome
            })?;
        Ok(Self {
            state,
            thread: Some(handle),
        })
    }

    pub fn ready(&self) -> bool {
        self.state.ready.load(Ordering::Relaxed)
    }

    pub fn stopping(&self) -> bool {
        self.state.stop.load(Ordering::Relaxed)
    }

    pub fn detach(&self) {
        self.state.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = &self.thread {
            worker.thread().unpark();
        }
    }

    pub fn take_result(&mut self) -> Option<Outcome> {
        if !self.thread.as_ref()?.is_finished() {
            return None;
        }
        Some(
            self.thread
                .take()?
                .join()
                .unwrap_or_else(|_| Err("The desktop renderer stopped unexpectedly.".into())),
        )
    }
}

impl Drop for Wallpaper {
    fn drop(&mut self) {
        self.detach();
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

fn owner(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid
}

struct Desktop {
    parent: HWND,
    icon_host: HWND,
    icons: HWND,
    explorer: u32,
}

impl Desktop {
    fn attach_point() -> Result<Self, String> {
        unsafe {
            let progman = FindWindowW(w!("Progman"), null());
            let explorer = owner(GetShellWindow());
            if explorer == 0 || owner(progman) != explorer {
                return Err("The Explorer desktop is not available.".into());
            }
            if let Some(layer) = Self::find(progman, explorer) {
                return Ok(layer);
            }
            // Explorer's transient WorkerW request. This is not a wallpaper-setting
            // API. Never hide, move, restyle or destroy one of Explorer's windows.
            for flag in [0, 1] {
                if SendMessageTimeoutW(
                    progman,
                    0x052c,
                    0x0d,
                    flag,
                    SMTO_ABORTIFHUNG | SMTO_BLOCK,
                    650,
                    null_mut(),
                ) == 0
                {
                    return Err("Explorer did not respond to the desktop layer request.".into());
                }
            }
            Self::find(progman, explorer).ok_or_else(|| "No compatible layer behind the desktop icons. Keep using the window view on this desktop.".into())
        }
    }

    fn find(progman: HWND, explorer: u32) -> Option<Self> {
        unsafe {
            let mut root = progman;
            for _ in 0..64 {
                let icons = FindWindowExW(root, null_mut(), w!("SHELLDLL_DefView"), null());
                if !icons.is_null() && owner(icons) == explorer && owner(root) == explorer {
                    // Raised desktop (Windows 11): the icon view and WorkerW are
                    // siblings under Progman. Our layered child sits between them.
                    if root == progman
                        && GetWindowLongPtrW(root, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP
                            != 0
                    {
                        let below = FindWindowExW(root, icons, w!("WorkerW"), null());
                        return (owner(below) == explorer).then_some(Self {
                            parent: root,
                            icon_host: root,
                            icons,
                            explorer,
                        });
                    }
                    // Classic desktop: the WorkerW following the icon host is a
                    // separate top-level window. Reject any host with its own icons.
                    let parent = FindWindowExW(null_mut(), root, w!("WorkerW"), null());
                    if owner(parent) == explorer
                        && IsWindowVisible(parent) != 0
                        && FindWindowExW(parent, null_mut(), w!("SHELLDLL_DefView"), null())
                            .is_null()
                    {
                        return Some(Self {
                            parent,
                            icon_host: root,
                            icons,
                            explorer,
                        });
                    }
                }
                let after = if root == progman { null_mut() } else { root };
                root = FindWindowExW(null_mut(), after, w!("WorkerW"), null());
                if root.is_null() {
                    break;
                }
            }
        }
        None
    }

    fn raised(&self) -> bool {
        self.parent == self.icon_host
    }

    fn intact(&self, child: HWND) -> bool {
        unsafe {
            owner(self.parent) == self.explorer
                && owner(self.icons) == self.explorer
                && GetParent(self.icons) == self.icon_host
                && owner(child) == std::process::id()
                && GetParent(child) == self.parent
        }
    }

    fn desktop_at(&self, point: POINT) -> bool {
        let root = unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) };
        root == self.icon_host || root == self.parent
    }

    fn exposed(&self, size: Size) -> bool {
        [0.07, 0.5, 0.93].into_iter().any(|x| {
            [0.07, 0.5, 0.88].into_iter().any(|y| {
                self.desktop_at(POINT {
                    x: (size.w as f32 * x) as i32,
                    y: (size.h as f32 * y) as i32,
                })
            })
        })
    }

    fn pointer(&self, size: Size, dpi: f32) -> (Option<Pos2>, bool) {
        let mut p = POINT::default();
        unsafe {
            if GetCursorPos(&mut p) == 0
                || p.x < 0
                || p.y < 0
                || p.x >= size.w
                || p.y >= size.h
                || !self.desktop_at(p)
            {
                return (None, false);
            }
            // Passive observation only over the desktop. Never hook, capture,
            // suppress, or forward mouse input to Explorer.
            let button = if GetSystemMetrics(SM_SWAPBUTTON) == 0 {
                VK_LBUTTON
            } else {
                VK_RBUTTON
            };
            (
                Some(pos2(p.x as f32 / dpi, p.y as f32 / dpi)),
                GetAsyncKeyState(i32::from(button)) < 0,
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
    fn update(&mut self, point: Option<Pos2>, down: bool) -> bool {
        let Some(p) = point else {
            *self = Self::default();
            return false;
        };
        if self.start.is_some_and(|from| from.distance(p) > 5.) {
            self.start = None;
        }
        if down {
            if self.armed {
                self.start = Some(p);
            }
            self.armed = false;
            false
        } else {
            self.armed = true;
            self.start.take().is_some()
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Size {
    w: i32,
    h: i32,
    x: i32,
    y: i32,
}

impl Size {
    fn primary(parent: HWND) -> Result<Self, String> {
        unsafe {
            let mut bounds = RECT::default();
            let mut origin = POINT::default();
            let w = GetSystemMetrics(SM_CXSCREEN);
            let h = GetSystemMetrics(SM_CYSCREEN);
            if GetClientRect(parent, &mut bounds) == 0
                || ScreenToClient(parent, &mut origin) == 0
                || w < 1
                || h < 1
                || origin.x < 0
                || origin.y < 0
                || origin.x.saturating_add(w) > bounds.right
                || origin.y.saturating_add(h) > bounds.bottom
            {
                return Err("The desktop host does not cover the primary display.".into());
            }
            Ok(Self {
                w,
                h,
                x: origin.x,
                y: origin.y,
            })
        }
    }
}

const CLASS: PCWSTR = w!("RustyHabitat.LiveDesktop");

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_ERASEBKGND => 1,
        _ => unsafe { DefWindowProcW(hwnd, message, w, l) },
    }
}

fn failure(action: &str) -> String {
    format!("{action}: {}", io::Error::last_os_error())
}

struct Surface {
    window: HWND,
    dc: HDC,
    rc: HGLRC,
    instance: HINSTANCE,
    size: Size,
    dpi: f32,
}

impl Surface {
    fn open(desktop: &Desktop) -> Result<Self, String> {
        let size = Size::primary(desktop.parent)?;
        unsafe {
            let instance = GetModuleHandleW(null());
            let class = WNDCLASSW {
                style: if desktop.raised() { 0 } else { CS_OWNDC },
                lpszClassName: CLASS,
                hInstance: instance,
                lpfnWndProc: Some(procedure),
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(failure("Cannot register the desktop view"));
            }
            let mut surface = Self {
                window: null_mut(),
                dc: null_mut(),
                rc: null_mut(),
                instance,
                size,
                dpi: 1.,
            };
            let layered = if desktop.raised() { WS_EX_LAYERED } else { 0 };
            surface.window = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | layered,
                CLASS,
                w!("Habitat"),
                WS_CHILD | WS_CLIPSIBLINGS,
                size.x,
                size.y,
                size.w,
                size.h,
                desktop.parent,
                null_mut(),
                instance,
                null(),
            );
            if surface.window.is_null() {
                return Err(failure("Cannot create the desktop view"));
            }
            if desktop.raised()
                && SetLayeredWindowAttributes(surface.window, 0, 255, LWA_ALPHA) == 0
            {
                return Err(failure("Layered desktop rendering is unavailable"));
            }
            surface.dpi = GetDpiForWindow(surface.window).max(96) as f32 / 96.;
            surface.dc = GetDC(surface.window);
            if surface.dc.is_null() {
                return Err(failure("Cannot access the desktop drawing surface"));
            }
            let format = PIXELFORMATDESCRIPTOR {
                nSize: size_of::<PIXELFORMATDESCRIPTOR>() as u16,
                nVersion: 1,
                dwFlags: PFD_SUPPORT_OPENGL | PFD_DRAW_TO_WINDOW | PFD_DOUBLEBUFFER,
                iPixelType: PFD_TYPE_RGBA,
                cColorBits: 32,
                cAlphaBits: 8,
                ..Default::default()
            };
            let id = ChoosePixelFormat(surface.dc, &format);
            if id == 0 || SetPixelFormat(surface.dc, id, &format) == 0 {
                return Err(failure("Cannot set up the desktop pixel format"));
            }
            surface.rc = wglCreateContext(surface.dc);
            if surface.rc.is_null() || wglMakeCurrent(surface.dc, surface.rc) == 0 {
                return Err(failure("Cannot create a second OpenGL context"));
            }
            Ok(surface)
        }
    }

    fn painter(&self) -> Result<egui_glow::Painter, String> {
        let graphics = unsafe {
            let module = GetModuleHandleW(w!("opengl32.dll"));
            if module.is_null() {
                return Err(failure("Cannot load OpenGL"));
            }
            glow::Context::from_loader_function(|name| {
                let Ok(symbol) = CString::new(name) else {
                    return null();
                };
                let key = symbol.as_ptr().cast();
                wglGetProcAddress(key)
                    .filter(|p| !matches!(*p as usize, 0..=3 | usize::MAX))
                    .or_else(|| GetProcAddress(module, key))
                    .map_or(null(), |f| f as *const c_void)
            })
        };
        egui_glow::Painter::new(Arc::new(graphics), "", None, false)
            .map_err(|e| format!("The desktop GPU renderer is unavailable: {e}"))
    }

    fn reveal(&self, desktop: &Desktop) -> Outcome {
        let after = if desktop.raised() {
            desktop.icons
        } else {
            HWND_TOP
        };
        let Size { x, y, w, h } = self.size;
        if !desktop.intact(self.window)
            || unsafe {
                SetWindowPos(
                    self.window,
                    after,
                    x,
                    y,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )
            } == 0
        {
            return Err(failure("Cannot display the wallpaper behind the icons"));
        }
        Ok(())
    }

    fn draw(
        &self,
        ctx: &Context,
        painter: &mut egui_glow::Painter,
        scene: &mut Scene,
        feed: &Feed,
        input: Input,
    ) -> Outcome {
        let viewport = vec2(self.size.w as f32, self.size.h as f32) / self.dpi;
        let mut raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, viewport)),
            focused: false,
            ..Default::default()
        };
        raw.viewports
            .entry(ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(self.dpi);
        let city = feed.latest();
        let prefs = feed.settings();
        let output = ctx.run(raw, |ctx| {
            scene.paint(
                &ctx.layer_painter(LayerId::background()),
                &city,
                prefs,
                input,
            );
        });
        let primitives = ctx.tessellate(output.shapes, output.pixels_per_point);
        painter.paint_and_update_textures(
            [self.size.w as u32, self.size.h as u32],
            output.pixels_per_point,
            &primitives,
            &output.textures_delta,
        );
        if unsafe { SwapBuffers(self.dc) } == 0 {
            return Err(failure("The desktop graphics context was lost"));
        }
        Ok(())
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // These are all created and released on the wallpaper thread. The main
        // window never changes style, owner, taskbar presence or parent.
        unsafe {
            if !self.rc.is_null() {
                wglMakeCurrent(null_mut(), null_mut());
                wglDeleteContext(self.rc);
            }
            if !self.dc.is_null() {
                ReleaseDC(self.window, self.dc);
            }
            if !self.window.is_null() && owner(self.window) == std::process::id() {
                DestroyWindow(self.window);
            }
            UnregisterClassW(CLASS, self.instance);
        }
    }
}

fn dispatch() -> bool {
    let mut message = MSG::default();
    for _ in 0..64 {
        unsafe {
            if PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) == 0 {
                break;
            }
            if message.message == WM_QUIT {
                return false;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    true
}

fn run(feed: &Feed, district: usize, state: &State, controller: &Context) -> Outcome {
    let desktop = Desktop::attach_point()?;
    let surface = Surface::open(&desktop)?;
    let mut painter = surface.painter()?;
    let context = Context::default();
    pulse_ui::fonts(&context);
    let mut scene = Scene::default();
    scene.district = district;
    let mut click = Click::default();
    let mut visibility_check = Instant::now();
    let mut visible = false;
    let mut pointer = None;
    let mut last_settings = feed.settings();
    let mut redraw = true;
    let result = (|| {
        while !state.stop.load(Ordering::Relaxed) && dispatch() {
            if Instant::now() >= visibility_check {
                if !desktop.intact(surface.window) || Size::primary(desktop.parent)? != surface.size
                {
                    return Err("The desktop or display configuration changed. Start the wallpaper again to reconnect.".into());
                }
                let exposed = desktop.exposed(surface.size);
                feed.wallpaper_visible.store(exposed, Ordering::Relaxed);
                redraw |= exposed && !visible;
                visible = exposed;
                visibility_check = Instant::now() + Duration::from_millis(650);
            }
            if !visible && state.ready.load(Ordering::Relaxed) {
                click = Click::default();
                thread::park_timeout(Duration::from_millis(250));
                continue;
            }
            let (cursor, down) = desktop.pointer(surface.size, surface.dpi);
            let clicked = click.update(cursor, down);
            let settings = feed.settings();
            let signals = feed.latest().signals;
            let interval = settings.interval(signals, true, true);
            if redraw
                || clicked
                || settings != last_settings
                || (settings.paused && scene.hover(cursor) != scene.hover(pointer))
                || (!settings.paused && scene.remaining(interval).is_zero())
            {
                surface.draw(
                    &context,
                    &mut painter,
                    &mut scene,
                    feed,
                    Input {
                        cursor,
                        click: clicked,
                        interval,
                    },
                )?;
                pointer = cursor;
                last_settings = settings;
                redraw = false;
                if !state.ready.load(Ordering::Relaxed) {
                    if state.stop.load(Ordering::Relaxed) {
                        break;
                    }
                    surface.reveal(&desktop)?;
                    state.ready.store(true, Ordering::Relaxed);
                    controller.request_repaint();
                    redraw = true;
                }
            }
            let delay = if settings.saving(signals) { 33 } else { 20 };
            thread::park_timeout(Duration::from_millis(delay));
        }
        Ok(())
    })();
    painter.destroy();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passive_pointer_accepts_a_click_but_not_a_marquee_or_an_outside_press() {
        let mut input = Click::default();
        let p = Some(pos2(200., 310.));
        assert!(!input.update(p, true));
        assert!(!input.update(p, false));
        assert!(!input.update(p, true));
        assert!(input.update(p, false));
        assert!(!input.update(p, false));
        input.update(p, true);
        input.update(Some(pos2(200., 340.)), true);
        assert!(!input.update(p, false));
        input.update(p, true);
        input.update(None, false);
        assert!(!input.update(p, false));
    }
}
