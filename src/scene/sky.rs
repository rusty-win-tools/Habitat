use super::paint::*;
use pulse_ui::egui::{Color32, Pos2, Vec2, pos2, vec2};
use std::f32::consts::{PI, TAU};

impl Canvas {
    pub(super) fn backdrop(&mut self) {
        let bounds = self.bounds;
        let horizon = (bounds.top() + bounds.height() * 0.33).min(-218.);
        let sky_top = (horizon - bounds.height() * 0.33).min(bounds.top());
        let sky = self.sky(0x090f2c, 0x433874, 0x247cd0);
        let haze = self.sky(0x322e6a, 0xe18192, 0x84ddf4);
        let sunlit = self.sky(0x986998, 0xffdb9c, 0xfff0c1);
        let cloud = self.sky(0x535495, 0xffbaa3, 0xf3fffd);
        let mid = sky_top + (horizon - sky_top) * 0.57;
        self.band(sky_top, mid, sky, haze);
        self.band(mid, horizon + 1., haze, sunlit);

        let sunset = self.sky(0xb7dfff, 0xffcb6c, 0xffedd1);
        let radius = (bounds.width() * 0.043).min(52.);
        let sun = pos2(
            bounds.left() + bounds.width() * 0.775,
            horizon - (horizon - sky_top) * (0.34 + (self.light - 0.43).abs() * 0.13),
        );
        self.glow(sun, radius * 5., radius * 4.2, sunset.gamma_multiply(0.6));
        self.glow(sun, radius * 2.2, radius * 2.2, sunset.gamma_multiply(0.72));
        self.ellipse(sun, radius, radius, self.sky(0xf0f9ff, 0xfff6cc, 0xfffee8));
        if self.light < 0.26 {
            for (x, y, r) in [(-0.48, -0.3, 0.23), (0.2, 0.5, 0.18), (-0.52, 0.15, 0.11)] {
                self.ellipse(
                    sun + vec2(x, y) * radius,
                    r * radius,
                    r * radius,
                    rgb(0x9bc6e2).gamma_multiply(0.26 - self.light),
                );
            }
        }
        if self.light < 0.6 {
            for i in 1..123 {
                let p = pos2(
                    bounds.left() + noise(i) * bounds.width(),
                    sky_top + noise(i * 817) * (horizon - sky_top) * 0.82,
                );
                let sparkle = phase(self.time * (0.5 + noise(i * 5)) + i as f32 * 12.);
                let star = Color32::WHITE
                    .gamma_multiply((1. - self.light / 0.6) * (0.35 + sparkle * 0.65));
                self.dash(p, 1.1 + sparkle, 1.1, star);
                if i % 14 == 2 {
                    self.dash(p, 0.8, 3. + 4. * sparkle, star);
                    self.dash(p, 3. + 4. * sparkle, 0.8, star);
                }
            }
        }
        for i in 1..29 {
            let travel = bounds.width() + 360.;
            let x = bounds.left() - 180.
                + (noise(i * 227) * travel + self.time * (1.7 + noise(i) * 4.2)) % travel;
            let y = sky_top + (horizon - sky_top) * (0.16 + noise(i * 7) * 0.79);
            let size = noise(i * 31) * 87. + 25.;
            let color =
                mix(cloud, sunlit, noise(i * 92)).gamma_multiply(0.11 + noise(i * 18) * 0.36);
            let p = pos2(x, y);
            let v = vec2(size, 0.);
            self.quad(
                [
                    p - v,
                    p - v * 0.48 - vec2(0., size * 0.054),
                    p + v * 0.94,
                    p + vec2(0., size * 0.02),
                ],
                color,
            );
            self.dash(p + vec2(size * 0.2, size * 0.037), size * 0.81, 1., color);
        }

        self.band(
            horizon,
            horizon + 75.,
            self.sky(0x594e92, 0xf4aa99, 0x91e1e7),
            self.sky(0x293767, 0x6b8baf, 0x33b7ca),
        );
        self.band(
            horizon + 75.,
            horizon + 292.,
            self.sky(0x293767, 0x6b8baf, 0x33b7ca),
            self.sky(0x14294b, 0x336a8c, 0x229aaf),
        );
        self.band(
            horizon + 292.,
            (horizon + 510.).max(bounds.bottom()),
            self.sky(0x14294b, 0x336a8c, 0x229aaf),
            self.sky(0x081629, 0x102541, 0x105877),
        );
        self.distant_shore(horizon);
        self.ripples(horizon, sun.x, sunset);
        self.wind_farm(horizon);
        self.sky_liner(sky_top + (horizon - sky_top) * 0.47);
        self.gulls(sun + vec2(-110., -24.));
    }

