use super::paint::*;
use crate::model::Motion;
use pulse_ui::egui::{Color32, Pos2, vec2};

const CARGO: [u32; 7] = [
    0xfc684f, 0xf3bb53, 0x4595cb, 0x53d6b9, 0xee7a78, 0xffe19a, 0x8187d7,
];

impl Canvas {
    pub(super) fn cars(&mut self, motion: &Motion) {
        if motion.cars < 0.0001 {
            return;
        }
        let count = 1 + (motion.cars.sqrt() * 32.) as u32;
        for i in 0..count {
            let outside = i < 5;
            let blocks = if outside { 5 } else { 1 + i % 4 };
            let lane = if i % 2 == 0 { 4.4 } else { -4.4 };
            let start_x = -205. + (i * 7 % (6 - blocks)) as f32 * BLOCK - lane;
            let start_y = -205. + (i * 11 % (6 - blocks)) as f32 * BLOCK - lane;
            let length = BLOCK * blocks as f32 + 2. * lane;
            let direction = lane.signum();
            let laps = if outside { 1. } else { 2. };
            let progress =
                (direction * motion.road_distance / 410. * 4. * laps + 2.35 + i as f32 * 1.597)
                    .rem_euclid(4.);
            let t = progress.fract() * length;
            let (x, y, axis, sign) = match progress as i32 {
                0 => (t, 0., true, 1.),
                1 => (length, t, false, 1.),
                2 => (length - t, length, true, -1.),
                _ => (0., length - t, false, -1.),
            };
            let p = iso(start_x + x, start_y + y, 0.1);
            let color = rgb(CARGO[i as usize % CARGO.len()]);
            let head = sign * direction;
            let offset = |x, y, z| {
                if axis {
                    at(p, x * head, y, z)
                } else {
                    at(p, y, x * head, z)
                }
            };
            let (w, d) = if axis { (11., 5.) } else { (5., 11.) };
            self.tile(p, w + 1., d + 1., self.tint(0x14182d, 0x354356));
            self.block(p, w, d, 3.3, color);
            let roof = self.block(
                offset(-0.4, 0., 3.3),
                w * 0.71,
                d * 0.71,
                2.5,
                self.tint(0x1c3349, 0x52718d),
            );
            self.tile(roof, w * 0.48, d * 0.48, color);
            self.tri(
                offset(5., 0., 2.),
                offset(17., -4., 0.),
                offset(17., 4., 0.),
                rgb(0xffda8a).gamma_multiply(0.24 * (1. - self.light)),
            );
            for side in [-1.65, 1.65] {
                self.lamp(offset(5.5, side, 2.), 0.87, rgb(0xfff2ac));
                self.dash(offset(-5.5, side, 2.), 1.5, 1.3, rgb(0xff514c));
            }
        }
    }

    pub(super) fn ships(&mut self, motion: &Motion) {
        if motion.cargo < 0.0001 {
            return;
        }
        let count = 1 + (motion.cargo * 3.).min(2.) as usize;
        for i in 0..count {
            let voyage = (motion.sea_distance + 286. + 164. * i as f32) % 440.;
            let y = voyage - 262.;
            let p = iso(328. + i as f32 * 79., y, WATER);
            let p = up(p, phase(self.time * 1.15 + i as f32) * 2.);
            let first = self.mesh.vertices.len();
            self.ship(p, i);
            let fade = (voyage.min(440. - voyage) / 24.).min(1.);
            if fade < 1. {
                for vertex in &mut self.mesh.vertices[first..] {
                    vertex.color = vertex.color.gamma_multiply(fade);
                }
            }
        }
    }

