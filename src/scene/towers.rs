use super::paint::*;
use crate::model::{Building, Motion};
use pulse_ui::egui::{Color32, Pos2, Vec2, vec2};
use std::time::Instant;

pub(super) const SITES: [(i32, i32); crate::model::LOTS] = [
    (-2, -2),
    (-2, -1),
    (-1, -2),
    (-1, -1),
    (0, -2),
    (-2, 0),
    (-1, 0),
    (0, -1),
    (-1, 1),
    (1, -1),
    (1, -2),
    (-2, 1),
    (0, 1),
    (1, 0),
    (-1, 2),
    (2, -1),
    (0, 2),
    (2, 0),
    (1, 1),
    (1, 2),
];

struct Glazing {
    accent: Color32,
    seed: u32,
    style: u32,
    activity: f32,
}

impl Canvas {
    pub(super) fn tower(
        &mut self,
        p: Pos2,
        lot: usize,
        b: &Building,
        activity: &Motion,
        now: Instant,
    ) {
        let seed = b.app.seed();
        let salt = noise(seed);
        let accent = rgb([
            0x62f5db, 0xffac69, 0xff7292, 0x7fc6ff, 0xd89aff, 0xffdb72, 0x78ecef,
        ][seed as usize % 7]);
        let style = (seed / 41) % 5;
        let glass = Glazing {
            accent,
            seed,
            style,
            activity: (0.08
                + 0.15 * (1. - self.light)
                + 0.51 * activity.grid.sqrt()
                + b.app.cpu.unwrap_or_default().sqrt() * 0.78)
                .min(0.98),
        };
        let (x, y) = SITES[lot % SITES.len()];
        let depth = (x + y + 4) as usize;
        let skyline = [125., 109., 92., 79., 67., 57., 48., 39.][depth];
        let memory = (b.app.memory.unwrap_or_default() as f32 / 16_777_216.).ln_1p();
        let height = skyline + 7.5 * memory.min(5.8) + salt * 16.;
        let growth = b.progress(now);
        let h = (height * growth * (1.45 - growth * 0.45)).max(3.);
        let width = 37. + 8. * noise(seed ^ 921);
        self.shadow(p, width, width, (h * 0.22).min(16.));
        let sidewalk = self.tint(0x434969, 0xe8dfbe);
        let floor = self.prism(
            p,
            width + 8.,
            width + 8.,
            3.,
            [sidewalk, rgb(0x1a2a46), rgb(0x51546d)],
        );
        let base = self.block(
            floor,
            width + 3.,
            width + 3.,
            7.,
            self.tint(0x223755, 0x68879b),
        );
        let [_, r, f, l] = footprint(base, width + 3., width + 3.);
        for edge in [r, l] {
            self.line(up(edge, -1.), up(f, -1.), 1.3, accent);
            for k in 0..6 {
                let window = edge + (f - edge) * ((k as f32 + 0.5) / 6.);
                self.line(
                    up(window, -2.),
                    up(window, -6.),
                    3.6,
                    self.tint(0xffce86, 0xcde7da),
                );
            }
        }
        let (body, waist) = match style {
            0 => (0.64, 0.74),
            1 => (0.82, 0.91),
            2 => (1., 1.),
            3 => (0.91, 0.74),
            _ => (0.48, 0.87),
        };
        let lower = h.min(height * body);
        self.glass(base, width, lower, &glass);
        let mut top = up(base, lower);
        let mut span = width;
        if h > lower {
            self.block(
                top,
                width + 1.6,
                width + 1.6,
                2.8,
                self.tint(0x576387, 0xf7e7c9),
            );
            self.tile(
                up(top, 3.),
                width - 1.,
                width - 1.,
                self.tint(0x264359, 0x7c958f),
            );
            span = width * waist;
            let above = (h - lower - 3.).max(0.);
            top = up(top, 3.);
            self.glass(top, span, above, &glass);
            top = up(top, above);
        }
        let cap = self.prism(
            top,
            span + 2.,
            span + 2.,
            3.,
            [
                self.tint(0x697da4, 0xffedcd),
                mix(accent, rgb(0x394a6a), 0.65),
                accent,
            ],
        );
        self.tile(cap, span - 4., span - 4., self.tint(0x364567, 0x7994a3));
        let beacon = if growth < 1. {
            self.crane(base, width, h, growth);
            None
        } else {
            Some(self.rooftop(cap, span, &glass))
        };
        self.register(p, width + 2., h + 14., Some(lot), accent)
            .beacon = beacon;
    }

