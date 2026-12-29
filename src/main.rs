#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod metrics;
mod model;
mod scene;
mod wallpaper;

use metrics::Monitor;
use model::{City, LOTS, Light, Settings};
use pulse_ui::{Palette, Shell, eframe, egui::*};
use scene::{Camera, Input, Scene};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use wallpaper::Wallpaper;

fn main() {
    pulse_ui::run("Habitat", Habitat::new);
}

struct Habitat {
    shell: Shell,
    hwnd: isize,
    monitor: Option<Monitor>,
    scene: Scene,
    settings: Settings,
    page: usize,
    query: String,
    controls: bool,
    full_screen: bool,
    wallpaper: Option<Wallpaper>,
    confirm_wallpaper: bool,
    desktop_error: Option<String>,
}

impl Habitat {
    fn new(cc: &eframe::CreationContext<'_>, mut shell: Shell) -> Self {
        let hwnd = pulse_ui::native::window(cc);
        let monitor = Monitor::start(cc.egui_ctx.clone(), hwnd)
            .map_err(|e| shell.notice(format!("Cannot start the activity sampler: {e}")))
            .ok();
        Self {
            shell,
            hwnd,
            monitor,
            scene: Scene::default(),
            settings: Settings::default(),
            page: 0,
            query: String::new(),
            controls: true,
            full_screen: false,
            wallpaper: None,
            confirm_wallpaper: false,
            desktop_error: None,
        }
    }