    fn ship(&mut self, p: Pos2, index: usize) {
        let dark = self.tint(0x0d1936, 0x213754);
        let white = self.tint(0xb0bcd7, 0xfff3db);
        let hull = rgb(0xd84e49);
        let foam = self.tint(0x92cee1, 0xd3fbef);
        self.ellipse(p + vec2(-1., 4.), 44., 13., dark.gamma_multiply(0.24));
        for side in [-1., 1.] {
            let a = at(p, side * 13., -30., 0.);
            let b = at(p, side * 28., -100., 0.);
            self.corners(
                [a, a + vec2(4., 2.), b + vec2(14., 4.), b],
                [
                    foam.gamma_multiply(0.53),
                    foam.gamma_multiply(0.36),
                    Color32::TRANSPARENT,
                    Color32::TRANSPARENT,
                ],
            );
            for i in 0..14 {
                let d = (self.time * 13. + 7.3 * i as f32) % 101.;
                let start = at(p, side * (13. + d * 0.08), 30. - d, 0.);
                self.line(
                    start,
                    start + vec2(5., -2.),
                    1.2,
                    foam.gamma_multiply(0.88 - d * 0.007),
                );
            }
        }
        self.block(p, 26., 62., 6., hull);
        let deck = self.prism(up(p, 4.), 27., 63., 8., [white, dark, dark]);
        let [_, _, front, left] = footprint(deck, 27., 63.);
        let tip = at(deck, 0., 46., 0.);
        self.tri(left, front, tip, white);
        self.quad([front, tip, up(tip, -10.), up(front, -10.)], dark);
        self.line(front, tip, 1.6, white);
        self.line(front, at(deck, 13.5, -31.5, 0.), 1.6, white);
        self.block(at(deck, 0., -22., 0.), 19., 13., 13., white);
        let bridge = self.block(
            at(deck, 0., -22., 12.),
            23.,
            14.,
            4.,
            self.tint(0xffc279, 0x365b73),
        );
        self.block(bridge, 24., 14., 1.5, white);
        let mast = at(bridge, -5., -2., 0.);
        self.line(mast, up(mast, 16.), 1.3, dark);
        self.dash(up(mast, 11.), 9., 1., white);
        self.lamp(up(mast, 16.), 1.45, rgb(0xff765f));
        self.block(at(bridge, 4., 0., 0.), 6., 6., 8., hull);
        for row in 0..3 {
            for col in 0..2 {
                let seat = at(deck, -5.8 + col as f32 * 11.8, -6. + row as f32 * 13., 0.);
                let color = rgb(CARGO[(row * 2 + col + index) % CARGO.len()]);
                let top = self.block(seat, 10.7, 12., 9., color);
                if (row + col + index) % 3 != 0 {
                    self.block(
                        top,
                        10.7,
                        12.,
                        7.,
                        rgb(CARGO[(row + col + 3) % CARGO.len()]),
                    );
                }
            }
        }
        self.lamp(up(tip, 2.), 1.5, rgb(0xffe889));
    }

    pub(super) fn harbor(&mut self) {
        let amber = rgb(0xffb654);
        let board = self.tint(0x755368, 0xbf8760);
        let rail = self.tint(0x243154, 0x566275);
        for i in 0..2 {
            let station = iso(250., -102. + i as f32 * 171., WATER);
            for offset in [-40., -10., 21., 46.] {
                self.block(at(station, 20., offset, 0.), 7., 7., 14., rail);
            }
            let dock = self.block(up(station, 10.), 55., 106., 6., board);
            for k in 0..18 {
                let y = -50. + k as f32 * 6.;
                self.line(
                    at(dock, -26., y, 0.),
                    at(dock, 26., y, 0.),
                    0.85,
                    rail.gamma_multiply(0.62),
                );
            }
            for row in 0..3 {
                for col in 0..2 {
                    let p = at(dock, -11. + col as f32 * 18., -39. + row as f32 * 11.5, 0.);
                    let index = (row * 2 + col + i * 3) % CARGO.len();
                    let cap = self.block(p, 17., 10., 8., rgb(CARGO[index]));
                    if (row + col + i) % 2 == 0 {
                        self.block(cap, 17., 10., 8., rgb(CARGO[(index + 3) % CARGO.len()]));
                    }
                }
            }
            let p = at(dock, -2., 24., 0.);
            let arm = up(p, 48.);
            for offset in [-10., 10.] {
                let foot = at(p, offset, 0., 0.);
                self.line(foot, arm, 4.3, rail);
                self.line(foot + vec2(0.7, 0.), arm, 2.6, amber);
            }
            self.line(at(p, -7., 0., 16.), at(p, 7., 0., 16.), 2., rail);
            self.block(p, 27., 9., 3., rail);
            self.block(arm, 9., 8., 7., amber);
            self.line(arm, up(arm, 23.), 3., rail);
            let end = arm + vec2(54., -15.);
            self.line(arm - vec2(13., -4.), end, 4., amber);
            self.line(up(arm, 23.), end, 1.2, rail);
            self.line(up(arm, 23.), arm - vec2(13., -4.), 1., rail);
            let cable = up(end, -21. - phase(self.time * 0.7 + i as f32) * 19.);
            self.line(end, cable, 1.3, rail);
            self.dash(cable, 5., 5., amber);
            self.lamp(up(arm, 23.), 1.5, rgb(0xff6951));
            self.register(p, 16., 46., None, amber);
        }
        self.lighthouse(iso(263., -192., WATER));
    }

