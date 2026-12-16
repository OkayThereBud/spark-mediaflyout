//! What a flyout remembers between frames.

use std::sync::Arc;

use crate::{
    media::{Art, Palette},
    ui::gallery::Gallery,
};

pub struct State {
    pub gallery: Gallery,
    /// Cover being replaced, while the change animates.
    pub previous: Option<Arc<Art>>,
    pub(super) current: Option<Arc<Art>>,
    pub(super) track: String,
    /// Colours on display, blended during a change.
    pub palette: Option<Palette>,
    pub(super) from_palette: Option<Palette>,
    /// egui time of the last track or cover change.
    pub changed: f64,
    /// 1 when moving forward through the queue, -1 backward.
    pub direction: f32,
    /// Position being dragged to, as a fraction.
    pub scrub: Option<f32>,
    /// Where a seek was just sent from this frame. The player hears of it
    /// only after the frame is drawn, so until then this is shown instead.
    pub landing: Option<f32>,
    /// The last title fitted by Gatefold.
    pub lockup: Option<crate::designs::gatefold::Lockup>,
    pub(super) started: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            gallery: Gallery::default(),
            previous: None,
            current: None,
            track: String::new(),
            palette: None,
            from_palette: None,
            changed: -1e3,
            direction: 1.0,
            scrub: None,
            landing: None,
            lockup: None,
            started: false,
        }
    }
}
