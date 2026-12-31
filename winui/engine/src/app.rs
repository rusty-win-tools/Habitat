use anyhow::{Context, Result, bail, ensure};
use rusty_habitat_engine::{
    FrameSignal,
    metrics::{Monitor, offscreen},
    model::{City, LOTS, Light, Motion, Settings},
    scene::Camera,
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Instant};

#[path = "wallpaper.rs"]
mod wallpaper;
use wallpaper::Wallpaper;

#[derive(Default)]
pub struct Engine {
    wallpaper: Option<Wallpaper>,
    wallpaper_error: Option<String>,
    sampler_error: Option<String>,
    monitor: Option<Monitor>,
    window: isize,
    ready: FrameSignal,
    city: Arc<City>,
    settings: Settings,
    motion: Motion,
    last_frame: Option<Instant>,
}

impl Engine {
    fn stop(&mut self) {
        self.wallpaper = None;
        self.wallpaper_error = None;
        self.sampler_error = None;
        self.monitor = None;
        self.ready = FrameSignal::default();
        self.window = 0;
        self.city = Arc::default();
        self.settings.paused = false;
        self.motion = Motion::default();
        self.last_frame = None;
    }

    fn refresh(&mut self) {
        if let Some(view) = &mut self.wallpaper
            && let Some(result) = view.outcome()
        {
            if view.status() != "stopping" {
                self.wallpaper_error = result.err().map(|error| format!("{error:#}"));
            }
            self.wallpaper = None;
        }
        if let Some(monitor) = &self.monitor {
            if monitor.stopped() {
                self.stop();
                self.sampler_error =
                    Some("The local sampler stopped. Start the city again.".into());
                return;
            }
            if !self.settings.paused && (self.ready.take() || self.wallpaper.is_some()) {
                self.city = monitor.feed.latest();
            }
        }
    }

    fn report(&self, when: Instant) -> Value {
        let signals = self.city.signals;
        let residents = self
            .city
            .lots
            .iter()
            .enumerate()
            .filter_map(|(lot, building)| {
                let building = building.as_ref()?;
                let app = &building.app;
                Some(json!({
                    "lot": lot, "district": lot / LOTS, "exe": app.exe, "name": app.name(),
                    "memory": app.memory, "cpu": app.cpu, "windows": app.windows,
                    "processes": app.processes, "partial": app.partial,
                    "progress": building.progress(when)
                }))
            })
            .collect::<Vec<_>>();
        json!({
            "active": self.monitor.is_some(), "paused": self.settings.paused,
            "eco": self.settings.eco, "saving": self.settings.saving(signals),
            "sky": match self.settings.light {
                Light::Battery => 0, Light::Day => 1, Light::Sunset => 2, Light::Night => 3,
            },
            "sampled": self.city.updated.is_some(),
            "failed": self.city.enumeration_failed, "districts": self.city.districts(),
            "residents": residents, "cpu": signals.cpu, "battery": signals.battery,
            "unplugged": signals.unplugged, "saver": signals.saver,
            "received": signals.network.map(|n| n.received),
            "sent": signals.network.map(|n| n.sent), "disk": signals.disk,
            "wallpaper": self.wallpaper.as_ref().map_or("off", Wallpaper::status),
            "wallpaperDistrict": self.wallpaper.as_ref().map(Wallpaper::district),
            "wallpaperError": self.wallpaper_error, "samplerError": self.sampler_error
        })
    }

