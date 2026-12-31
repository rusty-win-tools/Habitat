// Keep the existing geometry generators and counter worker, replacing the old
// painter with a texture-free mesh and an explicit frame-ready notification.
extern crate self as pulse_ui;
pub mod egui {
    pub use crate::{FrameSignal as Context, scene::Mesh};
    pub use ecolor::Color32;
    pub use emath::{Pos2, Rect, Vec2, pos2, vec2};
}

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Default)]
pub struct FrameSignal(Arc<AtomicBool>);

impl FrameSignal {
    pub fn request_repaint(&self) {
        self.0.store(true, Ordering::Release);
    }
    pub fn take(&self) -> bool {
        self.0.swap(false, Ordering::AcqRel)
    }
}

// The classic worker module also has tests that query a live desktop. Preview
// tests instead inject synthetic residents into the same city and renderer.
#[cfg(not(test))]
#[path = r"..\..\..\src\metrics.rs"]
pub mod metrics;
#[path = r"..\..\..\src\model.rs"]
pub mod model;
pub mod scene;
