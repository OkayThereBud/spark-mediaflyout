//! The resolved appearance of the flyout: the active design's own values with
//! the user's overrides applied on top.

use egui::{Align, Color32};

use crate::{
    config::*,
    media::{Palette, art::luma},
    ui::{
        fonts,
        paint::{contrast, ensure_contrast, ink_on, mix, tone},
        text::Type,
    },
};

/// Facts about the desktop that a look depends on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Desktop {
    pub dark: bool,
    pub accent: Color32,
    pub reduce_motion: bool,
}

impl Default for Desktop {
    fn default() -> Self {
        Self { dark: true, accent: crate::ui::paint::rgb(0x4CC2FF), reduce_motion: false }
    }
}

#[derive(Clone, Debug)]
pub struct Look {
    pub design: Design,
    pub dark: bool,
    pub compact: bool,
    // Geometry
    pub width: f32,
    pub min_width: f32,
    pub pad: f32,
    /// Multiplier for gaps between elements.
    pub gap: f32,
    pub radius: f32,
    pub border: f32,
    pub shadow: f32,
    // Material
    pub opacity: f32,
    pub wash: f32,
    pub gradients: bool,
    pub panel: Color32,
    pub text: Color32,
    pub dim: Color32,
    /// Unfilled tracks and quiet fills.
    pub faint: Color32,
    pub line: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    // Type
    pub family: &'static str,
    pub text_scale: f32,
    pub title_weight: f32,
    pub align: Align,
    // Controls
    pub icon_set: IconSet,
    /// Already one the set has.
    pub icons: IconStyle,
    /// Play and pause, and lit toggles, in the set's filled icons.
    pub solid_icons: bool,
    pub button: ButtonStyle,
    pub button_size: f32,
    pub button_gap: f32,
    pub layout: ControlLayout,
    pub bar: ProgressStyle,
    pub bar_height: f32,
    pub handle: HandleMode,
    // Artwork
    pub art: bool,
    pub art_size: f32,
    pub art_radius: f32,
    pub art_shadow: f32,
    pub art_side: ArtPosition,
    pub art_anim: ArtAnim,
    // Window motion
    pub open: WindowAnim,
    pub close: WindowAnim,
}

impl Look {
    /// A design's own values. Designs start from this and adjust.
    pub fn base(design: Design, dark: bool, compact: bool) -> Self {
        Self {
            design,
            dark,
            compact,
            width: 360.0,
            min_width: 300.0,
            pad: 16.0,
            gap: 1.0,
            radius: 12.0,
            border: 1.0,
            shadow: 0.6,
            opacity: 1.0,
            wash: 0.0,
            gradients: true,
            panel: Color32::BLACK,
            text: Color32::WHITE,
            dim: Color32::GRAY,
            faint: Color32::DARK_GRAY,
            line: Color32::TRANSPARENT,
            accent: Color32::WHITE,
            on_accent: Color32::BLACK,
            family: fonts::INTER,
            text_scale: 1.0,
            title_weight: 600.0,
            align: Align::Min,
            icon_set: IconSet::Bootstrap,
            icons: IconStyle::Regular,
            solid_icons: true,
            button: ButtonStyle::Plain,
            button_size: 36.0,
            button_gap: 8.0,
            layout: ControlLayout::Center,
            bar: ProgressStyle::Line,
            bar_height: 4.0,
            handle: HandleMode::Hover,
            art: true,
            art_size: 96.0,
            art_radius: 8.0,
            art_shadow: 0.4,
            art_side: ArtPosition::Left,
            art_anim: ArtAnim::Crossfade,
            open: WindowAnim::Slide,
            close: WindowAnim::Fade,
        }
    }

