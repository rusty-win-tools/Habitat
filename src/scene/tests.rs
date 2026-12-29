use super::*;
use crate::model::{Light, Network, Signals, population};

fn city(n: usize, when: Instant) -> City {
    let mut city = City::default();
    let signals = Signals {
        cpu: Some(0.27),
        network: Some(Network {
            received: 180_000,
            sent: 26_000,
        }),
        disk: Some(18_000_000),
        ..Default::default()
    };
    city.update(Some(population(n)), signals, when);
    city
}

fn frame(city: &City, now: Instant, sky: Light, size: Vec2) -> Frame {
    let mut motion = Motion::default();
    motion.advance(city.signals, sky, 0.15);
    Frame::draw(
        View {
            rect: Rect::from_min_size(Pos2::ZERO, size),
            camera: Camera::default(),
            district: 0,
        },
        city,
        &motion,
        now,
    )
}

#[test]
fn scene_stays_finite_bounded_and_pickable_across_viewports() {
    let now = Instant::now();
    for size in [
        vec2(820., 540.),
        vec2(1100., 730.),
        vec2(3840., 2160.),
        vec2(900., 1500.),
    ] {
        let frame = frame(&city(LOTS + 1, now), now, Light::Night, size);
        assert!(frame.mesh.is_valid());
        assert!(frame.mesh.vertices.len() < 150_000);
        assert!(frame.mesh.vertices.iter().all(|v| v.pos.is_finite()));
        assert_eq!(frame.pick(pos2(-3., 10.)), None);
        let mut visible = 0;
        for hit in frame.hits.iter().filter(|h| h.lot.is_some()) {
            let roof = hit.hull[0].lerp(hit.hull[3], 0.21);
            if frame.pick(roof) == hit.lot {
                visible += 1;
            }
        }
        assert!(
            visible >= LOTS - 2,
            "only {visible} reachable towers at {size:?}"
        );
    }
}

#[test]
fn construction_moves_the_hit_target() {
    let now = Instant::now();
    let mut city = city(0, now);
    city.update(Some(population(1)), city.signals, now);
    let size = vec2(1000., 720.);
    let built = frame(&city, now + Duration::from_secs(6), Light::Day, size);
    let crane = frame(&city, now, Light::Day, size);
    let roof = built.hits.iter().find(|h| h.lot == Some(0)).unwrap().hull[0];
    let p = roof + vec2(0., 22.);
    assert_eq!(built.pick(p), Some(0));
    assert_eq!(crane.pick(p), None);
}

#[test]
fn paused_inspection_uses_cached_geometry_and_a_replacement_cannot_inherit_a_pin() {
    use pulse_ui::egui::{Context, LayerId, RawInput};
    let ctx = Context::default();
    pulse_ui::fonts(&ctx);
    let mut scene = Scene::default();
    let now = Instant::now();
    let mut data = city(1, now);
    let paint = |scene: &mut Scene, data: &City, cursor: Option<Pos2>| {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100., 730.))),
            ..Default::default()
        };
        let output = ctx.run(raw, |ctx| {
            scene.paint(
                &ctx.layer_painter(LayerId::background()),
                data,
                Settings {
                    paused: true,
                    ..Default::default()
                },
                Input {
                    cursor,
                    click: cursor.is_some(),
                    interval: Duration::from_secs(1),
                },
            );
        });
        assert!(
            !ctx.tessellate(output.shapes, output.pixels_per_point)
                .is_empty()
        );
    };
    paint(&mut scene, &data, None);
    let frame = scene.frame.as_ref().unwrap();
    let old_mesh = frame.mesh.clone();
    let marker = frame.hits.iter().find_map(|hit| hit.beacon).unwrap();
    paint(&mut scene, &data, Some(marker));
    assert_eq!(scene.selected.as_deref(), Some("Studio 0.exe"));
    assert!(Arc::ptr_eq(&old_mesh, &scene.frame.as_ref().unwrap().mesh));
    data.update(
        Some(vec![population(2).remove(1)]),
        data.signals,
        now + Duration::from_secs(1),
    );
    paint(&mut scene, &data, None);
    assert!(scene.selected.is_none());
    assert!(!Arc::ptr_eq(&old_mesh, &scene.frame.as_ref().unwrap().mesh));
}

#[test]
fn zoom_keeps_the_world_point_under_the_pointer() {
    let rect = Rect::from_min_size(pos2(33., 13.), vec2(1100., 700.));
    let mut camera = Camera::default();
    let world = pos2(150., -70.);
    let anchor = camera.projection(rect).screen(world);
    camera.zoom(rect, anchor, 2.);
    assert!(camera.projection(rect).screen(world).distance(anchor) < 0.01);
    camera.drag(rect, vec2(5e8, -8e7));
    assert!(camera.projection(rect).bounds.is_finite());
}

// Tiny CPU reference rasterizer: the GPU mesh should produce a real day/night
// change even when the tests run without a window, display or GL context.
fn raster(mesh: &Mesh, width: usize, height: usize) -> Vec<[u8; 3]> {
    let mut pixels = vec![[0u8; 3]; width * height];
    for tri in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|idx| mesh.vertices[idx as usize]);
        let min = a.pos.min(b.pos.min(c.pos));
        let max = a.pos.max(b.pos.max(c.pos));
        let u = b.pos - a.pos;
        let v = c.pos - a.pos;
        let determinant = u.x * v.y - u.y * v.x;
        if determinant.abs() < 0.0001 {
            continue;
        }
        for y in min.y as usize..(max.y.ceil() as usize).min(height) {
            for x in min.x as usize..(max.x.ceil() as usize).min(width) {
                let delta = pos2(x as f32 + 0.5, y as f32 + 0.5) - a.pos;
                let s = (delta.x * v.y - delta.y * v.x) / determinant;
                let t = (delta.y * u.x - delta.x * u.y) / determinant;
                if s >= 0. && t >= 0. && s + t <= 1. {
                    let value = |i| {
                        a.color[i] as f32 * (1. - s - t)
                            + b.color[i] as f32 * s
                            + c.color[i] as f32 * t
                    };
                    let remain = 1. - value(3) / 255.;
                    for (i, p) in pixels[y * width + x].iter_mut().enumerate() {
                        *p = (value(i) + remain * *p as f32) as u8;
                    }
                }
            }
        }
    }
    pixels
}

#[test]
fn day_brightens_the_render_and_live_windows_respond_to_load() {
    let now = Instant::now();
    let mut city = city(8, now);
    let pixels = |city: &City, sky| raster(&frame(city, now, sky, vec2(320., 210.)).mesh, 320, 210);
    let day = pixels(&city, Light::Day);
    let night = pixels(&city, Light::Night);
    let sum = |data: &[[u8; 3]]| {
        data.as_flattened()
            .iter()
            .map(|&b| u64::from(b))
            .sum::<u64>()
    };
    assert!(sum(&day) > sum(&night));
    city.signals.cpu = Some(1.);
    let busy = pixels(&city, Light::Night);
    assert!(sum(&busy) > sum(&night));
}
