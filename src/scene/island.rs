use super::{paint::*, towers::SITES};
use crate::model::{City, LOTS, Motion};
use pulse_ui::egui::{Color32, Pos2, Vec2, vec2};
use std::{
    f32::consts::{PI, TAU},
    time::Instant,
};

impl Canvas {
    pub(super) fn island(&mut self, motion: &Motion, city: &City, district: usize, now: Instant) {
        self.seawall();
        self.streets();
        self.cars(motion);
        for depth in -4..=4 {
            for x in -2..=2 {
                let y = depth - x;
                if !(-2..=2).contains(&y) {
                    continue;
                }
                let p = iso(x as f32 * BLOCK, y as f32 * BLOCK, 0.);
                let walkway = self.tint(0x586686, 0xe4d4bd);
                let p = self.prism(
                    p,
                    61.,
                    61.,
                    3.,
                    [
                        walkway,
                        self.tint(0x353c57, 0x9c8d85),
                        self.tint(0x697086, 0xb7b5a8),
                    ],
                );
                let lot = SITES
                    .iter()
                    .position(|&site| site == (x, y))
                    .map(|i| i + district * LOTS);
                let tenant = lot.and_then(|i| city.lookup(i).map(|b| (i, b)));
                let seed = ((x + 2) * 5 + y + 3) as u32;
                if let Some((index, b)) = tenant {
                    self.tower(p, index, b, motion, now);
                } else {
                    self.neighborhood(p, x, y, seed);
                }
                if (x, y) != (2, 1) {
                    self.tree(
                        at(p, -24., 23., 0.),
                        0.78 + noise(seed * 718) * 0.4,
                        seed % 4 == 0,
                    );
                    self.tree(
                        at(p, 24., -23., 0.),
                        0.67 + noise(seed * 31) * 0.34,
                        seed % 5 == 2,
                    );
                }
                let light = at(p, 26., 26., 0.);
                self.line(light, up(light, 13.), 1.3, self.tint(0x314060, 0x5b5b6d));
                self.dash(up(light, 13.), 4.7, 2.3, self.tint(0x8092ae, 0x716563));
                self.lamp(up(light, 12.), 1.65, rgb(0xffc466));
            }
        }
        self.harbor();
    }

    fn seawall(&mut self) {
        let base = iso(0., 0., WATER);
        for (grow, shade) in [(47., 0.06), (27., 0.12), (12., 0.22), (3., 0.42)] {
            let width = 448. + grow;
            self.tile(base, width, width, rgb(0x091b34).gamma_multiply(shade));
        }
        let wall = self.tint(0x23304d, 0x51778a);
        let border = self.tint(0x57668a, 0xdaceaf);
        let right = self.tint(0x3f4166, 0x8f9d9a);
        let deep = self.tint(0x0e1e3b, 0x34506e);
        self.prism(base, 446., 446., 17., [border, wall, right]);
        for side in [-1., 1.] {
            let start = base + vec2(side * 446., 0.);
            let step = vec2(-side, RISE);
            for i in 0..28 {
                let p = start + step * (i as f32 * 15.9 + 8.);
                self.line(p, up(p, 16.), 1.2, deep.gamma_multiply(0.8));
                if i % 3 == 0 {
                    self.block(up(p, 1.), 3.8, 3.8, 17., wall);
                    self.lamp(up(p, 13.), 1.3, rgb(0xffab64));
                }
                let shimmer = phase(self.time * 1.6 + i as f32 * 2.);
                self.dash(
                    up(p, -1.5 - shimmer * 3.),
                    7. + shimmer * 12.,
                    1.3,
                    rgb(0x8af3ed).gamma_multiply(0.21 + shimmer * 0.25),
                );
                let glow = if i % 3 == 0 {
                    rgb(0xffba81)
                } else {
                    rgb(0x81cfff)
                };
                self.glow(
                    up(p, -12.),
                    6.,
                    9. + shimmer * 28.,
                    glow.gamma_multiply(0.4),
                );
            }
        }
        self.prism(up(base, 16.), 449., 449., 3., [border, wall, border]);
        self.tile(Pos2::ZERO, 432., 432., self.tint(0x273450, 0x52657a));
    }