    fn distant_shore(&mut self, horizon: f32) {
        let width = self.bounds.width();
        for (layer, color) in [
            self.sky(0x5c5186, 0xc68498, 0x86bdd1),
            self.sky(0x3d4276, 0x96769a, 0x61a1bd),
            self.sky(0x293961, 0x615d86, 0x3988a0),
        ]
        .into_iter()
        .enumerate()
        {
            let waterline = horizon + 6. * layer as f32;
            for i in 1..14 {
                let key = i * 37 + layer as u32 * 103;
                let x = self.bounds.left() + (i as f32 - 1.) * width / 12. + noise(key) * 40. - 20.;
                let span = width * (0.08 + noise(key * 72) * 0.09);
                let height = (22. + 53. * noise(key * 5)) * (1. - layer as f32 * 0.28);
                let peak = pos2(x, waterline - height);
                let foot = pos2(x - span, waterline);
                let ridge = pos2(x + span * 0.5, waterline - height * 0.44);
                self.tri(foot, peak, pos2(x + span, waterline), color);
                self.tri(peak, ridge, pos2(x + span, waterline), color);
                self.tri(
                    peak,
                    pos2(x + span * 0.25, waterline),
                    pos2(x + span, waterline),
                    mix(color, rgb(0xffd6bb), 0.1),
                );
            }
        }
        let tint = self.sky(0x202d54, 0x4c5279, 0x358299);
        for i in 1..125 {
            let x = self.bounds.left() + width * noise(i * 409);
            let h = (0.35 + 0.65 * noise(i * 837)) * (10. + 25. * phase(x * 0.035));
            let p = pos2(x, horizon + 12.);
            self.dash(up(p, h * 0.5), 3. + noise(i * 45) * 8., h, tint);
            if i % 4 == 0 {
                self.dash(up(p, h * 0.6), 1.1, h * 1.2, tint);
                self.dash(up(p, h * 0.72), 2., 1., rgb(0xffca87));
            }
        }
        let deck = horizon + 27.;
        let bridge = self.tint(0x2a3159, 0x517b96);
        let mut last = pos2(self.bounds.left(), deck);
        for i in 0..=120 {
            let x = self.bounds.left() + width * i as f32 / 120.;
            let cable = pos2(x, deck - 5. - ((i % 20) as f32 - 10.).powi(2) * 0.44);
            self.line(last, cable, 1.4, bridge);
            self.line(cable, pos2(x, deck), 0.9, bridge);
            if i % 20 == 0 {
                self.dash(pos2(x, deck - 18.), 4., 80., bridge);
                self.dash(pos2(x, deck + 19.), 13., 4., bridge);
                self.lamp(pos2(x, deck - 58.), 1., rgb(0xff8e73));
            }
            last = cable;
        }
        self.dash(pos2(self.bounds.center().x, deck), width, 3., bridge);
    }

    fn ripples(&mut self, horizon: f32, sun_x: f32, sunshine: Color32) {
        let span = (self.bounds.bottom() - horizon).max(210.);
        let crest = self.tint(0x94dffc, 0xd9fff1);
        for i in 1..510 {
            let f = noise(77 * i);
            let scale = 0.3 + f;
            let wave = phase(self.time * (0.4 + noise(i)) + i as f32 * 14.);
            let x = self.bounds.left() + noise(i * 917) * self.bounds.width() + 4. * wave;
            let y = horizon + f * span;
            let width = (6. + noise(i * 79) * 37.) * scale;
            let color = if i % 3 == 0 { rgb(0x142947) } else { crest };
            self.dash(
                pos2(x, y),
                width,
                0.6 + scale * 0.7,
                color.gamma_multiply(0.04 + wave * 0.21),
            );
            if i % 6 == 0 {
                self.dash(
                    pos2(x - width * 0.4, y + 2.4),
                    width * 0.52,
                    0.9,
                    color.gamma_multiply(wave * 0.28),
                );
            }
        }
        for i in 1..95 {
            let f = noise(39 * i);
            let amount = phase(self.time * 1.5 + 6. * i as f32);
            let p = pos2(
                sun_x + (noise(i * 131) - 0.5) * (85. + f * 165.) + amount * 13.,
                horizon + 15. + f * span * 0.76,
            );
            let light = mix(sunshine, rgb(0xfffbca), amount);
            self.dash(
                p,
                4. + 33. * amount,
                0.8 + amount,
                light.gamma_multiply((0.32 + amount * 0.62) * (1. - f)),
            );
        }
    }