    fn fullscreen(&mut self, ctx: &Context) {
        self.page = 0;
        self.full_screen = !self.full_screen;
        self.controls = !self.full_screen;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.full_screen));
        if self.full_screen {
            self.shell
                .notice("Esc to leave full screen   ·   H for controls");
        }
    }

    fn keys(&mut self, ctx: &Context, city: &City) {
        if self.confirm_wallpaper || Popup::is_any_open(ctx) {
            return;
        }
        let pressed = |key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        if pressed(Key::F11) {
            self.fullscreen(ctx);
        }
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(Key::F)) {
            self.page = 1;
        }
        if pressed(Key::Escape) {
            if self.page != 0 {
                self.page = 0;
            } else if self.full_screen {
                self.fullscreen(ctx);
            } else {
                self.scene.selected = None;
                self.controls = true;
            }
        }
        if self.page != 0 {
            return;
        }
        if pressed(Key::Space) {
            self.settings.paused = !self.settings.paused;
        }
        if pressed(Key::H) {
            self.controls = !self.controls;
        }
        if pressed(Key::E) {
            self.settings.eco = !self.settings.eco;
            self.shell.notice(if self.settings.eco {
                "Low power on"
            } else {
                "Automatic power mode"
            });
        }
        if pressed(Key::Home) {
            self.scene.camera = Camera::default();
        }
        for (key, next) in [(Key::ArrowLeft, false), (Key::ArrowRight, true)] {
            if pressed(key) {
                self.scene.cycle(city, next);
            }
        }
        for (key, next) in [(Key::PageUp, false), (Key::PageDown, true)] {
            if pressed(key) {
                self.scene.change_district(city, next);
            }
        }
        let rect = ctx.content_rect();
        if pressed(Key::Plus) || pressed(Key::Equals) {
            self.scene.camera.zoom(rect, rect.center(), 1.16);
        } else if pressed(Key::Minus) {
            self.scene.camera.zoom(rect, rect.center(), 1. / 1.16);
        }
    }

    fn city(&mut self, ctx: &Context, city: &City) {
        let background = !ctx.input(|i| i.focused);
        let interval = self.settings.interval(city.signals, false, background);
        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            let (rect, response) =
                ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
            let hover = response.hover_pos();
            if let Some(cursor) = hover {
                let factor =
                    ctx.input(|i| (i.smooth_scroll_delta.y * 0.0035).exp() * i.zoom_delta());
                if (factor - 1.).abs() > 0.0001 {
                    self.scene.camera.zoom(rect, cursor, factor);
                }
            }
            if response.dragged() {
                self.scene.camera.drag(rect, response.drag_delta());
                ctx.set_cursor_icon(CursorIcon::Grabbing);
            }
            let input = Input {
                cursor: hover.filter(|_| !response.dragged()),
                click: response.clicked(),
                interval,
            };
            if self
                .scene
                .paint(&ui.painter_at(rect), city, self.settings, input)
            {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            response.context_menu(|ui| {
                for (page, label) in [
                    (1, "Find a building     Ctrl+F"),
                    (2, "City key"),
                    (3, "Wallpaper…"),
                    (4, "Settings"),
                ] {
                    if ui.button(label).clicked() {
                        self.page = page;
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button("Fit island     Home").clicked() {
                    self.scene.camera = Camera::default();
                    ui.close();
                }
                if ui
                    .button(if self.settings.paused {
                        "Resume     Space"
                    } else {
                        "Pause     Space"
                    })
                    .clicked()
                {
                    self.settings.paused = !self.settings.paused;
                    ui.close();
                }
                if ui.button("Toggle controls     H").clicked() {
                    self.controls = !self.controls;
                    ui.close();
                }
                if ui.button("Toggle full screen     F11").clicked() {
                    self.fullscreen(ctx);
                    ui.close();
                }
            });
        });
        if self.controls {
            self.hud(ctx, city);
        }
        if !self.settings.paused {
            ctx.request_repaint_after(self.scene.remaining(interval));
        }
    }

    fn status(&self, city: &City) -> (&'static str, Color32) {
        let t = self.shell.t;
        if self.monitor.as_ref().is_none_or(Monitor::stopped) {
            ("Sampler stopped", t.danger)
        } else if self.settings.paused {
            ("Paused", t.warning)
        } else if city.updated.is_none() {
            ("Listening…", t.sub)
        } else if city.enumeration_failed {
            ("App list stale", t.danger)
        } else if self.settings.saving(city.signals) {
            ("Low power", t.warning)
        } else {
            ("Live", t.accent)
        }
    }

    fn hud(&mut self, ctx: &Context, city: &City) {
        let t = self.shell.t;
        let (status, color) = self.status(city);
        let narrow = ctx.content_rect().width() < 930.;
        let plate = |id: &str, align, offset, content: &mut dyn FnMut(&mut Ui)| {
            Area::new(Id::new(id))
                .anchor(align, offset)
                .movable(false)
                .show(ctx, |ui| {
                    Frame::new()
                        .fill(t.panel.gamma_multiply(0.92))
                        .stroke(Stroke::new(1_f32, t.line))
                        .corner_radius(16)
                        .inner_margin(Margin::symmetric(7, 5))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.x = 5.;
                            ui.horizontal(content);
                        });
                });
        };
        plate("Harbor", Align2::LEFT_TOP, vec2(18., 17.), &mut |ui| {
            if control(ui, "\u{e700}", "City key and settings").clicked() {
                self.page = 2;
            }
            ui.label(
                RichText::new("Habitat")
                    .font(pulse_ui::bold(20.))
                    .color(t.ink),
            );
            ui.add_space(6.);
            let (dot, _) = ui.allocate_exact_size(vec2(9., 9.), Sense::hover());
            ui.painter().circle_filled(dot.center(), 3.8, color);
            ui.label(RichText::new(status).font(pulse_ui::bold(13.)).color(color));
            ui.add_space(6.);
        });
        plate("Lookout", Align2::RIGHT_TOP, vec2(-18., 17.), &mut |ui| {
            if control(ui, "\u{e721}", "Find a building  (Ctrl+F)").clicked() {
                self.page = 1;
            }
            let pause = if self.settings.paused {
                ("\u{e768}", "Resume  (Space)")
            } else {
                ("\u{e769}", "Pause  (Space)")
            };
            if control(ui, pause.0, pause.1).clicked() {
                self.settings.paused = !self.settings.paused;
            }
            if control(ui, "\u{e713}", "Settings").clicked() {
                self.page = 4;
            }
            let wallpaper = if self.wallpaper.is_some() {
                "Wallpaper on"
            } else {
                "Wallpaper"
            };
            if ui
                .add(
                    Button::new(
                        RichText::new(wallpaper)
                            .font(pulse_ui::bold(14.))
                            .color(t.accent),
                    )
                    .frame(false),
                )
                .on_hover_text("Desktop wallpaper options")
                .clicked()
            {
                self.page = 3;
            }
            if control(
                ui,
                if self.full_screen {
                    "\u{e73f}"
                } else {
                    "\u{e740}"
                },
                "Full screen  (F11)",
            )
            .clicked()
            {
                self.fullscreen(ctx);
            }
        });
        plate(
            "Directory",
            Align2::LEFT_BOTTOM,
            vec2(18., -17.),
            &mut |ui| {
                if city.districts() > 1 {
                    if control(ui, "\u{e76b}", "Previous district  (Page Up)").clicked() {
                        self.scene.change_district(city, false);
                    }
                    ui.label(format!(
                        "District {} / {}",
                        self.scene.district + 1,
                        city.districts()
                    ));
                    if control(ui, "\u{e76c}", "Next district  (Page Down)").clicked() {
                        self.scene.change_district(city, true);
                    }
                } else {
                    let n = city.count();
                    let text = if n == 1 {
                        "1 app".to_owned()
                    } else {
                        format!("{n} apps")
                    };
                    if ui
                        .add(Button::new(text).frame(false))
                        .on_hover_text("Open the buildings directory")
                        .clicked()
                    {
                        self.page = 1;
                    }
                    if !narrow {
                        ui.label(pulse_ui::small(
                            t,
                            "·   Hover to inspect   ·   Click to pin",
                        ));
                        ui.add_space(6.);
                    }
                }
            },
        );
        plate(
            "City key",
            Align2::RIGHT_BOTTOM,
            vec2(-18., -17.),
            &mut |ui| {
                let s = city.signals;
                let text = format!(
                    "CPU  {}    ·    Net  {}    ·    Disk  {}",
                    cpu(s.cpu),
                    rate(s.network.map(|n| n.total())),
                    rate(s.disk)
                );
                if ui
                    .add(Button::new(RichText::new(text).font(pulse_ui::bold(13.))).frame(false))
                    .on_hover_text("What makes the city move?")
                    .clicked()
                {
                    self.page = 2;
                }
            },
        );
    }

    fn pages(&mut self, ctx: &Context, city: &City) {
        let pages = [
            ("\u{e80f}", "City"),
            ("\u{e80a}", "Buildings"),
            ("\u{e82d}", "City key"),
            ("\u{e7f4}", "Wallpaper"),
            ("\u{e713}", "Settings"),
        ];
        self.shell.nav(
            ctx,
            &mut self.page,
            &pages,
            "Esc   Back to city\nCtrl+B   Toggle sidebar",
        );
        let t = self.shell.t;
        pulse_ui::body(t).show(ctx, |ui| {
            pulse_ui::header(ui, pages[self.page].1, |ui| {
                if ui.button("Back to city").clicked() {
                    self.page = 0;
                }
                let (label, color) = self.status(city);
                ui.label(RichText::new(label).color(color));
            });
            match self.page {
                1 => self.directory(ui, city),
                2 => guide(ui, city, t),
                3 => self.desktop(ui, city),
                4 => self.preferences(ui, city),
                _ => ctx.request_repaint(),
            }
        });
    }

    fn desktop(&mut self, ui: &mut Ui, city: &City) {
        let t = self.shell.t;
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            pulse_ui::panel(ui, t, |ui| {
                ui.label(pulse_ui::section("Primary display"));
                if let Some(wallpaper) = &self.wallpaper {
                    if wallpaper.stopping() {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Detaching the wallpaper…");
                        });
                    } else {
                        if wallpaper.ready() {
                            ui.colored_label(t.accent, "Attached behind the desktop icons");
                        } else {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label("Connecting to the Explorer desktop…");
                            });
                        }
                        ui.horizontal(|ui| {
                            if pulse_ui::primary(ui, t, "Detach wallpaper").clicked() {
                                wallpaper.detach();
                            }
                            if wallpaper.ready() && ui.button("Minimize Habitat").clicked() {
                                ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
                            }
                        });
                    }
                } else {
                    ui.label("Keep a live, interactive city behind your icons while Habitat is running. Windows keeps your existing wallpaper.");
                    if let Some(error) = &self.desktop_error {
                        ui.colored_label(t.danger, error);
                    }
                    let district = self.scene.district.min(city.districts() - 1) + 1;
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(self.monitor.as_ref().is_some_and(|m| !m.stopped()), |ui| {
                            if pulse_ui::primary(ui, t, "Start wallpaper…").clicked() {
                                self.confirm_wallpaper = true;
                            }
                        });
                        ui.label(pulse_ui::small(t, format!("District {district}   ·   This session only")));
                    });
                }
            });
            pulse_ui::panel(ui, t, |ui| {
                ui.label(pulse_ui::section("Your desktop stays interactive"));
                ui.label("Hover a tower for its app name and activity. Click to pin; click again or on open water to clear. Desktop icons and selection still work normally.");
                ui.label(pulse_ui::small(t, "Habitat checks the pointer and primary mouse button only over the desktop. An icon click may also pin a tower. Nothing is recorded."));
                ui.label(pulse_ui::small(t, "Return here from the taskbar to detach, or close Habitat. No startup entry, registry changes or saved wallpaper setting."));
            });
            pulse_ui::panel(ui, t, |ui| {
                ui.label(pulse_ui::section("Power & compatibility"));
                ui.label("The wallpaper slows on battery and sleeps when covered. Pause and lighting in Settings apply to both views.");
                ui.label(pulse_ui::small(t, "Requires Windows Explorer with a compatible desktop layer and OpenGL. If Explorer or the display layout changes, reconnect from here."));
            });
        });
    }

    fn confirmation(&mut self, ctx: &Context, city: &City) {
        let t = self.shell.t;
        let mut start = false;
        let close = pulse_ui::dialog(ctx, t, "Start wallpaper for this session?", |ui| {
            ui.label("A separate city view will appear behind the icons on your primary display. Hovering and clicking may reveal app names on the desktop.");
            ui.label(pulse_ui::small(
                t,
                "You can detach at any time from Wallpaper. Closing Habitat also removes the view.",
            ));
            ui.horizontal(|ui| {
                start = pulse_ui::primary(ui, t, "Start wallpaper").clicked();
                ui.button("Cancel").clicked() || start
            })
            .inner
        });
        if close {
            self.confirm_wallpaper = false;
        }
        if start
            && self.wallpaper.is_none()
            && let Some(monitor) = &self.monitor
        {
            self.desktop_error = None;
            let district = self.scene.district.min(city.districts() - 1);
            match Wallpaper::start(monitor.feed.clone(), district, ctx.clone()) {
                Ok(worker) => self.wallpaper = Some(worker),
                Err(e) => self.desktop_error = Some(format!("Cannot start wallpaper: {e}")),
            }
        }
    }

    fn wallpaper_status(&mut self, ctx: &Context) {
        if let Some(wallpaper) = &mut self.wallpaper {
            if let Some(result) = wallpaper.take_result() {
                self.wallpaper = None;
                match result {
                    Ok(()) => self.shell.notice("Wallpaper detached"),
                    Err(e) => {
                        self.shell.notice(&e);
                        self.desktop_error = Some(e);
                    }
                }
            } else if !wallpaper.ready() || wallpaper.stopping() {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
        }
    }

    fn directory(&mut self, ui: &mut Ui, city: &City) {
        let t = self.shell.t;
        ui.label(pulse_ui::small(t, "Choose an app to pin its tower. Visible and minimized windows are grouped by executable."));
        pulse_ui::filter_bar(
            ui,
            t,
            &mut self.query,
            "Search app names",
            &format!("{} apps", city.count()),
        );
        if city.enumeration_failed {
            ui.colored_label(
                t.warning,
                "Windows could not refresh the app list. Showing the last available buildings.",
            );
        }
        let mut filter = pulse_ui::TextFilter::new(&self.query);
        let mut matches: Vec<_> = city
            .lots
            .iter()
            .enumerate()
            .filter_map(|(i, b)| b.as_ref().map(|b| (i, b)))
            .filter(|&(_, b)| filter.matches(&b.app.exe))
            .collect();
        matches.sort_by_cached_key(|&(_, b)| b.app.exe.to_lowercase());
        if matches.is_empty() {
            let title = if city.updated.is_none() {
                "Listening for apps…"
            } else {
                "No matching buildings"
            };
            pulse_ui::empty(
                ui,
                t,
                "\u{e721}",
                title,
                "Open an app with a window or try a different name.",
            );
            return;
        }
        let now = Instant::now();
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show_rows(ui, 62., matches.len(), |ui, rows| {
                for index in rows {
                    let (lot, b) = matches[index];
                    let a = &b.app;
                    let status = if b.progress(now) < 1. {
                        " · Building…"
                    } else if a.partial {
                        " · Partial"
                    } else {
                        ""
                    };
                    let details = format!(
                        "District {}   ·   {}   ·   CPU {}   ·   {}{status}",
                        1 + lot / LOTS,
                        a.process_count(),
                        cpu(a.cpu),
                        a.memory.map_or_else(|| "—".to_owned(), pulse_ui::bytes)
                    );
                    let active = self.scene.selected.as_deref() == Some(&a.exe);
                    if pulse_ui::item(ui, t, &a.exe, &details, active)
                        .on_hover_text(&a.exe)
                        .clicked()
                    {
                        self.scene.focus(city, lot);
                        self.page = 0;
                    }
                }
            });
    }

    fn preferences(&mut self, ui: &mut Ui, city: &City) {
        let t = self.shell.t;
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            pulse_ui::panel(ui, t, |ui| {
                ui.label(pulse_ui::section("Light"));
                ui.horizontal_wrapped(|ui| {
                    for (choice, label) in [(Light::Battery, "Battery"), (Light::Day, "Day"), (Light::Sunset, "Sunset"), (Light::Night, "Night")] {
                        ui.selectable_value(&mut self.settings.light, choice, label);
                    }
                });
                ui.label(pulse_ui::small(t, "Battery follows remaining charge: high is daylight, low is night. Without a charge reading the sky stays at sunset."));
            });
            pulse_ui::panel(ui, t, |ui| {
                ui.label(pulse_ui::section("Motion & power"));
                ui.checkbox(&mut self.settings.paused, "Pause motion and sampling");
                ui.checkbox(&mut self.settings.eco, "Always use low power");
                let hz = self.settings.interval(city.signals, false, false).as_secs_f32().recip().round() as u32;
                ui.label(pulse_ui::small(t, format!("Window target: {hz} fps. Low power is automatic on battery or Windows energy saver. A minimized city stops rendering.")));
            });
            pulse_ui::panel(ui, t, |ui| {
                ui.label(pulse_ui::section("Controls"));
                for (keys, action) in [
                    ("Scroll  /  +  −", "Zoom around the pointer or center"),
                    ("Drag  /  Home", "Pan or fit the island"),
                    ("←  →  /  Ctrl+F", "Visit towers or find an app"),
                    ("Page Up  /  Down", "Switch districts when more than 20 apps are open"),
                    ("Space  /  E", "Pause or toggle low power"),
                    ("H  /  F11  /  Esc", "Hide controls, full screen or back"),
                ] {
                    pulse_ui::property(ui, t, keys, action);
                }
            });
        });
    }
}