    fn streets(&mut self) {
        let paint = self.tint(0x8d9ab2, 0xf2e4bd);
        for road in 0..=5 {
            let lane = BLOCK * (road as f32 - 2.5);
            for axis in [false, true] {
                let road_point = |i: f32, offset: f32| {
                    if axis {
                        iso(i, lane + offset, 0.)
                    } else {
                        iso(lane + offset, i, 0.)
                    }
                };
                for block in 0..5 {
                    let t = (block as f32 - 2.) * BLOCK;
                    for i in -2..=2 {
                        let center = t + i as f32 * 9.;
                        self.line(
                            road_point(center - 2., 0.),
                            road_point(center + 2., 0.),
                            0.95,
                            paint,
                        );
                    }
                    for side in [-1., 1.] {
                        for n in -2..=2 {
                            let offset = n as f32 * 2.9;
                            self.line(
                                road_point(t + side * 26., offset),
                                road_point(t + side * 30., offset),
                                1.4,
                                paint,
                            );
                        }
                    }
                }
            }
        }
    }

    fn neighborhood(&mut self, p: Pos2, x: i32, y: i32, seed: u32) {
        match (x, y) {
            (-2, 2) => self.station(p),
            (2, -2) => self.wheel(p),
            (0, 0) => self.fountain(p),
            (2, 1) => self.market(p),
            (2, 2) | (-2, 0) => self.glasshouse(p),
            (0, 2) | (1, -2) | (-1, 0) | (1, 2) => self.park(p, seed),
            (-2, 1) | (0, -1) => self.pavilion(p),
            (2, 0) | (-1, 2) => self.depot(p),
            (1, 1) => self.cinema(p),
            _ => {
                let height = match x + y {
                    -4..=-2 => 47. + noise(seed) * 45.,
                    -1..=0 => 34. + noise(seed) * 25.,
                    _ => 16. + noise(seed) * 19.,
                };
                let accent =
                    [0xff805b, 0xf8b557, 0x5ac4b2, 0xb0a8ed, 0xf17979][(seed as usize * 7 + 3) % 5];
                let color = mix(self.tint(0x9c8ca2, 0xffedcc), rgb(accent), 0.46);
                self.shadow(p, 42., 42., 11.);
                self.row_house(p, 40., height, color, seed);
                self.register(p, 40., height + 9., None, color);
            }
        }
    }

    fn pavilion(&mut self, p: Pos2) {
        self.lawn(p);
        let jade = self.tint(0x326985, 0x249287);
        let wood = self.tint(0x86485b, 0xd7553d);
        let trim = self.tint(0xffb260, 0xffdd84);
        let mut deck = self.block(p, 40., 40., 4., self.tint(0x646781, 0xc9b999));
        for tier in 0..3 {
            let w = 30. - 6. * tier as f32;
            let top = self.block(deck, w, w, 13., wood);
            let [_, r, f, l] = footprint(top, w, w);
            for edge in [l, r] {
                for i in 1..5 {
                    let post = edge.lerp(f, i as f32 * 0.2);
                    self.line(up(post, -4.), up(post, -10.), w * 0.12, trim);
                }
                self.lamp(up(edge, -7.), 2., rgb(0xff7c3b));
            }
            let [_, r, f, l] = footprint(top, w + 13., w + 13.);
            let ridge = up(top, 14.);
            self.tri(l, up(f, -4.), ridge, mix(jade, rgb(0x112b49), 0.39));
            self.tri(r, up(f, -4.), ridge, jade);
            for edge in [l, r] {
                self.line(edge, up(f, -4.), 1.5, trim);
                self.line(edge, up(edge, 4.), 1.5, trim);
            }
            deck = up(top, 11.);
        }
        self.line(deck, up(deck, 12.), 1.5, trim);
        self.ellipse(up(deck, 7.), 2.5, 2.5, trim);
        self.register(p, 35., 69., None, trim);
    }

