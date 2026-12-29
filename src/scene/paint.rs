use super::{Hit, Projection};
use pulse_ui::egui::{Color32, Mesh, Pos2, Rect, Vec2, pos2, vec2};
use std::f32::consts::TAU;

pub(super) const BLOCK: f32 = 82.;
pub(super) const WATER: f32 = -19.;
pub(super) const RISE: f32 = 0.46;

pub(super) fn rgb(value: u32) -> Color32 {
    Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

pub(super) fn mix(a: Color32, b: Color32, ratio: f32) -> Color32 {
    a.lerp_to_gamma(b, ratio.clamp(0., 1.))
}

pub(super) fn noise(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    (x ^ (x >> 16)) as f32 / u32::MAX as f32
}

pub(super) fn phase(angle: f32) -> f32 {
    0.5 + 0.5 * angle.sin()
}

pub(super) fn iso(x: f32, y: f32, z: f32) -> Pos2 {
    pos2(x - y, (x + y) * RISE - z)
}

pub(super) fn at(p: Pos2, x: f32, y: f32, z: f32) -> Pos2 {
    p + iso(x, y, z).to_vec2()
}

pub(super) fn up(p: Pos2, height: f32) -> Pos2 {
    p - vec2(0., height)
}

pub(super) fn footprint(p: Pos2, width: f32, depth: f32) -> [Pos2; 4] {
    let (x, y) = (width * 0.5, depth * 0.5);
    [
        at(p, -x, -y, 0.),
        at(p, x, -y, 0.),
        at(p, x, y, 0.),
        at(p, -x, y, 0.),
    ]
}

/// Geometry stays in local design units until the last pass. Even the tiny lit
/// windows and translucent glows share one texture-free, indexed draw mesh.
pub(super) struct Canvas {
    pub mesh: Mesh,
    pub hits: Vec<Hit>,
    pub bounds: Rect,
    pub time: f32,
    pub light: f32,
}

impl Canvas {
    pub fn new(projection: Projection, time: f32, light: f32) -> Self {
        let mut mesh = Mesh::default();
        mesh.reserve_vertices(45_000);
        mesh.reserve_triangles(25_000);
        Self {
            mesh,
            hits: Vec::with_capacity(25),
            bounds: projection.bounds,
            time,
            light,
        }
    }

    pub fn tint(&self, night: u32, day: u32) -> Color32 {
        mix(rgb(night), rgb(day), self.light)
    }

    pub fn sky(&self, night: u32, evening: u32, day: u32) -> Color32 {
        if self.light < 0.43 {
            mix(rgb(night), rgb(evening), self.light / 0.43)
        } else {
            mix(rgb(evening), rgb(day), (self.light - 0.43) / 0.57)
        }
    }

    pub fn tri(&mut self, a: Pos2, b: Pos2, c: Pos2, color: Color32) {
        let base = self.mesh.vertices.len() as u32;
        for point in [a, b, c] {
            self.mesh.colored_vertex(point, color);
        }
        self.mesh.add_triangle(base, base + 1, base + 2);
    }

    pub fn quad(&mut self, points: [Pos2; 4], color: Color32) {
        self.gradient(points, color, color);
    }

    pub fn gradient(&mut self, points: [Pos2; 4], top: Color32, bottom: Color32) {
        self.corners(points, [top, top, bottom, bottom]);
    }

    pub fn corners(&mut self, points: [Pos2; 4], colors: [Color32; 4]) {
        let i = self.mesh.vertices.len() as u32;
        for (point, color) in points.into_iter().zip(colors) {
            self.mesh.colored_vertex(point, color);
        }
        self.mesh
            .indices
            .extend_from_slice(&[i, i + 1, i + 2, i, i + 2, i + 3]);
    }

    pub fn band(&mut self, top: f32, end: f32, a: Color32, b: Color32) {
        let (x, y) = (self.bounds.left(), self.bounds.right());
        self.gradient(
            [pos2(x, top), pos2(y, top), pos2(y, end), pos2(x, end)],
            a,
            b,
        );
    }

    pub fn line(&mut self, a: Pos2, b: Pos2, width: f32, color: Color32) {
        let edge = (b - a).normalized().rot90() * (width * 0.5);
        self.quad([a - edge, a + edge, b + edge, b - edge], color);
    }

    pub fn dash(&mut self, p: Pos2, width: f32, height: f32, color: Color32) {
        self.mesh
            .add_colored_rect(Rect::from_center_size(p, vec2(width, height)), color);
    }

    fn disc(&mut self, p: Pos2, radius: Vec2, colors: [Color32; 2], sides: u32) {
        let start = self.mesh.vertices.len() as u32;
        self.mesh.colored_vertex(p, colors[0]);
        let (s, c) = (TAU / sides as f32).sin_cos();
        let mut dir = Vec2::RIGHT;
        for i in 0..sides {
            self.mesh.colored_vertex(p + radius * dir, colors[1]);
            dir = vec2(dir.x * c - dir.y * s, dir.x * s + dir.y * c);
            self.mesh
                .add_triangle(start, start + 1 + i, start + 1 + (i + 1) % sides);
        }
    }

    pub fn ellipse(&mut self, p: Pos2, x: f32, y: f32, color: Color32) {
        let sides = if x > 28. {
            48
        } else if x > 5. {
            16
        } else {
            8
        };
        self.disc(p, vec2(x, y), [color, color], sides);
    }

    pub fn glow(&mut self, p: Pos2, x: f32, y: f32, color: Color32) {
        self.disc(
            p,
            vec2(x, y),
            [color, Color32::TRANSPARENT],
            if x > 50. { 36 } else { 12 },
        );
    }

    pub fn lamp(&mut self, p: Pos2, size: f32, color: Color32) {
        let strength = 0.72 - self.light * 0.45;
        self.glow(p, size * 6., size * 5., color.gamma_multiply(strength));
        self.ellipse(p, size, size, mix(color, Color32::WHITE, 0.35));
    }

    pub fn tile(&mut self, p: Pos2, w: f32, d: f32, color: Color32) {
        self.quad(footprint(p, w, d), color);
    }

    pub fn prism(&mut self, p: Pos2, w: f32, d: f32, h: f32, colors: [Color32; 3]) -> Pos2 {
        let [_, r, f, l] = footprint(p, w, d);
        let top = up(p, h);
        self.quad([up(l, h), up(f, h), f, l], colors[1]);
        self.quad([up(f, h), up(r, h), r, f], colors[2]);
        self.tile(top, w, d, colors[0]);
        top
    }

    pub fn block(&mut self, p: Pos2, w: f32, d: f32, h: f32, color: Color32) -> Pos2 {
        self.prism(
            p,
            w,
            d,
            h,
            [
                mix(color, rgb(0xfff3d9), 0.23),
                mix(color, rgb(0x101738), 0.44),
                color,
            ],
        )
    }

    pub fn shadow(&mut self, p: Pos2, w: f32, d: f32, length: f32) {
        let [a, _, f, l] = footprint(p, w, d);
        let slant = vec2(-length, length * 0.32);
        let shadow = rgb(0x081531).gamma_multiply(0.36);
        self.quad([l, f, f + slant, l + slant], shadow);
        self.quad([a, l, l + slant, a + slant], shadow);
    }

    pub fn register(
        &mut self,
        p: Pos2,
        width: f32,
        height: f32,
        lot: Option<usize>,
        accent: Color32,
    ) -> &mut Hit {
        let [back, right, front, left] = footprint(p, width, width);
        self.hits.push(Hit {
            lot,
            accent,
            beacon: None,
            hull: [
                up(back, height),
                up(right, height),
                right,
                front,
                left,
                up(left, height),
            ],
        });
        self.hits.last_mut().unwrap()
    }
}