    fn glass(&mut self, p: Pos2, w: f32, height: f32, facade: &Glazing) {
        let Glazing {
            accent,
            seed,
            style,
            activity,
        } = *facade;
        let [_, right, front, left] = footprint(p, w, w);
        let rows = (height / 8.3).floor() as u32;
        let cols = if style == 3 {
            4
        } else if style == 1 {
            7
        } else {
            5
        };
        let topping = self.tint(0x626b94, 0xfff2cf);
        for (side, edge) in [left, right].into_iter().enumerate() {
            let shade = if side == 0 {
                self.tint(0x121c3d, 0x30557a)
            } else {
                self.tint(0x253256, 0x5685a0)
            };
            let glazing = mix(shade, accent, if side == 0 { 0.24 } else { 0.46 });
            let steel = mix(
                shade,
                topping,
                if style.is_multiple_of(2) { 0.32 } else { 0.11 },
            );
            let dir = front - edge;
            self.gradient(
                [up(edge, height), up(front, height), front, edge],
                glazing,
                shade,
            );
            for row in 0..rows {
                let step = height / rows as f32;
                let z = step * row as f32 + 1.1;
                let sill = up(edge, z);
                let corner = up(front, z);
                self.line(sill, corner, 1.45, steel);
                if style == 2 && row % 3 == 1 {
                    self.line(sill, corner, 2.4, topping);
                }
                if style == 4 && row % 5 == 0 {
                    self.line(sill, corner, 1.6, accent);
                }
                let pane = dir / cols as f32;
                for col in 0..cols {
                    let id = seed ^ (row * 241 + col * 791 + side as u32 * 1371);
                    let r = noise(id);
                    let gleam = phase(self.time * 0.61 + 43. * r);
                    let brightness =
                        ((activity + gleam * 0.07 - noise(id ^ 0x5513)) * 10.).clamp(0., 1.);
                    let reflection = (1. - ((col + row) % 9) as f32 / 8.) * 0.45;
                    let dark = mix(shade, glazing, r * 0.36 + reflection);
                    let lit = if r < 0.48 {
                        self.tint(0xffbd6e, 0xffe49a)
                    } else {
                        mix(accent, rgb(0xfff7c8), r * 0.67)
                    };
                    let color = mix(dark, lit, brightness * (0.64 + 0.36 * r));
                    let a = sill + pane * (col as f32 + 0.14);
                    let b = a + pane * if style == 1 { 0.58 } else { 0.73 };
                    let h = step * if style == 3 { 0.79 } else { 0.59 };
                    self.gradient([up(a, h), up(b, h), b, a], color, mix(color, dark, 0.25));
                }
            }
            for strip in 0..=cols {
                if strip == 0 || strip == cols || style == 3 || style == 0 && strip == 2 {
                    let start = edge + dir * (strip as f32 / cols as f32);
                    self.line(
                        start,
                        up(start, height),
                        if style == 3 { 1.75 } else { 1.1 },
                        steel,
                    );
                }
            }
            if style == 0 || style == 3 {
                self.line(up(edge, height * 0.23), up(edge, height), 1.6, accent);
            }
            let reflection = rgb(0xa8edff).gamma_multiply(0.14);
            self.quad(
                [
                    up(edge + dir * 0.46, height),
                    up(edge + dir * 0.66, height),
                    edge + dir * 0.23,
                    edge + dir * 0.05,
                ],
                reflection,
            );
        }
    }