    fn depot(&mut self, p: Pos2) {
        let panel = self.tint(0x6884a0, 0xe9e8d6);
        let shade = self.tint(0x1b3556, 0x356195);
        let trim = self.tint(0xffc465, 0xffad53);
        for (x, y, h) in [(-11., -5., 22.), (11., 0., 16.)] {
            let floor = at(p, x, y, 0.);
            let top = self.block(floor, 20., 36., h, panel);
            let [b, r, f, l] = footprint(top, 21., 38.);
            let near = at(top, 0., 19., 8.);
            let far = at(top, 0., -19., 8.);
            self.quad([l, b, far, near], shade);
            self.quad([near, far, r, f], mix(shade, panel, 0.32));
            self.tri(l, near, f, panel);
            for i in 1..8 {
                let t = i as f32 / 8.;
                self.line(
                    near.lerp(far, t),
                    f.lerp(r, t),
                    1.,
                    panel.gamma_multiply(0.5),
                );
            }
            for i in 0..5 {
                let stripe = f.lerp(r, 0.11 + i as f32 * 0.19);
                self.line(up(stripe, -3.), up(stripe, -8.), 4., trim);
            }
            let entrance = at(floor, 0., 18., 0.);
            self.line(entrance, up(entrance, 11.), 12., shade);
            self.dash(up(entrance, 10.), 11., 1.2, trim);
        }
        self.register(p, 37., 25., None, panel);
    }

    fn cinema(&mut self, p: Pos2) {
        let navy = self.tint(0x272547, 0x485279);
        let peach = self.tint(0xd56582, 0xf27d70);
        let gold = self.tint(0xffc473, 0xffeb96);
        let main = self.block(p, 39., 39., 27., navy);
        let roof = self.block(main, 42., 42., 3., peach);
        self.tile(roof, 36., 36., navy);
        self.block(roof, 12., 17., 5., self.tint(0x655375, 0x98969d));
        let [_, r, f, l] = footprint(main, 39., 39.);
        for outer in [l, r] {
            for i in 1..6 {
                let light = outer.lerp(f, i as f32 / 6.);
                self.line(up(light, -3.), up(light, -14.), 2.2, peach);
                self.line(up(light, -17.), up(light, -26.), 4., gold);
            }
            self.line(up(outer, -13.), up(f, -13.), 2., gold);
        }
        let marquee = self.block(at(p, 17., 17., 9.), 21., 21., 6., peach);
        for i in -4..=4 {
            let bulb = marquee + vec2(i as f32 * 4., 12. - (i as f32 * 1.83).abs());
            self.ellipse(bulb, 1.1, 1.1, gold);
        }
        let fin = self.block(at(p, 14., 14., 15.), 9., 9., 31., peach);
        for x in [-5., 0., 5.] {
            self.line(fin + vec2(x, 1.), fin + vec2(x, 27.), 1., gold);
        }
        self.lamp(fin, 3., gold);
        self.register(p, 39., 29., None, peach);
    }

