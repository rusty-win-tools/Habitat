mod island;
mod paint;
mod sky;
mod towers;
mod transport;

use crate::model::{Building, City, LOTS, Motion, Settings};
use paint::{Canvas, rgb};
use pulse_ui::egui::{
    Align2, Color32, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq)]
pub struct Camera {
    zoom: f32,
    pan: Vec2,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            zoom: 1.,
            pan: Vec2::ZERO,
        }
    }
}

impl Camera {
    fn projection(self, rect: Rect) -> Projection {
        let scale = (rect.width() / 1060.).min(rect.height() / 712.).max(0.001) * self.zoom;
        let origin = pos2(rect.center().x, rect.top() + rect.height() * 0.585) + self.pan * scale;
        Projection {
            bounds: Rect::from_min_max(
                ((rect.min - origin) / scale).to_pos2(),
                ((rect.max - origin) / scale).to_pos2(),
            ),
            scale,
            origin,
        }
    }

    pub fn drag(&mut self, rect: Rect, delta: Vec2) {
        self.pan += delta / self.projection(rect).scale;
        self.pan.x = self.pan.x.clamp(-420., 420.);
        self.pan.y = self.pan.y.clamp(-238., 305.);
    }

    pub fn zoom(&mut self, rect: Rect, anchor: Pos2, factor: f32) {
        let was = self.projection(rect);
        let world = ((anchor - was.origin) / was.scale).to_pos2();
        self.zoom = (self.zoom * factor).clamp(0.72, 3.8);
        self.drag(rect, anchor - self.projection(rect).screen(world));
    }
}

#[derive(Clone, Copy)]
struct Projection {
    bounds: Rect,
    scale: f32,
    origin: Pos2,
}

impl Projection {
    fn screen(self, p: Pos2) -> Pos2 {
        self.origin + p.to_vec2() * self.scale
    }
}

struct Hit {
    lot: Option<usize>,
    hull: [Pos2; 6],
    accent: Color32,
    beacon: Option<Pos2>,
}