    fn wind_farm(&mut self, horizon: f32) {
        for i in 0..3 {
            let p = pos2(-490. + i as f32 * 53., horizon + 69. - 6. * i as f32);
            let size = 1. - i as f32 * 0.08;
            let hub = up(p, 51. * size);
            let white = self.tint(0x9997c2, 0xfaffee);
            let shade = self.tint(0x433c69, 0x6995b1);
            self.ellipse(p, 11., 3., shade);
            self.line(p, hub, size * 4., white);
            self.line(p + vec2(-1., 0.), hub, 1.8, shade);
            for j in 0..3 {
                let angle = self.time * (0.49 + i as f32 * 0.08) + TAU * j as f32 / 3. + i as f32;
                let dir = Vec2::angled(angle) * size;
                let edge = hub + dir * 26.;
                self.tri(hub, hub + dir * 6. + dir.rot90() * 3., edge, white);
                self.line(edge, edge - dir * 4., 1.3, rgb(0xff8365));
            }
            self.ellipse(hub, 2.8, 2.8, self.tint(0xeab198, 0xfdb977));
            self.dash(p + vec2(1., 11.), 3., 17., shade.gamma_multiply(0.32));
        }
    }

    fn sky_liner(&mut self, altitude: f32) {
        let track = self.bounds.width() + 174.;
        let x = self.bounds.left() - 87. + (self.time * 5.2 + track * 0.237) % track;
        let p = pos2(x, altitude + 7. * phase(self.time * 0.4));
        let shade = self.tint(0x374076, 0x427b98);
        let hull = self.sky(0xb596ac, 0xffb475, 0xf48150);
        self.tri(
            p + vec2(-25., -2.),
            p + vec2(-39., -14.),
            p + vec2(-37., 8.),
            shade,
        );
        self.ellipse(p + vec2(-2., 10.), 10., 5., shade);
        self.dash(p + vec2(2., 12.), 7., 1.6, rgb(0xffde91));
        self.ellipse(p, 33., 11., shade);
        self.ellipse(up(p, 2.), 33., 9.8, hull);
        self.ellipse(up(p, 5.), 31., 6., mix(hull, rgb(0xffebaf), 0.64));
        self.dash(p, 60., 1.6, shade);
        for x in [-18., -9., 0., 9., 18.] {
            self.line(
                p + vec2(x, -9.),
                p + vec2(x - 2., 8.),
                0.9,
                shade.gamma_multiply(0.56),
            );
        }
        self.lamp(p + vec2(32., 0.), 1.3, rgb(0xfff4b8));
        self.dash(
            p + vec2(-37., 0.),
            1.,
            3. + phase(self.time * 9.) * 8.,
            hull,
        );
    }

    fn gulls(&mut self, p: Pos2) {
        let wing = self.tint(0x9095d1, 0x414373);
        for i in 0..5 {
            let f = i as f32;
            let x = (self.time * 8.) % 390. - f * 25.;
            let p = p + vec2(x, (PI * f * 0.5).sin() * 10. + 4. * phase(self.time + f));
            let lift = phase(self.time * 2.2 + 3. * f) * 5.;
            for dir in [-1., 1.] {
                let joint = p + vec2(dir * 4., -lift);
                self.line(p, joint, 1.35, wing);
                self.line(joint, joint + vec2(dir * 4., 0.6), 0.85, wing);
            }
        }
    }

    pub(super) fn vignette(&mut self) {
        let b = self.bounds;
        let alpha = rgb(0x08132e).gamma_multiply(0.26);
        self.band(
            b.top(),
            b.top() + b.height() * 0.12,
            alpha,
            Color32::TRANSPARENT,
        );
        self.band(
            b.bottom() - b.height() * 0.14,
            b.bottom(),
            Color32::TRANSPARENT,
            alpha,
        );
    }
}