    fn row_house(&mut self, p: Pos2, width: f32, h: f32, color: Color32, seed: u32) {
        let frame = self.tint(0x595c83, 0xffe5be);
        let dark = self.tint(0x1d2845, 0x3e687f);
        let cap = self.block(p, width, width, h, color);
        let [_, r, f, l] = footprint(p, width, width);
        let rows = (h / 11.).floor() as u32;
        for (side, start) in [l, r].into_iter().enumerate() {
            let span = f - start;
            for row in 0..rows {
                let z = h * row as f32 / rows as f32;
                let a = up(start, z);
                self.line(a, up(f, z), 2., frame);
                let count = if width > 32. { 4 } else { 2 };
                for column in 0..count {
                    let post = (column as f32 + 0.5) / count as f32;
                    let middle = up(a + span * post, if row == 0 { 5. } else { 6. });
                    let light = if noise(seed * 71 + row * 92 + column * 43 + side as u32)
                        > self.light * 0.86
                    {
                        self.tint(0xffb766, 0xffd576)
                    } else {
                        dark
                    };
                    self.line(up(middle, -3.4), up(middle, 3.4), 5.9, dark);
                    self.line(up(middle, -2.8), up(middle, 2.8), 4.1, light);
                    self.dash(middle, 1., 5.6, dark.gamma_multiply(0.65));
                }
            }
            for i in 0..10 {
                let a = up(start + span * (i as f32 / 10.), 10.);
                let b = a + span * 0.105;
                let drop = vec2(if side == 0 { -4. } else { 4. }, 4.);
                let color = if i % 2 == 0 {
                    self.tint(0xff8054, 0xf15a50)
                } else {
                    self.tint(0xffc988, 0xfff8d7)
                };
                self.quad([a, b, b + drop, a + drop], color);
            }
        }
        let roof_color = if seed.is_multiple_of(3) {
            self.tint(0x438585, 0x40a593)
        } else {
            self.tint(0xb65365, 0xf3764e)
        };
        let top = self.block(cap, width + 3., width + 3., 2., frame);
        let [b, r, f, l] = footprint(top, width + 4., width + 4.);
        let ridge = up(top, 13.);
        self.tri(b, l, ridge, roof_color);
        self.tri(b, r, ridge, mix(roof_color, frame, 0.21));
        self.tri(l, f, ridge, mix(roof_color, dark, 0.36));
        self.tri(f, r, ridge, roof_color);
        self.line(ridge, f, 1.3, frame);
        self.block(at(top, -8., 6., 6.), 5., 6., 11., dark);
        if seed % 3 == 1 {
            for i in 0..4 {
                let drift = (self.time * 0.34 + i as f32 / 4.) % 1.;
                self.ellipse(
                    at(top, -12. + drift * 9., 1., 21. + drift * 24.),
                    2. + drift * 7.,
                    3. + drift * 2.,
                    Color32::WHITE.gamma_multiply(0.3 * (1. - drift)),
                );
            }
        }
    }

    pub(super) fn tree(&mut self, p: Pos2, scale: f32, blossom: bool) {
        let bark = self.tint(0x402e51, 0x7d5743);
        let shade = if blossom {
            self.tint(0x9b487a, 0xca5377)
        } else {
            self.tint(0x164458, 0x13775e)
        };
        let mid = if blossom {
            self.tint(0xe37b9a, 0xff8b97)
        } else {
            self.tint(0x217065, 0x32ac71)
        };
        let light = if blossom {
            self.tint(0xffb597, 0xffd0bd)
        } else {
            self.tint(0x49b482, 0xaee16c)
        };
        self.ellipse(
            p + vec2(-3., 1.),
            9. * scale,
            3.4 * scale,
            rgb(0x10203c).gamma_multiply(0.28),
        );
        self.line(p, up(p, 13. * scale), 2.5 * scale, bark);
        let crown = up(p, 14. * scale);
        let points = [
            (-8., 2.),
            (-5., -7.),
            (1., -11.),
            (7., -5.),
            (8., 2.),
            (1., 7.),
            (-4., 6.),
        ];
        let [a, b, c, d, e, f, g] = points.map(|(x, y)| crown + vec2(x, y) * scale);
        self.quad([a, b, crown, g], shade);
        self.tri(b, c, crown, mid);
        self.quad([c, d, e, crown], light);
        self.tri(e, f, crown, mid);
        self.tri(f, g, crown, shade);
        self.tri(b, c, d, light);
        if blossom {
            self.ellipse(
                crown + vec2(-4., -3.) * scale,
                4.8 * scale,
                4.1 * scale,
                mid,
            );
            self.ellipse(
                crown + vec2(2., -6.) * scale,
                4.2 * scale,
                4.1 * scale,
                light,
            );
        }
    }

    fn lawn(&mut self, p: Pos2) {
        self.tile(p, 54., 54., self.tint(0x29695e, 0x6dc67e));
        self.tile(p, 49., 49., self.tint(0x398572, 0x9dd574));
    }

    fn park(&mut self, p: Pos2, seed: u32) {
        self.lawn(p);
        self.tile(p, 53., 8., self.tint(0x8b8781, 0xf2d797));
        self.tile(p, 8., 53., self.tint(0x8b8781, 0xf2d797));
        for (i, (x, y)) in [
            (-15., -15.),
            (0., -12.),
            (-19., 0.),
            (13., -10.),
            (-10., 15.),
            (15., 15.),
        ]
        .into_iter()
        .enumerate()
        {
            self.tree(
                at(p, x, y, 0.),
                0.9 + 0.62 * noise(seed * 51 + i as u32),
                i % 3 == 0,
            );
        }
        for x in [-7., 7.] {
            self.block(at(p, x, 4., 0.), 3., 8., 3., rgb(0xc88556));
        }
    }

