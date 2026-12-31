#[path = r"..\..\..\src\scene\island.rs"]
mod island;
#[path = r"..\..\..\src\scene\paint.rs"]
mod paint;
#[path = r"..\..\..\src\scene\sky.rs"]
mod sky;
#[path = r"..\..\..\src\scene\towers.rs"]
mod towers;
#[path = r"..\..\..\src\scene\transport.rs"]
mod transport;

use crate::model::{City, Motion};
use anyhow::{Result, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use ecolor::Color32;
use emath::{Pos2, Rect, pos2, vec2};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Instant;

pub struct Hit {
    pub lot: Option<usize>,
    pub hull: [Pos2; 6],
    pub accent: Color32,
    pub beacon: Option<Pos2>,
}

pub struct Raster {
    pub district: usize,
    pub hits: Vec<Hit>,
    pub pixels: Vec<[u8; 4]>,
}

impl Raster {
    pub fn pick(&self, p: Pos2) -> Option<usize> {
        // Opaque scenery with no resident still occludes towers behind it.
        self.hits
            .iter()
            .rev()
            .find(|hit| {
                hit.beacon.is_some_and(|b| b.distance_sq(p) < 81.)
                    || hit.hull.iter().enumerate().all(|(i, a)| {
                        let edge = hit.hull[(i + 1) % hit.hull.len()] - *a;
                        edge.rot90().dot(p - *a) <= 0.01
                    })
            })?
            .lot
    }
}

#[derive(Clone, Copy)]
struct Projection {
    bounds: Rect,
}

#[derive(Clone, Copy)]
struct Vertex {
    pos: Pos2,
    color: Color32,
}

#[derive(Default)]
pub struct Mesh {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
}

impl Mesh {
    fn reserve_vertices(&mut self, n: usize) {
        self.vertices.reserve(n);
    }
    fn reserve_triangles(&mut self, n: usize) {
        self.indices.reserve(n * 3);
    }
    fn colored_vertex(&mut self, pos: Pos2, color: Color32) {
        self.vertices.push(Vertex { pos, color });
    }
    fn add_triangle(&mut self, a: u32, b: u32, c: u32) {
        self.indices.extend([a, b, c]);
    }
    fn add_colored_rect(&mut self, r: Rect, color: Color32) {
        let i = self.vertices.len() as u32;
        for p in [
            r.left_top(),
            r.right_top(),
            r.right_bottom(),
            r.left_bottom(),
        ] {
            self.colored_vertex(p, color);
        }
        self.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    }

    // Barycentric interpolation retains the harbor's gradients and premultiplied
    // glows. Emit opaque BGRA directly in WriteableBitmap byte order.
    fn raster(&self, w: usize, h: usize) -> Vec<[u8; 4]> {
        let mut output = vec![[0, 0, 0, 255]; w * h];
        for tri in self.indices.as_chunks::<3>().0 {
            let [a, b, c] = tri.map(|i| self.vertices[i as usize]);
            let lo = a.pos.min(b.pos.min(c.pos));
            let hi = a.pos.max(b.pos.max(c.pos));
            let left = lo.x as usize;
            let right = (hi.x.ceil() as usize).min(w);
            let top = lo.y as usize;
            let bottom = (hi.y.ceil() as usize).min(h);
            if left >= right || top >= bottom {
                continue;
            }
            let u = b.pos - a.pos;
            let v = c.pos - a.pos;
            let det = u.x * v.y - u.y * v.x;
            if det.abs() < 0.00001 {
                continue;
            }
            let ds = v.y / det;
            let dt = -u.y / det;
            let solid = (a.color == b.color && b.color == c.color && a.color.a() == 255)
                .then(|| [a.color.b(), a.color.g(), a.color.r(), 255]);
            for y in top..bottom {
                let p = pos2(left as f32 + 0.5, y as f32 + 0.5) - a.pos;
                let mut s = (p.x * v.y - p.y * v.x) / det;
                let mut t = (p.y * u.x - p.x * u.y) / det;
                for pixel in &mut output[y * w + left..y * w + right] {
                    if s >= -0.00001 && t >= -0.00001 && s + t <= 1.00001 {
                        if let Some(color) = solid {
                            *pixel = color;
                        } else {
                            let channel = |i| {
                                (1. - s - t) * a.color[i] as f32
                                    + s * b.color[i] as f32
                                    + t * c.color[i] as f32
                            };
                            let remain = 1. - channel(3) / 255.;
                            for (i, p) in pixel[..3].iter_mut().enumerate() {
                                *p = (channel(2 - i) + remain * *p as f32) as u8;
                            }
                        }
                    }
                    s += ds;
                    t += dt;
                }
            }
        }
        output
    }
}

#[derive(Deserialize, Clone, Copy)]
pub struct Camera {
    pub width: usize,
    pub height: usize,
    pub zoom: f32,
    pub pan: [f32; 2],
    pub district: usize,
}

impl Camera {
    pub fn raster(self, city: &City, motion: &Motion, now: Instant) -> Result<Raster> {
        let (width, height) = (self.width, self.height);
        ensure!(
            (1..=1400).contains(&width)
                && (1..=1100).contains(&height)
                && width * height <= 950_000,
            "Choose a smaller city viewport."
        );
        ensure!(
            (0.72..=3.8).contains(&self.zoom) && self.pan.iter().all(|v| v.abs() <= 500.),
            "Invalid camera."
        );
        let size = vec2(width as f32, height as f32);
        let scale = (size.x / 1060.).min(size.y / 712.) * self.zoom;
        let origin = size * vec2(0.5, 0.585) + vec2(self.pan[0], self.pan[1]) * scale;
        let projection = Projection {
            bounds: Rect::from_min_max(
                (-origin / scale).to_pos2(),
                ((size - origin) / scale).to_pos2(),
            ),
        };
        let district = self.district.min(city.districts() - 1);
        let mut canvas = paint::Canvas::new(projection, motion.time, motion.daylight);
        canvas.backdrop();
        canvas.ships(motion);
        canvas.island(motion, city, district, now);
        canvas.railway(motion);
        canvas.vignette();
        let project = |p: Pos2| (p.to_vec2() * scale + origin).to_pos2();
        for v in &mut canvas.mesh.vertices {
            v.pos = project(v.pos);
        }
        for hit in &mut canvas.hits {
            hit.hull = hit.hull.map(project);
            hit.beacon = hit.beacon.map(project);
        }
        Ok(Raster {
            district,
            hits: canvas.hits,
            pixels: canvas.mesh.raster(width, height),
        })
    }

    pub fn draw(self, city: &City, motion: &Motion, now: Instant) -> Result<Value> {
        let Raster {
            district,
            hits,
            pixels,
        } = self.raster(city, motion, now)?;
        let point = <[f32; 2]>::from;
        let hits = hits
            .into_iter()
            .map(|h| {
                json!({"lot":h.lot,"hull":h.hull.map(point),
            "beacon":h.beacon.map(point),"accent":[h.accent.r(),h.accent.g(),h.accent.b()]})
            })
            .collect::<Vec<_>>();
        Ok(
            json!({"width":self.width,"height":self.height,"district":district,"hits":hits,"pixels":STANDARD.encode(pixels.as_flattened())}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{LOTS, Light, Signals, population};

    fn camera() -> Camera {
        Camera {
            width: 340,
            height: 228,
            zoom: 1.,
            pan: [0., 0.],
            district: 0,
        }
    }

    #[test]
    fn projected_pick_targets_respect_nonresidential_occlusion() -> Result<()> {
        let mut city = City::default();
        let now = Instant::now();
        city.update(Some(population(1)), Signals::default(), now);
        let mut raster = camera().raster(&city, &Motion::default(), now)?;
        let tower = raster.hits.iter().find(|hit| hit.lot == Some(0)).unwrap();
        let point = tower.beacon.unwrap();
        assert_eq!(raster.pick(point), Some(0));
        raster.hits.push(Hit {
            lot: None,
            hull: tower.hull,
            beacon: tower.beacon,
            accent: tower.accent,
        });
        assert_eq!(raster.pick(point), None);
        Ok(())
    }

    #[test]
    fn same_residents_draw_different_skies_and_district_hits_are_in_order() -> Result<()> {
        let mut city = City::default();
        let now = Instant::now();
        city.update(Some(population(LOTS + 1)), Signals::default(), now);
        let render = |light| {
            let mut motion = Motion::default();
            motion.advance(city.signals, light, 0.);
            let frame = camera().draw(&city, &motion, now).unwrap();
            let bytes = STANDARD.decode(frame["pixels"].as_str().unwrap()).unwrap();
            bytes.into_iter().map(u64::from).sum::<u64>()
        };
        assert!(render(Light::Day) > render(Light::Night));
        let mut other = camera();
        other.district = 1;
        let frame = other.draw(&city, &Motion::default(), now)?;
        let lots = frame["hits"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|h| h["lot"].as_u64())
            .collect::<Vec<_>>();
        assert_eq!(lots, [LOTS as u64]);
        Ok(())
    }

    #[test]
    fn pan_moves_pick_targets_with_the_raster_and_invalid_sizes_fail() -> Result<()> {
        let mut city = City::default();
        let now = Instant::now();
        city.update(Some(population(1)), Signals::default(), now);
        let anchor = |cam: Camera| {
            let frame = cam.draw(&city, &Motion::default(), now).unwrap();
            frame["hits"]
                .as_array()
                .unwrap()
                .iter()
                .find(|h| h["lot"] == 0)
                .unwrap()["beacon"][0]
                .as_f64()
                .unwrap()
        };
        let mut cam = camera();
        let before = anchor(cam);
        cam.pan[0] = 100.;
        assert!((anchor(cam) - before - 32.).abs() < 0.1);
        cam.width = usize::MAX;
        assert!(cam.draw(&city, &Motion::default(), now).is_err());
        Ok(())
    }
}