    fn rooftop(&mut self, p: Pos2, w: f32, glass: &Glazing) -> Pos2 {
        let steel = self.tint(0x73779d, 0xc7d7d2);
        let ink = self.tint(0x172341, 0x416076);
        let accent = glass.accent;
        let mut top = p;
        match glass.style {
            0 | 3 => {
                top = self.block(top, w * 0.65, w * 0.65, 8., steel);
                top = self.block(top, w * 0.46, w * 0.46, 4., ink);
                let [_, r, f, l] = footprint(top, w * 0.5, w * 0.5);
                self.tri(l, f, up(top, 15.), mix(ink, accent, 0.41));
                self.tri(f, r, up(top, 15.), accent);
                self.line(f, up(top, 15.), 1., rgb(0xffefb4));
                top = up(top, 15.);
                self.line(top, up(top, 17.), 1.8, steel);
                top = up(top, 17.);
            }
            1 => {
                let ring = self.block(top, 17., 17., 3., steel);
                self.ellipse(ring, 13., 6., ink);
                self.ellipse(ring, 12., 5.5, accent);
                self.ellipse(ring, 10., 4.5, ink);
                self.dash(ring, 8., 1., accent);
                for x in [-3., 3.] {
                    self.dash(ring + vec2(x, 0.), 1.6, 5., accent);
                }
                top = at(p, -w * 0.34, -w * 0.28, 0.);
                self.line(top, up(top, 16.), 1.3, steel);
                top = up(top, 16.);
            }
            2 => {
                for x in [-1., 1.] {
                    let fan = self.block(at(p, x * 8., -4., 0.), 13., 15., 6., steel);
                    self.ellipse(fan, 7., 3.4, ink);
                    let angle = self.time * (1.9 + 2.1 * glass.activity) * x;
                    for j in 0..3 {
                        let arm = Vec2::angled(angle + j as f32 * 2.094) * vec2(6., 3.);
                        self.line(fan, fan + arm, 1.3, steel);
                    }
                }
                top = at(p, 12., -12., 7.);
                self.line(up(top, -6.), up(top, 15.), 1.2, ink);
                top = up(top, 15.);
            }
            _ => {
                let garden = self.block(
                    at(p, 1., 0., 0.),
                    23.,
                    23.,
                    2.,
                    self.tint(0x368778, 0x75cd7d),
                );
                for (x, y) in [(-5., -5.), (6., -2.), (1., 7.)] {
                    self.tree(at(garden, x, y, 0.), 0.55, x > 2.);
                }
                top = up(garden, 18.);
            }
        }
        let pulse = phase(self.time * (1. + glass.activity * 2.5) + noise(glass.seed) * 21.);
        let center = up(top, 5. + pulse * 1.3);
        self.glow(center, 12. + 4. * pulse, 13., accent.gamma_multiply(0.6));
        self.quad(
            [
                up(center, 4.5),
                center + vec2(3.7, 0.),
                up(center, -4.5),
                center - vec2(3.7, 0.),
            ],
            accent,
        );
        self.dash(center, 2., 3.8, rgb(0xfff5e3));
        center
    }

    fn crane(&mut self, p: Pos2, w: f32, h: f32, progress: f32) {
        let gold = rgb(0xffb64a);
        let edge = rgb(0x81484b);
        let structure = self.tint(0x8ebbc7, 0xffeabc);
        for corner in footprint(up(p, h), w, w) {
            self.line(corner, up(corner, 15.), 1.2, structure);
        }
        self.tile(up(p, h + 14.), w, w, structure.gamma_multiply(0.2));
        let origin = p + vec2(-w - 7., 6.);
        let head = up(origin, h + 40.);
        for offset in [-3., 3.] {
            self.line(
                origin + vec2(offset, 0.),
                head + vec2(offset, 0.),
                1.6,
                gold,
            );
        }
        for i in 0..((h + 40.) / 10.) as usize {
            let start = up(origin, i as f32 * 10.);
            self.line(start - vec2(3., 0.), start + vec2(3., -10.), 1.25, gold);
            self.line(start - vec2(3., 0.), start + vec2(3., 0.), 1.2, edge);
        }
        let arm = vec2(70. + 8. * phase(self.time * 1.6), -8.);
        self.line(head - arm * 0.26, head + arm, 4., gold);
        self.line(up(head, 12.), head + arm, 1.2, gold);
        self.line(up(head, 12.), head - arm * 0.26, 1.2, gold);
        self.dash(head, 10., 10., edge);
        self.dash(head, 7., 5., rgb(0xaee9dc));
        self.dash(head - arm * 0.24, 12., 9., edge);
        let hook = head + arm * (0.66 + phase(progress * 10.) * 0.29);
        let load = up(hook, -9. - phase(progress * 17.) * 14.);
        self.line(hook, load, 1.2, edge);
        self.block(load, 8., 4., 4., gold);
        self.lamp(up(head, 12.), 1.8, rgb(0xff685d));
    }
}