    fn glasshouse(&mut self, p: Pos2) {
        self.lawn(p);
        let bright = self.tint(0x8fe6ca, 0xfff1b7);
        let water = self.tint(0x298381, 0x2daba1);
        let roof = self.block(p, 38., 36., 9., water);
        let [_, r, f, l] = footprint(roof, 38., 36.);
        for edge in [l, r] {
            for i in 0..7 {
                let a = edge + (f - edge) * (i as f32 / 7.);
                self.line(a, up(a, -9.), 1.2, bright);
            }
        }
        let rad = 32.;
        for i in 0..=28 {
            let a = PI * i as f32 / 28.;
            let dir = vec2(a.cos(), -a.sin());
            let to = roof + dir * rad;
            if i != 28 {
                let next = roof + Vec2::angled(-a - PI / 28.) * rad;
                self.tri(
                    roof,
                    to,
                    next,
                    mix(water, bright, if i % 4 == 0 { 0.48 } else { 0.18 }),
                );
            }
            if i % 4 == 0 {
                self.line(roof, to, 1.5, bright);
            }
        }
        self.line(l, f, 1.7, bright);
        self.line(f, r, 1.7, bright);
        self.ellipse(roof, rad, 9., water);
        self.ellipse(up(roof, 1.), rad - 2., 8., mix(water, bright, 0.54));
        self.line(l, r, 2., bright);
        self.register(p, 38., 31., None, water);
    }

    fn fountain(&mut self, p: Pos2) {
        self.lawn(p);
        let pale = self.tint(0xb8def9, 0xeaffde);
        let aqua = self.tint(0x63ebec, 0x43c4d4);
        let stone = self.tint(0x6e80a0, 0xffdfae);
        self.tile(p, 57., 10., stone);
        self.tile(p, 10., 57., stone);
        self.ellipse(p, 28., 13., stone);
        self.ellipse(up(p, 3.), 28., 13., pale);
        self.ellipse(up(p, 3.), 24., 11., aqua);
        self.ellipse(up(p, 3.), 21., 9., self.tint(0x2799c7, 0x29b2c6));
        self.line(p, up(p, 17.), 5., stone);
        self.ellipse(up(p, 15.), 10., 4., pale);
        self.ellipse(up(p, 16.), 9., 3., aqua);
        for i in 0..10 {
            let angle = i as f32 * TAU * 0.1;
            let radius = Vec2::angled(angle) * vec2(20., 8.);
            let mut last = up(p, 16.);
            for k in 1..=6 {
                let t = k as f32 / 6.;
                let height = 16. + 22. * t - 35. * t * t;
                let point = up(p + radius * t, height);
                self.line(last, point, 0.8, pale.gamma_multiply(0.66));
                last = point;
            }
            let t = (self.time * 0.97 + angle) % 1.;
            self.ellipse(
                up(p + radius * t, 16. + 22. * t - 35. * t * t),
                1.4,
                1.4,
                pale,
            );
        }
        self.lamp(up(p, 22.), 2., pale);
    }