    pub fn handle(&mut self, request: &Value) -> Result<Value> {
        let operation = request["op"].as_str().context("Choose a city command.")?;
        self.refresh();
        match operation {
            "start" => {
                ensure!(
                    request["confirmed"] == true,
                    "Confirm local sampling first."
                );
                ensure!(self.monitor.is_none(), "Sampling is already running.");
                let window = request["window"]
                    .as_i64()
                    .and_then(|n| isize::try_from(n).ok())
                    .filter(|&n| n != 0)
                    .context("Select a window for this city.")?;
                self.monitor = Some(Monitor::start(self.ready.clone(), window)?);
                self.sampler_error = None;
                self.window = window;
                self.motion = Motion::default();
                self.last_frame = None;
            }
            "pause" | "resume" => {
                ensure!(self.monitor.is_some(), "Start the city first.");
                self.settings.paused = operation == "pause";
                if self.settings.paused {
                    self.last_frame.get_or_insert_with(Instant::now);
                } else {
                    self.last_frame = None;
                }
            }
            "stop" => self.stop(),
            "attach" => {
                ensure!(
                    request["confirmed"] == true,
                    "Review desktop visibility and pointer use first."
                );
                let monitor = self.monitor.as_ref().context("Start the city first.")?;
                ensure!(
                    self.wallpaper.is_none(),
                    "A desktop view is already running."
                );
                let district = request["value"]
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .filter(|&n| n < self.city.districts())
                    .context("Choose an available district on the island.")?;
                let owner = request["owner"]
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .context("Cannot identify the Habitat window.")?;
                ensure!(
                    request["window"].as_i64() == Some(self.window as i64),
                    "Review the request from this city window."
                );
                self.wallpaper = Some(Wallpaper::start(
                    monitor.feed.clone(),
                    district,
                    self.window,
                    owner,
                )?);
                self.wallpaper_error = None;
            }
            "detach" => {
                if let Some(view) = &self.wallpaper {
                    view.detach();
                }
            }
            "power" => {
                self.settings.eco = request["value"].as_bool().context("Choose a power mode.")?;
            }
            "sky" => {
                self.settings.light = match request["value"].as_u64() {
                    Some(0) => Light::Battery,
                    Some(1) => Light::Day,
                    Some(2) => Light::Sunset,
                    Some(3) => Light::Night,
                    _ => bail!("Choose Battery, Day, Sunset or Night."),
                }
            }
            "report" | "frame" => {}
            _ => bail!("Unknown city command."),
        }
        if !matches!(operation, "report" | "frame")
            && let Some(monitor) = &self.monitor
        {
            monitor.configure(self.settings);
        }
        let now = Instant::now();
        let frozen = self.settings.paused || self.monitor.is_none();
        let when = if frozen {
            self.last_frame.unwrap_or(now)
        } else {
            now
        };
        let mut output = self.report(when);
        if operation == "frame" && (self.monitor.is_none() || !offscreen(self.window)) {
            let mut camera: Camera = serde_json::from_value(request["camera"].clone())?;
            if let Some(lot) = request["focus"]
                .as_str()
                .and_then(|name| self.city.find(name))
            {
                camera.district = lot / LOTS;
            }
            if frozen {
                self.motion.daylight = self.settings.light.level(self.city.signals.battery);
            } else {
                let dt = self
                    .last_frame
                    .map_or(0., |last| now.duration_since(last).as_secs_f32());
                self.motion
                    .advance(self.city.signals, self.settings.light, dt);
            }
            self.last_frame = Some(when);
            output["frame"] = camera.draw(&self.city, &self.motion, when)?;
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusty_habitat_engine::model::{Resident, Signals};

    #[test]
    fn a_wallpaper_requires_separate_consent_and_an_active_city() -> Result<()> {
        let mut engine = Engine::default();
        let request = json!({"op":"attach","value":0,"owner":1,"window":1});
        assert!(engine.handle(&request).is_err());
        assert!(
            engine
                .handle(&json!({"op":"attach","confirmed":true,"value":0}))
                .is_err()
        );
        assert_eq!(engine.handle(&json!({"op":"detach"}))?["wallpaper"], "off");
        assert!(engine.monitor.is_none());
        assert!(engine.wallpaper.is_none());
        Ok(())
    }

    #[test]
    fn navigation_and_sky_changes_never_start_sampling() -> Result<()> {
        let mut engine = Engine::default();
        assert!(engine.handle(&json!({"op":"start", "window":1})).is_err());
        assert!(engine.handle(&json!({"op":"resume"})).is_err());
        let camera = json!({"width":160, "height":100, "zoom":1, "pan":[0,0], "district":0});
        let draw = json!({"op":"frame", "camera":camera});
        let initial = engine.handle(&draw)?;
        assert_eq!(initial["active"], false);
        assert_eq!(initial["sampled"], false);
        assert_eq!(initial["residents"], json!([]));
        engine.handle(&json!({"op":"sky","value":3}))?;
        let night = engine.handle(&draw)?;
        assert_ne!(initial["frame"]["pixels"], night["frame"]["pixels"]);
        assert_eq!(night["frame"], engine.handle(&draw)?["frame"]);
        assert!(engine.monitor.is_none());
        Ok(())
    }

    #[test]
    fn locating_follows_a_tenant_and_stopping_clears_the_snapshot() -> Result<()> {
        let mut engine = Engine::default();
        let apps = (0..=LOTS)
            .map(|i| Resident {
                exe: format!("App {i:02}.exe"),
                ..Resident::default()
            })
            .collect();
        Arc::make_mut(&mut engine.city).update(Some(apps), Signals::default(), Instant::now());
        let result = engine.handle(&json!({
            "op":"frame", "focus":format!("App {LOTS:02}.exe"),
            "camera":{"width":160, "height":100, "zoom":1, "pan":[0,0], "district":0}
        }))?;
        assert_eq!(result["frame"]["district"], 1);
        let stopped = engine.handle(&json!({"op":"stop"}))?;
        assert_eq!(stopped["residents"], json!([]));
        assert_eq!(stopped["sampled"], false);
        assert_eq!(stopped["districts"], 1);
        Ok(())
    }
}