fn control(ui: &mut Ui, icon: &str, hint: &str) -> Response {
    ui.add_sized(
        [35., 35.],
        Button::new(RichText::new(icon).font(pulse_ui::symbol(17.))).frame(false),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
    .on_hover_text(hint)
}

fn cpu(value: Option<f32>) -> String {
    value.map_or_else(|| "—".to_owned(), |n| format!("{:.0}%", n * 100.))
}

fn rate(value: Option<u64>) -> String {
    value.map_or_else(|| "—".to_owned(), |n| format!("{}/s", pulse_ui::bytes(n)))
}

fn guide(ui: &mut Ui, city: &City, t: Palette) {
    let s = city.signals;
    ui.label(pulse_ui::small(
        t,
        "Only local Windows counters. A dash means the signal is unavailable or warming up.",
    ));
    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let rows = [
            ("Towers", format!("{} apps", city.count()), "A glowing diamond marks an app. Launching one brings in a crane. Memory influences height; the neighborhood also shapes the skyline."),
            ("Windows", cpu(s.cpu), "CPU lights up rooms citywide. A busy app also brightens its own tower."),
            ("Roads", rate(s.network.map(|n| n.total())), "More network traffic in either direction sends more cars through the streets."),
            ("Harbor", rate(s.network.map(|n| n.received)), "Inbound data brings container ships to the eastern quays."),
            ("Railway", rate(s.disk), "Physical disk reads and writes drive freight trains along the elevated track."),
            ("Sky", s.battery.map_or_else(|| "No reading".to_owned(), |n| format!("{n}% charge")), "The sky follows battery charge unless you pick a fixed light in Settings."),
        ];
        for (i, (heading, reading, detail)) in rows.into_iter().enumerate() {
            pulse_ui::panel(ui, t, |ui| {
                ui.horizontal(|ui| {
                    ui.label(pulse_ui::section(heading));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(reading).font(pulse_ui::bold(16.)).color(t.series[i]));
                    });
                });
                ui.label(pulse_ui::small(t, detail));
            });
        }
    });
}

impl eframe::App for Habitat {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.wallpaper_status(ctx);
        if metrics::offscreen(self.hwnd) || ctx.input(|i| i.viewport().minimized == Some(true)) {
            ctx.request_repaint_after(Duration::from_millis(900));
            return;
        }
        let city = self
            .monitor
            .as_ref()
            .map_or_else(|| Arc::new(City::default()), |m| m.feed.latest());
        self.keys(ctx, &city);
        if self.page == 0 {
            self.city(ctx, &city);
        } else {
            self.pages(ctx, &city);
        }
        if let Some(monitor) = &self.monitor {
            monitor.configure(self.settings);
        }
        if self.confirm_wallpaper {
            self.confirmation(ctx, &city);
        }
        self.shell.finish(ctx);
    }
}