    fn wheel(&mut self, p: Pos2) {
        let rim = self.tint(0xffbf9a, 0xffedae);
        let steel = self.tint(0x945472, 0xdd584c);
        let center = up(p, 52.);
        self.block(p, 46., 38., 6., steel);
        for x in [-22., 22.] {
            self.line(p + vec2(x, -6.), center, 5., steel);
            self.line(p + vec2(x, -6.), center, 1.7, rim);
        }
        let arm = |a| Vec2::angled(a) * vec2(39., 43.);
        for i in 0..48 {
            let angle = self.time * 0.17 + i as f32 * TAU / 48.;
            let a = arm(angle);
            let b = arm(angle + TAU / 48.);
            self.line(center + a, center + b, 3., steel);
            self.line(center + a * 0.93, center + b * 0.93, 1.2, rim);
            if i % 4 == 0 {
                self.line(center, center + a, 1.1, rim);
                self.line(center + a * 0.6, center + b, 1., steel);
            }
        }
        for i in 0..12 {
            let angle = self.time * 0.17 + i as f32 * TAU / 12.;
            let cabin = center + arm(angle) + vec2(0., 4.);
            let color = rgb([0xff6875, 0xffb642, 0x66f9dc, 0xb692fc][i % 4]);
            self.dash(cabin, 9., 9., steel);
            self.dash(cabin, 7., 8., color);
            self.dash(up(cabin, 1.), 6., 3.2, self.tint(0xffe596, 0x34537a));
            self.lamp(up(cabin, 5.), 1.6, color);
        }
        self.ellipse(center, 7., 7., steel);
        self.lamp(center, 4., rim);
        self.register(p, 38., 82., None, steel);
    }

    fn station(&mut self, p: Pos2) {
        let pale = self.tint(0xbe9b8f, 0xffd99e);
        let roof = self.tint(0x385576, 0x366d8a);
        self.row_house(p, 41., 28., pale, 7);
        let clock = self.block(
            at(p, -4., -5., 0.),
            22.,
            22.,
            73.,
            self.tint(0xae6662, 0xe88d61),
        );
        let [_, right, front, left] = footprint(clock, 22., 22.);
        for edge in [left, right] {
            for y in [23., 26., 51., 65.] {
                self.line(up(edge, -y), up(front, -y), 1.8, pale);
            }
            for column in 1..=3 {
                let v = edge.lerp(front, column as f32 * 0.25);
                self.line(up(v, -30.), up(v, -47.), 3.8, roof);
                self.line(up(v, -31.), up(v, -45.), 1.7, rgb(0xffdf92));
            }
            let door = edge.lerp(front, 0.5);
            self.line(up(door, -56.), up(door, -72.), 10., roof);
            self.line(up(door, -57.), up(door, -71.), 6., pale);
        }
        let crown = self.block(clock, 24., 24., 4., pale);
        let [_, r, f, l] = footprint(crown, 27., 27.);
        self.tri(l, f, up(crown, 28.), roof);
        self.tri(f, r, up(crown, 28.), mix(roof, pale, 0.34));
        self.line(up(crown, 28.), up(crown, 41.), 1.5, roof);
        self.tri(
            up(crown, 41.),
            up(crown, 34.),
            up(crown, 36.) + vec2(11. + 3. * phase(self.time * 3.), 1.),
            rgb(0xff624c),
        );
        for side in [-1., 1.] {
            let face = clock + vec2(side * 11., 18.);
            self.ellipse(face, 8., 9., roof);
            self.ellipse(face, 7., 8., rgb(0xffe5ae));
            for (speed, length) in [(0.1, 6.), (0.0083, 4.)] {
                self.line(
                    face,
                    face + Vec2::angled(self.time * speed - length) * length,
                    1.2,
                    roof,
                );
            }
        }
        self.register(p, 29., 91., None, roof);
    }

    fn market(&mut self, p: Pos2) {
        let wood = self.tint(0x7c5068, 0xbe8161);
        let stone = self.tint(0xaaa6b7, 0xffdfba);
        for (i, (x, y)) in [(-13., -12.), (12., -12.), (-13., 13.), (12., 13.)]
            .into_iter()
            .enumerate()
        {
            let booth = at(p, x, y, 0.);
            self.block(booth, 15., 17., 6., wood);
            for edge in footprint(booth, 14., 14.) {
                self.line(edge, up(edge, 15.), 1.4, wood);
            }
            let accent = [0xfb8161, 0x42c8b8, 0xffc86c, 0xe84d6d][i];
            let canopy = up(booth, 15.);
            for strip in 0..5 {
                let center = at(canopy, (strip as f32 - 2.) * 4., 0., 0.);
                self.block(
                    center,
                    4.,
                    20.,
                    2.5,
                    if strip % 2 == 0 { rgb(accent) } else { stone },
                );
            }
            self.lamp(at(booth, 7., 7., 11.), 1.4, rgb(0xffd370));
        }
    }
}