    pub fn resolve(cfg: &Config, desktop: &Desktop, palette: Option<&Palette>) -> Self {
        let a = &cfg.appearance;
        let dark = match a.theme {
            ThemeMode::System => desktop.dark,
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
        };
        // Switches off what designs do by themselves, not what was asked for.
        let own = palette.filter(|_| cfg.artwork.dynamic_colors);
        let mut l = crate::designs::look(cfg.general.design, dark, a.compact, own, desktop);
        if !cfg.artwork.dynamic_colors {
            l.wash = 0.0;
        }

        if let Auto::Set(bg) = a.background_color {
            let bg = bg.color();
            // Keep the hierarchy of the design but on readable ink.
            if contrast(l.text, bg) < 7.0 {
                l.text = ink_on(bg);
                l.dim = mix(bg, l.text, 0.66);
                l.faint = mix(bg, l.text, 0.2);
                l.line = mix(bg, l.text, 0.14);
            }
            l.panel = bg;
            l.dark = luma(bg) < 0.5;
            l.accent = ensure_contrast(l.accent, bg, 2.6);
        }
        let accent = match a.accent_source {
            AccentSource::Design => None,
            AccentSource::System => Some(desktop.accent),
            AccentSource::Artwork => palette.map(|p| tone(p.vibrant, 0.85, 0.45..=0.95)),
            AccentSource::Custom => Some(a.accent_color.color()),
        };
        if let Some(c) = accent {
            l.accent = ensure_contrast(c, l.panel, 2.6);
        }
        l.on_accent = ink_on(l.accent);

        l.opacity = a.opacity.or(l.opacity);
        l.radius = a.corner_radius.or(l.radius);
        l.border = a.border_width.or(l.border);
        l.shadow = a.shadow.or(l.shadow);
        l.gradients = a.gradients;
        l.width = a.width.or(l.width).max(l.min_width);
        l.pad = a.padding.or(l.pad);
        l.gap = a.spacing;
        if a.icon_style != IconStyle::Auto {
            l.icons = a.icon_style;
        }
        l.icon_set = a.icon_set;
        l.icons = l.icon_set.nearest(l.icons);
        l.solid_icons = a.solid_icons && l.icon_set.has(IconStyle::Fill);

        let t = &cfg.typography;
        l.family = fonts::choose(t.font, l.family);
        l.text_scale = t.size;
        l.title_weight = t.weight.or(l.title_weight);
        match t.align {
            TextAlign::Auto => {}
            TextAlign::Left => l.align = Align::Min,
            TextAlign::Center => l.align = Align::Center,
        }

        let c = &cfg.controls;
        if c.button_style != ButtonStyle::Auto {
            l.button = c.button_style;
        }
        l.button_size = c.button_size.or(l.button_size);
        l.button_gap = c.button_spacing.or(l.button_gap);
        if c.layout != ControlLayout::Auto {
            l.layout = c.layout;
        }
        if c.progress_style != ProgressStyle::Auto {
            l.bar = c.progress_style;
        }
        l.bar_height = c.progress_height.or(l.bar_height);
        if c.progress_handle != HandleMode::Auto {
            l.handle = c.progress_handle;
        }

        let r = &cfg.artwork;
        l.art = r.show;
        l.art_size = r.size.or(l.art_size);
        if l.art_size.is_infinite() {
            l.art_size = l.width - l.pad * 2.0;
        }
        l.art_radius = r.corner_radius.or(l.art_radius);
        l.art_shadow = r.shadow.or(l.art_shadow);
        l.wash = r.wash.or(l.wash);
        if r.position != ArtPosition::Auto {
            l.art_side = r.position;
        }
        if r.transition != ArtAnim::Auto {
            l.art_anim = r.transition;
        }
        if cfg.motion.open_animation != WindowAnim::Auto {
            l.open = cfg.motion.open_animation;
        }
        if cfg.motion.close_animation != WindowAnim::Auto {
            l.close = cfg.motion.close_animation;
        }
        l
    }

    /// A text style in the look's typeface at the user's text size.
    pub fn ty(&self, size: f32, weight: f32, color: Color32) -> Type {
        Type::new(self.family, size * self.text_scale, weight, color)
    }

    /// Height of a line of text at `size`.
    pub fn row(&self, size: f32) -> f32 {
        (size * self.text_scale * 1.3).round()
    }
}
