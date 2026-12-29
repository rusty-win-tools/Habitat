use std::collections::BTreeMap;
use std::time::{Duration, Instant};

pub const LOTS: usize = 20;
const BUILD_SECONDS: f32 = 5.0;

#[derive(Clone, Default, Debug)]
pub struct Resident {
    pub exe: String,
    pub processes: u32,
    pub windows: u32,
    pub memory: Option<u64>,
    pub cpu: Option<f32>,
    pub partial: bool,
}

impl Resident {
    pub fn name(&self) -> &str {
        match self.exe.rsplit_once('.') {
            Some((name, suffix)) if suffix.eq_ignore_ascii_case("exe") => name,
            _ => &self.exe,
        }
    }

    pub fn process_count(&self) -> String {
        match self.processes {
            1 => "1 process".to_owned(),
            n => format!("{n} processes"),
        }
    }

    pub fn seed(&self) -> u32 {
        self.exe.bytes().fold(2166136261, |hash, byte| {
            (hash ^ u32::from(byte.to_ascii_lowercase())).wrapping_mul(16777619)
        })
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Network {
    pub received: u64,
    pub sent: u64,
}

impl Network {
    pub fn total(self) -> u64 {
        self.received.saturating_add(self.sent)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Signals {
    pub cpu: Option<f32>,
    pub network: Option<Network>,
    pub disk: Option<u64>,
    pub battery: Option<u8>,
    pub unplugged: bool,
    pub saver: bool,
}

#[derive(Clone)]
pub struct Building {
    pub app: Resident,
    started: Option<Instant>,
}

impl Building {
    pub fn progress(&self, now: Instant) -> f32 {
        self.started.map_or(1., |time| {
            (now.saturating_duration_since(time).as_secs_f32() / BUILD_SECONDS).min(1.)
        })
    }
}

#[derive(Clone, Default)]
pub struct City {
    pub lots: Vec<Option<Building>>,
    pub signals: Signals,
    pub updated: Option<Instant>,
    pub enumeration_failed: bool,
    initialized: bool,
}

impl City {
    pub fn count(&self) -> usize {
        self.lots.iter().flatten().count()
    }

    pub fn districts(&self) -> usize {
        self.lots.len().div_ceil(LOTS).max(1)
    }

    pub fn lookup(&self, index: usize) -> Option<&Building> {
        self.lots.get(index)?.as_ref()
    }

    pub fn find(&self, exe: &str) -> Option<usize> {
        self.lots
            .iter()
            .position(|lot| lot.as_ref().is_some_and(|b| b.app.exe == exe))
    }

    pub fn update(&mut self, apps: Option<Vec<Resident>>, signals: Signals, now: Instant) {
        self.signals = signals;
        self.updated = Some(now);
        self.enumeration_failed = apps.is_none();
        let Some(apps) = apps else {
            return;
        };
        let mut arrivals = apps
            .into_iter()
            .map(|app| (app.exe.to_lowercase(), app))
            .collect::<BTreeMap<_, _>>();
        // Working sets and CPU order can change every second. Never sort existing homes.
        for lot in &mut self.lots {
            if let Some(building) = lot {
                if let Some(app) = arrivals.remove(&building.app.exe.to_lowercase()) {
                    building.app = app;
                } else {
                    *lot = None;
                }
            }
        }
        let mut incoming: Vec<_> = arrivals.into_values().collect();
        incoming.sort_by_key(|app| std::cmp::Reverse(app.memory));
        let started = self.initialized.then_some(now);
        let mut vacancies = self.lots.iter_mut().filter(|lot| lot.is_none());
        let mut pending = incoming
            .into_iter()
            .map(|app| Some(Building { app, started }));
        for lot in &mut vacancies {
            let Some(new) = pending.next() else { break };
            *lot = new;
        }
        self.lots.extend(pending);
        // Retire empty districts, not individual streets, to avoid unnecessary moves.
        let keep = self.count().div_ceil(LOTS) * LOTS;
        if keep < self.lots.len() {
            let overflow = self.lots.split_off(keep);
            for (lot, building) in self
                .lots
                .iter_mut()
                .filter(|lot| lot.is_none())
                .zip(overflow.into_iter().flatten())
            {
                *lot = Some(building);
            }
        }
        self.initialized = true;
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Light {
    #[default]
    Battery,
    Day,
    Sunset,
    Night,
}

impl Light {
    pub fn level(self, battery: Option<u8>) -> f32 {
        match self {
            Self::Battery => battery
                .filter(|&b| b <= 100)
                .map_or(0.43, |b| b as f32 / 100.),
            Self::Day => 1.,
            Self::Sunset => 0.43,
            Self::Night => 0.,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Settings {
    pub eco: bool,
    pub paused: bool,
    pub light: Light,
}

impl Settings {
    pub fn saving(self, signals: Signals) -> bool {
        self.eco || signals.saver || signals.unplugged
    }

    pub fn interval(self, signals: Signals, wallpaper: bool, background: bool) -> Duration {
        let fps = match (self.saving(signals), wallpaper, background) {
            (true, true, _) => 5,
            (true, false, _) => 8,
            (false, true, _) => 15,
            (false, false, true) => 12,
            (false, false, false) => 30,
        };
        Duration::from_secs_f32(1. / fps as f32)
    }
}

/// Activity is logarithmic: a few packets are visible, large transfers cannot create
/// unbounded work. Unknown counters and idle counters never generate traffic.
fn activity(rate: u64, full: f32) -> f32 {
    ((rate as f32 / 512.).ln_1p() / (full / 512.).ln_1p()).clamp(0., 1.)
}

#[derive(Default)]
pub struct Motion {
    pub time: f32,
    pub daylight: f32,
    pub grid: f32,
    pub cars: f32,
    pub cargo: f32,
    pub freight: f32,
    pub road_distance: f32,
    pub sea_distance: f32,
    pub rail_distance: f32,
    initialized: bool,
}

impl Motion {
    pub fn advance(&mut self, signals: Signals, light: Light, dt: f32) {
        let dt = dt.clamp(0., 0.25);
        let blend = if self.initialized {
            1. - (-dt * 2.8).exp()
        } else {
            1.
        };
        self.initialized = true;
        self.daylight += (light.level(signals.battery) - self.daylight) * blend;
        self.grid += (signals.cpu.unwrap_or_default().clamp(0., 1.) - self.grid) * blend;
        let net = signals.network.unwrap_or_default();
        self.cars += (activity(net.total(), 16e6) - self.cars) * blend;
        self.cargo += (activity(net.received, 32e6) - self.cargo) * blend;
        self.freight += (activity(signals.disk.unwrap_or_default(), 160e6) - self.freight) * blend;
        self.time = (self.time + dt) % 86400.;
        self.road_distance = (self.road_distance + dt * (6. + self.cars * 14.)) % 410.;
        self.sea_distance = (self.sea_distance + dt * (4. + self.cargo * 16.)) % 440.;
        self.rail_distance = (self.rail_distance + dt * self.freight * 140.) % 850.;
    }
}

#[cfg(test)]
pub fn population(n: usize) -> Vec<Resident> {
    (0..n)
        .map(|i| Resident {
            exe: format!("Studio {i}.exe"),
            processes: i as u32 + 1,
            windows: 1,
            memory: Some(2_000_000_000 / (i as u64 + 1)),
            cpu: Some(0.4 / (i as f32 + 1.)),
            partial: false,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tenants_stay_put_and_new_tenants_build_in_the_vacancy() {
        let now = Instant::now();
        let mut city = City::default();
        city.update(Some(population(3)), Signals::default(), now);
        assert_eq!(city.lookup(1).unwrap().progress(now), 1.);
        let mut next = population(4);
        next.remove(1);
        next.reverse();
        next[0].memory = Some(u64::MAX);
        city.update(Some(next), Signals::default(), now);
        assert_eq!(city.find("Studio 2.exe"), Some(2));
        let building = city.lookup(1).unwrap();
        assert_eq!(building.app.name(), "Studio 3");
        assert_eq!(building.progress(now), 0.);
        assert_eq!(building.progress(now + Duration::from_millis(2500)), 0.5);
        assert_eq!(building.progress(now + Duration::from_secs(6)), 1.);
        city.update(None, Signals::default(), now);
        assert!(city.enumeration_failed);
        assert_eq!(city.find("Studio 3.exe"), Some(1));
    }

    #[test]
    fn districts_handle_overflow_and_empty_snapshots_without_losing_apps() {
        let mut city = City::default();
        let now = Instant::now();
        city.update(Some(population(44)), Signals::default(), now);
        assert_eq!(city.districts(), 3);
        let few: Vec<_> = population(44).into_iter().skip(31).collect();
        city.update(Some(few.clone()), Signals::default(), now);
        assert_eq!(city.districts(), 1);
        assert!(few.iter().all(|a| city.find(&a.exe).is_some()));
        city.update(Some(vec![]), Signals::default(), now);
        assert!(city.lots.is_empty());
        assert_eq!(city.districts(), 1);
    }

    #[test]
    fn traffic_sources_are_independent_and_bounded_after_sleep() {
        let mut motion = Motion::default();
        let mut signals = Signals {
            network: Some(Network {
                received: 0,
                sent: 8192,
            }),
            battery: Some(10),
            ..Default::default()
        };
        motion.advance(signals, Light::Battery, 1.);
        assert!(motion.cars > 0.);
        assert_eq!((motion.cargo, motion.rail_distance), (0., 0.));
        let night = motion.daylight;
        signals.disk = Some(u64::MAX);
        signals.battery = Some(99);
        for _ in 0..20 {
            motion.advance(signals, Light::Battery, 10000.);
        }
        assert!(motion.time < 6. && motion.rail_distance > 0.);
        assert!(motion.freight <= 1. && motion.daylight > night);
        signals.network.as_mut().unwrap().received = u64::MAX;
        motion.advance(signals, Light::Battery, 0.1);
        assert!(motion.cargo > 0. && motion.cars <= 1.);
    }
}
