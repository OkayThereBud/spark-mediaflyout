//! The designs. Each is a module with three functions: `look` gives its
//! own values, `size` the panel size and `paint` draws it through a [`View`].

pub mod fluent;
pub mod gatefold;
pub mod poster;
pub mod sliver;
pub mod strata;
pub mod unit;

use egui::{Rect, Vec2};

use crate::{
    config::{Config, Design},
    flyout::{Desktop, Look, View},
    media::Palette,
};

/// One line about a design, for the chooser.
pub fn tagline(d: Design) -> &'static str {
    match d {
        Design::Fluent => "At home on the Windows desktop",
        Design::Sliver => "A slim strip with a barcode of the cover",
        Design::Strata => "Floating sheets of glass",
        Design::Gatefold => "An opened record sleeve",
        Design::Unit => "A pocket device with keys and a knob",
        Design::Poster => "The cover in the lead, controls below",
    }
}

pub fn look(d: Design, dark: bool, compact: bool, palette: Option<&Palette>, desktop: &Desktop) -> Look {
    let base = Look::base(d, dark, compact);
    match d {
        Design::Fluent => fluent::look(base, desktop),
        Design::Sliver => sliver::look(base, palette),
        Design::Strata => strata::look(base, palette),
        Design::Gatefold => gatefold::look(base, palette),
        Design::Unit => unit::look(base),
        Design::Poster => poster::look(base, desktop),
    }
}

pub fn size(l: &Look, cfg: &Config) -> Vec2 {
    match l.design {
        Design::Fluent => fluent::size(l, cfg),
        Design::Sliver => sliver::size(l, cfg),
        Design::Strata => strata::size(l, cfg),
        Design::Gatefold => gatefold::size(l),
        Design::Unit => unit::size(l, cfg),
        Design::Poster => poster::size(l, cfg),
    }
    .ceil()
}

pub fn paint(v: &mut View<'_>, rect: Rect) {
    match v.look.design {
        Design::Fluent => fluent::paint(v, rect),
        Design::Sliver => sliver::paint(v, rect),
        Design::Strata => strata::paint(v, rect),
        Design::Gatefold => gatefold::paint(v, rect),
        Design::Unit => unit::paint(v, rect),
        Design::Poster => poster::paint(v, rect),
    }
}

/// The line the Unfold animation opens along.
pub fn hinge(l: &Look, rect: Rect) -> Option<f32> {
    (l.design == Design::Gatefold).then(|| gatefold::hinge(l, rect)).flatten()
}