impl Hit {
    fn contains(&self, p: Pos2) -> bool {
        if self.beacon.is_some_and(|b| b.distance_sq(p) < 81.) {
            return true;
        }
        self.hull.iter().enumerate().all(|(i, a)| {
            let edge = self.hull[(i + 1) % 6] - *a;
            edge.rot90().dot(p - *a) <= 0.01
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
struct View {
    rect: Rect,
    camera: Camera,
    district: usize,
}

struct Frame {
    view: View,
    mesh: Arc<Mesh>,
    hits: Vec<Hit>,
    sampled: Option<Instant>,
    when: Instant,
}

impl Frame {
    fn draw(view: View, city: &City, motion: &Motion, when: Instant) -> Self {
        let projection = view.camera.projection(view.rect);
        let mut canvas = Canvas::new(projection, motion.time, motion.daylight);
        canvas.backdrop();
        canvas.ships(motion);
        canvas.island(motion, city, view.district, when);
        canvas.railway(motion);
        canvas.vignette();
        for vertex in &mut canvas.mesh.vertices {
            vertex.pos = projection.screen(vertex.pos);
        }
        for hit in &mut canvas.hits {
            hit.hull = hit.hull.map(|p| projection.screen(p));
            hit.beacon = hit.beacon.map(|p| projection.screen(p));
        }
        Self {
            view,
            mesh: Arc::new(canvas.mesh),
            hits: canvas.hits,
            sampled: city.updated,
            when,
        }
    }

    fn pick(&self, p: Pos2) -> Option<usize> {
        if !self.view.rect.contains(p) {
            return None;
        }
        // Reverse painter's order includes occluders such as the station clock.
        self.hits.iter().rev().find(|hit| hit.contains(p))?.lot
    }
}

#[derive(Default)]
pub struct Scene {
    pub camera: Camera,
    pub district: usize,
    pub selected: Option<String>,
    frame: Option<Frame>,
    motion: Motion,
    last_draw: Option<Instant>,
}

#[derive(Clone, Copy)]
pub struct Input {
    pub cursor: Option<Pos2>,
    pub click: bool,
    pub interval: Duration,
}

impl Scene {
    pub fn focus(&mut self, city: &City, index: usize) {
        self.camera = Camera::default();
        self.district = index / LOTS;
        self.selected = city.lookup(index).map(|b| b.app.exe.clone());
    }

    pub fn cycle(&mut self, city: &City, forward: bool) {
        let len = city.lots.len();
        let old = self.selected.as_deref().and_then(|exe| city.find(exe));
        let from = old.unwrap_or_else(|| if forward { len.saturating_sub(1) } else { 0 });
        for step in 1..=len {
            let next = (from + if forward { step } else { len - step }) % len;
            if city.lookup(next).is_some() {
                self.focus(city, next);
                return;
            }
        }
    }

    pub fn change_district(&mut self, city: &City, forward: bool) {
        let count = city.districts();
        self.district = (self.district + if forward { 1 } else { count - 1 }) % count;
        self.selected = None;
        self.camera = Camera::default();
    }

    pub fn remaining(&self, interval: Duration) -> Duration {
        self.last_draw
            .map_or(Duration::ZERO, |t| interval.saturating_sub(t.elapsed()))
    }

    pub fn hover(&self, cursor: Option<Pos2>) -> Option<usize> {
        self.frame.as_ref()?.pick(cursor?)
    }

    pub fn paint(
        &mut self,
        painter: &Painter,
        city: &City,
        settings: Settings,
        input: Input,
    ) -> bool {
        let rect = painter.clip_rect();
        if !rect.is_positive() || !rect.is_finite() {
            return false;
        }
        let mut selected = self.selected.as_deref().and_then(|name| city.find(name));
        if let Some(index) = selected {
            self.district = index / LOTS;
        } else {
            self.selected = None;
        }
        self.district = self.district.min(city.districts() - 1);
        let view = View {
            rect,
            camera: self.camera,
            district: self.district,
        };
        let now = Instant::now();
        let due = !settings.paused && self.remaining(input.interval).is_zero();
        let relight =
            settings.paused && self.motion.daylight != settings.light.level(city.signals.battery);
        if due
            || relight
            || self
                .frame
                .as_ref()
                .is_none_or(|f| f.view != view || f.sampled != city.updated)
        {
            let mut when = now;
            if settings.paused {
                if self.frame.is_none() {
                    self.motion.advance(city.signals, settings.light, 0.);
                }
                when = self.frame.as_ref().map_or(now, |f| f.when);
                self.motion.daylight = settings.light.level(city.signals.battery);
            } else {
                let dt = self
                    .last_draw
                    .map_or(0., |t| now.saturating_duration_since(t).as_secs_f32());
                self.motion.advance(city.signals, settings.light, dt);
            }
            self.frame = Some(Frame::draw(view, city, &self.motion, when));
            self.last_draw = Some(now);
        }
        let frame = self.frame.as_ref().unwrap();
        painter.add(Shape::mesh(frame.mesh.clone()));
        let hovered = self.hover(input.cursor);
        if input.click {
            selected = hovered.filter(|&index| Some(index) != selected);
            self.selected = selected
                .and_then(|index| city.lookup(index))
                .map(|b| b.app.exe.clone());
        }
        if let Some(index) = hovered.or(selected)
            && let Some(hit) = frame.hits.iter().find(|h| h.lot == Some(index))
            && let Some(b) = city.lookup(index)
        {
            inspect(painter, hit, b, selected == Some(index), frame.when);
        }
        hovered.is_some()
    }
}

fn inspect(painter: &Painter, hit: &Hit, building: &Building, pinned: bool, when: Instant) {
    let bounds = painter.clip_rect().shrink(10.);
    let theme = hit.accent;
    let ink = rgb(0xf0f9ff);
    let muted = rgb(0xc3d1e8);
    let outline = hit.hull.to_vec();
    painter.add(Shape::closed_line(
        outline.clone(),
        Stroke::new(5_f32, theme.gamma_multiply(0.35)),
    ));
    painter.add(Shape::closed_line(outline, Stroke::new(1.6_f32, ink)));
    let app = &building.app;
    let cpu = app
        .cpu
        .map_or_else(|| "—".to_owned(), |cpu| format!("{:.1}%", cpu * 100.));
    let memory = app.memory.map_or_else(|| "—".to_owned(), pulse_ui::bytes);
    let metrics = format!("CPU {cpu}    ·    {memory}");
    let progress = building.progress(when);
    let extra = if progress < 1. {
        format!("Building  {:.0}%", progress * 100.)
    } else {
        format!(
            "{} window{}  ·  {}{}",
            app.windows,
            if app.windows == 1 { "" } else { "s" },
            app.process_count(),
            if app.partial { "  ·  partial" } else { "" }
        )
    };
    let expanded = pinned || progress < 1.;
    let size = vec2(248., if expanded { 92. } else { 68. });
    let anchor = hit.beacon.unwrap_or(hit.hull[0]);
    let mut corner = anchor - vec2(size.x * 0.5, size.y + 13.);
    if corner.y < bounds.top() + 56. {
        corner.y = (anchor.y + 12.).max(bounds.top() + 59.);
        corner.x = if anchor.x > bounds.center().x {
            anchor.x - size.x - 50.
        } else {
            anchor.x + 50.
        };
    }
    corner.x = corner
        .x
        .clamp(bounds.left(), (bounds.right() - size.x).max(bounds.left()));
    corner.y = corner
        .y
        .clamp(bounds.top(), (bounds.bottom() - size.y).max(bounds.top()));
    let panel = Rect::from_min_size(corner, size);
    painter.line_segment([anchor, panel.clamp(anchor)], Stroke::new(1.5_f32, ink));
    painter.circle_filled(anchor, 3.5, ink);
    painter.rect_filled(
        panel.translate(vec2(0., 4.)),
        12,
        Color32::from_black_alpha(70),
    );
    painter.rect_filled(panel, 12, Color32::from_rgba_unmultiplied(8, 17, 38, 247));
    painter.rect_stroke(panel, 12, Stroke::new(1.2_f32, theme), StrokeKind::Inside);
    painter.circle_filled(corner + vec2(17., 21.), 4., theme);
    let mut label = pulse_ui::egui::text::LayoutJob::simple_singleline(
        if pinned {
            app.exe.clone()
        } else {
            app.name().to_owned()
        },
        pulse_ui::bold(16.),
        ink,
    );
    label.wrap.max_width = size.x - 39.;
    label.wrap.max_rows = 1;
    label.wrap.break_anywhere = true;
    let galley = painter.layout_job(label);
    painter.galley(corner + vec2(29., 10.), galley, ink);
    let line = |y, text, color| {
        painter.text(
            corner + vec2(14., y),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(14.),
            color,
        );
    };
    line(47., metrics, ink);
    if expanded {
        line(70., extra, muted);
    }
}

#[cfg(test)]
mod tests;