    fn lighthouse(&mut self, p: Pos2) {
        let stone = self.tint(0x44527a, 0x778c8a);
        let bright = self.tint(0xe6d5c9, 0xfff4da);
        let red = self.tint(0xe25c5b, 0xff6442);
        self.ellipse(p, 40., 13., self.tint(0x61b3c4, 0x94eed8));
        let base = self.block(p, 32., 32., 11., stone);
        let mut top = self.block(base, 20., 20., 4., bright);
        for i in 0..5 {
            let span = 13. - i as f32;
            top = self.block(top, span, span, 9., if i % 2 == 0 { red } else { bright });
        }
        self.block(top, 15., 15., 3., stone);
        let bulb = up(top, 10.);
        let beam = (self.time * 0.62).sin() * 115.;
        let light = rgb(0xffdf85);
        self.gradient(
            [
                up(bulb, 2.),
                up(bulb, -2.),
                bulb + vec2(beam, 38.),
                bulb + vec2(beam, -6.),
            ],
            light.gamma_multiply(0.52 - self.light * 0.38),
            Color32::TRANSPARENT,
        );
        self.dash(bulb, 12., 12., light);
        for x in [-6., 6.] {
            self.dash(bulb + vec2(x, 0.), 2., 12., stone);
        }
        self.lamp(bulb, 5., light);
        self.tri(
            bulb + vec2(-12., -5.),
            up(bulb, 15.),
            bulb + vec2(12., -5.),
            red,
        );
    }

    pub(super) fn railway(&mut self, motion: &Motion) {
        let track = |x, y: f32, h| iso(x, 255. + y, h);
        let start = (self.bounds.left() + 230.).min(-300.);
        let end = (self.bounds.bottom() / RISE - 162.).max(430.);
        let span = end - start;
        let iron = self.tint(0x373f63, 0x687786);
        let deep = self.tint(0x172641, 0x374969);
        let stripe = self.tint(0x8488aa, 0xf0d3ab);
        let rail = self.tint(0xd9957c, 0xeadabe);
        let center = (start + end) * 0.5;
        self.tile(
            track(center, 6., WATER),
            span,
            30.,
            deep.gamma_multiply(0.41),
        );
        let first = (start / 44.).floor() as i32;
        let last = (end / 44.).ceil() as i32;
        for i in first.max(-64)..last.min(84) {
            let x = i as f32 * 44.;
            let p = track(x, 0., WATER);
            self.block(p, 11., 23., 5., deep);
            self.block(up(p, 4.), 7., 20., 14., iron);
            self.line(track(x, 10., -14.), track(x + 13., 10., -3.), 3., deep);
            self.line(track(x, 10., -14.), track(x - 13., 10., -3.), 3., deep);
        }
        self.prism(track(center, 0., -7.), span, 20., 8., [iron, deep, iron]);
        self.line(track(start, 10., 0.), track(end, 10., 0.), 1.8, stripe);
        for i in first.max(-64)..last.min(84) {
            let x = i as f32 * 44.;
            self.lamp(track(x, 10., -3.), 1.4, rgb(0xffca73));
            for sleeper in 0..8 {
                let a = x + sleeper as f32 * 5.5;
                self.line(track(a, -7., 1.), track(a, 7., 1.), 2.6, deep);
            }
        }
        for gauge in [-4.6, 4.6] {
            self.line(track(start, gauge, 2.), track(end, gauge, 2.), 1.8, rail);
        }
        for n in 0..2 {
            let head = (motion.rail_distance + 405. + n as f32 * 425.) % 850. - 310.;
            for carriage in (0..=5).rev() {
                let p = track(head - carriage as f32 * 32., 0., 2.);
                let color = rgb(CARGO[(carriage + n * 2) % CARGO.len()]);
                for x in [-10., 10.] {
                    self.ellipse(at(p, x, 6., 3.), 3.1, 3.3, deep);
                }
                let top = self.block(up(p, 3.), 32., 13., 3., deep);
                if carriage == 0 {
                    self.engine(top, motion.freight);
                } else {
                    let roof = self.block(top, 28., 12., 12., color);
                    for x in -4..=4 {
                        let post = at(roof, x as f32 * 3., 6., 0.);
                        self.line(post, up(post, -11.), 1., deep.gamma_multiply(0.5));
                    }
                }
            }
        }
    }

    fn engine(&mut self, p: Pos2, load: f32) {
        let yellow = rgb(0xffac45);
        let plum = self.tint(0x2b2d51, 0x3e4562);
        self.block(p, 29., 14., 8., yellow);
        self.block(at(p, -5., 0., 7.), 16., 12., 6., plum);
        let cab = self.block(
            at(p, 7., 0., 8.),
            10.,
            14.,
            7.,
            self.tint(0xffde90, 0x304962),
        );
        self.block(cab, 12., 16., 2., yellow);
        self.line(at(p, -14., 7., 4.), at(p, 14., 7., 4.), 1.7, rgb(0xffefbc));
        self.lamp(at(p, 15., 0., 6.), 2., rgb(0xffeba6));
        let pipe = self.block(at(p, -10., 0., 13.), 4., 4., 4., plum);
        if load > 0.02 {
            for i in 0..4 {
                let t = (self.time * 0.88 + 0.25 * i as f32) % 1.;
                self.ellipse(
                    pipe + vec2(-27. * t, -21. * t),
                    2. + t * 8.,
                    2.5 + t * 4.,
                    Color32::WHITE.gamma_multiply((1. - t) * 0.43 * load),
                );
            }
        }
    }
}
