//! What a design draws with: the session on display, the resolved look and a
//! set of interactive controls. Designs decide where things go and may draw
//! their own controls; behaviour, accessibility and settings live here.

use std::sync::Arc;

use egui::{
    Align, Color32, CornerRadius, CursorIcon, Id, Painter, Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2,
    WidgetInfo, pos2, vec2,
};

use super::{look::Look, state::State};
use crate::{
    config::*,
    media::{Art, Caps, Command, Playback, Repeat},
    ui::{
        backdrop::Glass,
        fonts::icon_family,
        gallery::Variant,
        icons,
        motion::Motion,
        paint::{self, alpha, black, mix, white},
        text::{self, Type},
    },
};

/// Something the user did on the flyout.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Media(Command),
    Skip(f64),
    Volume(f32),
    Nudge(f32),
    Mute,
    /// Show the next open player.
    Cycle,
    Close,
    Pin,
    Settings,
    StartDrag,
    Design(Design),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Condition {
    Ready,
    Loading,
    Idle,
    Failed,
}

/// The session on display, flattened for drawing.
#[derive(Clone, Debug)]
pub struct Shown {
    pub condition: Condition,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub source: String,
    pub playback: Playback,
    pub position: f64,
    pub duration: f64,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub volume: Option<f32>,
    pub caps: Caps,
    pub art: Option<Arc<Art>>,
    /// Number of open players.
    pub players: usize,
}

impl Shown {
    pub fn playing(&self) -> bool {
        self.playback == Playback::Playing
    }
    pub fn fraction(&self) -> f32 {
        if self.duration > 0.0 { (self.position / self.duration).clamp(0.0, 1.0) as f32 } else { 0.0 }
    }
}

/// One transport button as configured.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item {
    pub key: &'static str,
    pub icon: char,
    pub label: &'static str,
    pub enabled: bool,
    pub on: bool,
}

/// How far a control has moved into each interaction state, 0..=1.
#[derive(Clone, Copy, Debug)]
pub struct Feel {
    pub hover: f32,
    pub press: f32,
    pub on: f32,
}

/// Colours of a track.
#[derive(Clone, Copy, Debug)]
pub struct Ink {
    pub fill: Color32,
    pub track: Color32,
    pub knob: Color32,
}

pub struct View<'a> {
    pub ui: &'a mut Ui,
    /// Paints to the flyout's layer.
    pub p: Painter,
    pub cfg: &'a Config,
    pub look: Look,
    pub s: &'a Shown,
    pub state: &'a mut State,
    pub glass: Option<Glass>,
    pub see_through: bool,
    pub motion: Motion,
    pub pinned: bool,
    pub id: Id,
    pub actions: Vec<Action>,
    /// Progress of the track-change transition, eased 0..=1.
    pub swap: f32,
    /// Seconds since the flyout opened, for staggered entrances. Long ago if
    /// nothing is to move.
    pub age: f32,
    /// Seconds since the flyout opened.
    pub since_open: f32,
}

impl View<'_> {
    pub fn send(&mut self, a: Action) {
        self.actions.push(a);
    }

    /// Scales a gap by the spacing setting.
    pub fn gap(&self, v: f32) -> f32 {
        v * self.look.gap
    }

    // Interaction

    /// Registers a control. Every clickable thing on the flyout goes through
    /// here, so all of them have a role, a name and a focus ring.
    pub fn control(&mut self, key: &str, rect: Rect, sense: Sense, enabled: bool, info: impl Fn() -> WidgetInfo) -> Response {
        let sense = if enabled { sense } else { Sense::hover() };
        let r = self.ui.interact(rect, self.id.with(key), sense);
        r.widget_info(info);
        if self.cfg.advanced.show_bounds {
            let c = Color32::from_rgb(255, 60, 160);
            self.p.rect_stroke(rect, 0.0, Stroke::new(1.0, alpha(c, 0.8)), StrokeKind::Inside);
        }
        r
    }

    /// Animated interaction state of a control.
    pub fn feel(&self, r: &Response, on: bool) -> Feel {
        let quick = self.motion.quick();
        let ctx = self.ui.ctx();
        let hover = self.motion.hover && (r.hovered() || r.is_pointer_button_down_on());
        Feel {
            hover: ctx.animate_bool_with_time(r.id.with("hover"), hover, quick),
            press: ctx.animate_bool_with_time(r.id.with("press"), r.is_pointer_button_down_on(), quick * 0.5),
            on: ctx.animate_bool_with_time(r.id.with("on"), on, quick),
        }
    }

    /// Keyboard focus indicator. Only shown when focus came from the keyboard.
    pub fn focus_ring(&self, r: &Response, rect: Rect, radius: f32) {
        if r.has_focus() && !r.is_pointer_button_down_on() {
            let outer = rect.expand(3.0);
            self.p.rect_stroke(outer, paint::round(radius + 3.0), Stroke::new(2.0, self.look.accent), StrokeKind::Inside);
        }
    }

    /// A button without any painting of its own.
    pub fn bare_button(&mut self, key: &str, rect: Rect, label: &str, enabled: bool, selected: Option<bool>) -> Response {
        let r = self.control(key, rect, Sense::click(), enabled, || match selected {
            Some(on) => WidgetInfo::selected(Role::Button, enabled, on, label),
            None => WidgetInfo::labeled(Role::Button, enabled, label),
        });
        if enabled { r.on_hover_cursor(CursorIcon::PointingHand) } else { r }
    }

    // Surfaces

    /// What shows through a translucent surface.
    fn behind(&mut self, rect: Rect, radius: f32) -> bool {
        match self.cfg.appearance.backdrop {
            Backdrop::Desktop => {
                if let Some(g) = self.glass {
                    paint::image(&self.p, rect, radius, g.texture, g.uv(rect), Color32::WHITE);
                    return true;
                }
                if self.see_through && self.cfg.appearance.blur_intensity < 1.0 {
                    return true;
                }
                // Without a picture of the desktop the cover stands in.
                self.cfg.artwork.dynamic_colors && self.paint_wash(rect, radius, 1.0)
            }
            Backdrop::Artwork => self.paint_wash(rect, radius, 1.0),
            Backdrop::None => false,
        }
    }

    /// The blurred cover across `rect`.
    pub fn paint_wash(&mut self, rect: Rect, radius: f32, strength: f32) -> bool {
        let Some(art) = self.s.art.clone() else { return false };
        // Show the middle band of the square cover without distorting it.
        let k = (rect.height() / rect.width()).min(1.0);
        let w = (rect.width() / rect.height()).min(1.0);
        let uv = Rect::from_center_size(pos2(0.5, 0.5), vec2(w, k) * 0.8);
        let ctx = self.ui.ctx().clone();
        if let Some(old) = self.state.previous.clone().filter(|_| self.swap < 1.0) {
            let id = self.state.gallery.get(&ctx, &old, 48.0, Variant::Wash);
            paint::image(&self.p, rect, radius, id, uv, white(strength));
        }
        let id = self.state.gallery.get(&ctx, &art, 48.0, Variant::Wash);
        let a = if self.state.previous.is_some() { self.swap } else { 1.0 };
        paint::image(&self.p, rect, radius, id, uv, white(strength * a));
        true
    }

    /// A panel: shadow, backdrop, tint, wash and border.
    pub fn surface(&mut self, rect: Rect, radius: f32, tint: Color32) {
        let l = &self.look;
        let (shadow, dark, wash, border, line) = (l.shadow, l.dark, l.wash, l.border, l.line);
        let opacity = l.opacity;
        if shadow > 0.0 {
            let k = if dark { 0.62 } else { 0.34 };
            paint::shadow(&self.p, rect, radius, vec2(0.0, 10.0), 30.0, black(k * shadow));
            paint::shadow(&self.p, rect, radius, vec2(0.0, 2.0), 7.0, black(k * 0.6 * shadow));
        }
        if opacity < 1.0 {
            self.behind(rect, radius);
        }
        self.p.rect_filled(rect, paint::round(radius), alpha(tint, opacity));
        if wash > 0.0 {
            self.paint_wash(rect, radius, wash * if dark { 0.55 } else { 0.4 });
        }
        if border > 0.0 {
            self.p.rect_stroke(rect, paint::round(radius), Stroke::new(border, line), StrokeKind::Inside);
        }
    }

    // Text

    pub fn title_text(&self) -> &str {
        match self.s.condition {
            Condition::Ready if self.s.title.is_empty() => "Unknown title",
            Condition::Ready => &self.s.title,
            Condition::Loading => "",
            Condition::Idle => "Nothing playing",
            Condition::Failed => "Media controls unavailable",
        }
    }

    pub fn artist_text(&self) -> &str {
        match self.s.condition {
            Condition::Ready if !self.cfg.media.show_artist => "",
            Condition::Ready => &self.s.artist,
            Condition::Loading => "",
            Condition::Idle => "Start something in any media app",
            Condition::Failed => "Trying to reconnect\u{2026}",
        }
    }

    pub fn album_text(&self) -> &str {
        if self.s.condition == Condition::Ready && self.cfg.media.show_album { &self.s.album } else { "" }
    }

    pub fn source_text(&self) -> &str {
        if self.cfg.media.show_source { &self.s.source } else { "" }
    }

    /// Artist and album on one line.
    pub fn credit(&self) -> String {
        let (a, b) = (self.artist_text(), self.album_text());
        match (a.is_empty(), b.is_empty()) {
            (false, false) => format!("{a} \u{00B7} {b}"),
            _ => format!("{a}{b}"),
        }
    }

    /// A line of track information: glides when too long, slides in when the
    /// track changes and shimmers while nothing is known yet.
    pub fn line(&mut self, rect: Rect, ty: &Type, align: Align, text: &str) {
        if self.s.condition == Condition::Loading {
            let t = self.ui.input(|i| i.time) as f32;
            let pulse = if self.motion.still() { 0.5 } else { 0.5 + 0.5 * (t * 3.2 + rect.top() * 0.03).sin() };
            let h = ty.size * 0.72;
            let w = rect.width() * (0.42 + 0.3 * ((ty.size * 7.3).sin() * 0.5 + 0.5));
            let bar = Rect::from_min_size(
                pos2(align.align_size_within_range(w, rect.x_range()).min, rect.center().y - h * 0.5),
                vec2(w, h),
            );
            self.p.rect_filled(bar, paint::round(h * 0.3), alpha(ty.color, 0.1 + 0.1 * pulse));
            if !self.motion.still() {
                self.ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
            }
            return;
        }
        if text.is_empty() {
            return;
        }
        let k = self.swap;
        let ty = ty.clone().color(alpha(ty.color, k));
        let rect = rect.translate(vec2((1.0 - k) * 14.0 * self.state.direction, 0.0));
        let speed = (self.cfg.typography.marquee && !self.motion.still()).then_some(self.cfg.typography.marquee_speed);
        text::marquee(&self.p, rect, align, &ty, text, self.state.changed, speed);
    }

    pub fn icon(&self, at: Pos2, size: f32, icon: char, color: Color32) {
        text::icon(&self.p, at, size, self.icon_font(false), icon, color);
    }

    /// Lit toggles are filled when the solid icons are on; otherwise only
    /// their dot shows that they are on.
    fn icon_font(&self, on: bool) -> egui::FontFamily {
        let solid = on && self.look.solid_icons;
        icon_family(self.look.icon_set, if solid { IconStyle::Fill } else { self.look.icons })
    }

    // Artwork

    /// The cover, with its click action, transition and fallback.
    pub fn cover(&mut self, rect: Rect, radius: f32) -> Response {
        let shadow = self.look.art_shadow;
        if shadow > 0.0 {
            let d = rect.width();
            paint::shadow(&self.p, rect, radius, vec2(0.0, d * 0.035), d * 0.13, black(0.75 * shadow));
        }
        let r = self.cover_hit(rect);
        self.cover_picture(rect, radius);
        self.focus_ring(&r, rect, radius);
        r
    }

    pub fn cover_hit(&mut self, rect: Rect) -> Response {
        let click = self.cfg.artwork.click;
        let label = match click {
            ArtClick::PlayPause => "Cover, play or pause",
            ArtClick::Open => "Cover, open the player",
            ArtClick::None => "Cover",
        };
        let enabled = click != ArtClick::None && self.s.condition == Condition::Ready;
        let r = if enabled {
            self.bare_button("cover", rect, label, true, None)
        } else {
            // Leaves drags to the panel underneath.
            self.ui.interact(Rect::NOTHING, self.id.with("cover"), Sense::hover())
        };
        if r.clicked() {
            self.send(Action::Media(if click == ArtClick::Open { Command::Open } else { Command::PlayPause }));
        }
        r
    }

    /// Only the picture, including the change from one cover to the next.
    pub fn cover_picture(&mut self, rect: Rect, radius: impl Into<CornerRadius>) {
        let radius = radius.into();
        let k = self.swap;
        let anim = if k >= 1.0 { ArtAnim::None } else { self.look.art_anim };
        let (new, old) = (self.s.art.clone(), self.state.previous.clone());
        let full = paint::FULL_UV;
        match anim {
            ArtAnim::None => self.one_cover(new.as_ref(), rect, radius, full, 1.0),
            ArtAnim::Crossfade | ArtAnim::Auto => {
                self.one_cover(old.as_ref(), rect, radius, full, 1.0);
                self.one_cover(new.as_ref(), rect, radius, full, k);
            }
            ArtAnim::Zoom => {
                self.one_cover(old.as_ref(), rect, radius, full.shrink(0.12 * k), 1.0);
                self.one_cover(new.as_ref(), rect, radius, full.shrink(0.16 * (1.0 - k)), k);
            }
            ArtAnim::Slide => {
                // Both covers move inside the same frame, like a film strip.
                let d = self.state.direction;
                let x = rect.width() * (1.0 - k) * d;
                let clip = self.p.clip_rect();
                let p = self.p.clone();
                self.p.set_clip_rect(clip.intersect(rect));
                self.one_cover(old.as_ref(), rect.translate(vec2(x - rect.width() * d, 0.0)), radius, full, 1.0);
                self.one_cover(new.as_ref(), rect.translate(vec2(x, 0.0)), radius, full, 1.0);
                self.p = p;
            }
        }
    }

    fn one_cover(&mut self, art: Option<&Arc<Art>>, rect: Rect, radius: CornerRadius, uv: Rect, a: f32) {
        let c = &self.cfg.artwork;
        let Some(art) = art else { return self.no_cover(rect, radius, a) };
        let points = self.p.pixels_per_point();
        let variant = Variant::Cover { blur: c.blur * points, saturation: c.saturation };
        let ctx = self.ui.ctx().clone();
        let id = self.state.gallery.get(&ctx, art, rect.width() * points, variant);
        paint::image(&self.p, rect, radius, id, uv, white(a));
    }

    /// Stands in for a missing cover.
    fn no_cover(&mut self, rect: Rect, radius: CornerRadius, a: f32) {
        let l = &self.look;
        // Seeded by the album, so a track always gets the same picture.
        let seed =
            self.s.album.bytes().chain(self.s.artist.bytes()).fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
        let hue = egui::ecolor::Hsva::new((seed % 360) as f32 / 360.0, 0.45, if l.dark { 0.16 } else { 0.5 }, 1.0);
        let base: Color32 = if self.s.condition == Condition::Ready { hue.into() } else { mix(l.panel, l.text, 0.12) };
        let ink = paint::ink_on(base);
        self.p.rect_filled(rect, radius, alpha(base, a));
        let d = rect.width();
        match self.cfg.artwork.fallback {
            ArtFallback::Pattern if self.s.condition == Condition::Ready => {
                let c = rect.left_bottom() + vec2(d * ((seed >> 4) % 60) as f32 / 100.0, -d * 0.1);
                for i in 1..12 {
                    let w = d * (0.008 + 0.028 * ((seed >> i) % 3) as f32 / 2.0);
                    // Grooves, cut off where the rounded corners begin.
                    let corner = f32::from(radius.nw.max(radius.ne));
                    let mut run = Vec::new();
                    for k in 0..=160 {
                        let q = c + Vec2::angled(std::f32::consts::TAU * k as f32 / 160.0) * d * 0.1 * i as f32;
                        if paint::sdf(q, rect.shrink(w * 0.5), corner) <= 0.0 {
                            run.push(q);
                        } else if run.len() > 1 {
                            self.p.line(std::mem::take(&mut run), Stroke::new(w, alpha(ink, 0.22 * a)));
                        } else {
                            run.clear();
                        }
                    }
                    if run.len() > 1 {
                        self.p.line(run, Stroke::new(w, alpha(ink, 0.22 * a)));
                    }
                }
            }
            ArtFallback::Initials if !self.s.title.is_empty() => {
                let name = if self.s.album.is_empty() { &self.s.title } else { &self.s.album };
                let initials: String =
                    name.split_whitespace().filter_map(|w| w.chars().next()).take(2).flat_map(char::to_uppercase).collect();
                let mut ty = self.look.ty(d * 0.36, 700.0, alpha(ink, 0.85 * a));
                ty.size = d * 0.36;
                ty.draw(&self.p, rect, Align::Center, &initials);
            }
            _ => self.icon(rect.center(), d * 0.36, icons::MUSIC_NOTE, alpha(ink, 0.5 * a)),
        }
    }

    // Buttons

    /// The playback buttons the user wants, in their order.
    pub fn items(&self) -> Vec<Item> {
        let (c, s, caps) = (&self.cfg.controls, self.s, self.s.caps);
        let live = s.condition == Condition::Ready;
        c.order
            .iter()
            .filter_map(|key| {
                let (show, key, icon, label, enabled, on) = match key.as_str() {
                    "shuffle" => (c.show_shuffle, "shuffle", icons::SHUFFLE, "Shuffle", caps.shuffle, s.shuffle),
                    "rewind" => (c.show_skip, "rewind", icons::REWIND, "Skip back", caps.seek, false),
                    "previous" => (c.show_previous, "previous", icons::SKIP_BACK, "Previous", caps.previous, false),
                    "play" => {
                        let label = if s.playing() { "Pause" } else { "Play" };
                        (c.show_play, "play", if s.playing() { icons::PAUSE } else { icons::PLAY }, label, caps.play_pause, false)
                    }
                    "next" => (c.show_next, "next", icons::SKIP_FORWARD, "Next", caps.next, false),
                    "forward" => (c.show_skip, "forward", icons::FAST_FORWARD, "Skip forward", caps.seek, false),
                    "repeat" => {
                        let (icon, label) = match s.repeat {
                            Repeat::Off => (icons::REPEAT, "Repeat: off"),
                            Repeat::All => (icons::REPEAT, "Repeat: all"),
                            Repeat::One => (icons::REPEAT_ONCE, "Repeat: one"),
                        };
                        (c.show_repeat, "repeat", icon, label, caps.repeat, s.repeat != Repeat::Off)
                    }
                    _ => return None,
                };
                show.then_some(Item { key, icon, label, enabled: enabled && live, on })
            })
            .collect()
    }

    /// Carries out a transport button.
    pub fn press(&mut self, item: &Item) {
        let skip = f64::from(self.cfg.controls.skip_seconds);
        let a = match item.key {
            "shuffle" => Action::Media(Command::Shuffle(!self.s.shuffle)),
            "rewind" => Action::Skip(-skip),
            "previous" => Action::Media(Command::Previous),
            "next" => Action::Media(Command::Next),
            "forward" => Action::Skip(skip),
            "repeat" => Action::Media(Command::Repeat(self.s.repeat.next())),
            _ => Action::Media(Command::PlayPause),
        };
        self.send(a);
    }

    /// Places `items` in `area`. `play` is the play button's width relative
    /// to the others. Shrinks gaps, then buttons, rather than overflow.
    pub fn place(&self, items: &[Item], area: Rect, play: f32) -> Vec<Rect> {
        let l = &self.look;
        let units: f32 = items.iter().map(|i| if i.key == "play" { play } else { 1.0 }).sum();
        let gaps = items.len().saturating_sub(1) as f32;
        let mut size = l.button_size;
        let mut gap = l.button_gap * l.gap;
        if units * size + gaps * gap > area.width() {
            gap = ((area.width() - units * size) / gaps.max(1.0)).clamp(0.0, gap);
            size = size.min((area.width() - gaps * gap) / units.max(1.0));
        }
        if l.layout == ControlLayout::Spread {
            gap = (area.width() - units * size) / gaps.max(1.0);
        }
        let total = units * size + gaps * gap;
        let mut x = if l.layout == ControlLayout::Center || items.len() == 1 && l.layout == ControlLayout::Spread {
            area.center().x - total * 0.5
        } else {
            area.left()
        };
        items
            .iter()
            .map(|i| {
                let w = size * if i.key == "play" { play } else { 1.0 };
                let r = Rect::from_center_size(pos2(x + w * 0.5, area.center().y), Vec2::splat(w));
                x += w + gap;
                r
            })
            .collect()
    }

    /// Draws one round button. `primary` gives it the accent fill.
    pub fn round_button(&mut self, item: &Item, rect: Rect, icon_size: f32, primary: bool) -> bool {
        let r = self.bare_button(item.key, rect, item.label, item.enabled, item.on.then_some(true));
        let f = self.feel(&r, item.on);
        let l = self.look.clone();
        let off = if item.enabled { 1.0 } else { 0.35 };
        let body = rect.shrink(rect.width() * 0.04 * f.press);
        let radius = body.width() * 0.5;
        let ink = if primary {
            let fill = mix(l.accent, l.text, 0.12 * f.hover);
            self.p.rect_filled(body, paint::round(radius), alpha(fill, off * (1.0 - 0.15 * f.press)));
            l.on_accent
        } else {
            match l.button {
                ButtonStyle::Filled => {
                    self.p.rect_filled(body, paint::round(radius), alpha(l.text, off * (0.08 + 0.07 * f.hover)));
                }
                ButtonStyle::Outline => {
                    let c = alpha(mix(l.text, l.accent, f.on), off * (0.28 + 0.3 * f.hover));
                    self.p.rect_stroke(body, paint::round(radius), Stroke::new(1.25, c), StrokeKind::Inside);
                }
                _ => {
                    self.p.rect_filled(body, paint::round(radius), alpha(l.text, off * 0.09 * f.hover));
                }
            }
            mix(mix(l.text, l.accent, f.on), l.text, 0.15 * f.hover * (1.0 - f.on))
        };
        let size = icon_size * (1.0 - 0.1 * f.press);
        if item.key == "play" {
            self.play_glyph(rect.center(), size, alpha(ink, off));
        } else {
            self.icon(rect.center(), size, item.icon, alpha(ink, off));
        }
        if f.on > 0.0 && !primary {
            let at = rect.center() + vec2(0.0, size * 0.5 + 5.0);
            self.p.circle_filled(at, 1.7 * f.on, l.accent);
        }
        self.focus_ring(&r, rect, rect.width() * 0.5);
        self.tip(&r, item.label);
        r.clicked()
    }

    /// The play symbol turning into the pause symbol and back.
    pub fn play_glyph(&self, at: Pos2, size: f32, color: Color32) {
        if self.s.playback == Playback::Loading {
            let t = self.ui.input(|i| i.time) as f32;
            let a = if self.motion.still() { 0.0 } else { t * 5.0 };
            paint::arc(&self.p, at, size * 0.38, size * 0.1, a, a + 4.2, color);
            if !self.motion.still() {
                self.ui.ctx().request_repaint();
            }
            return;
        }
        let k = self.ui.ctx().animate_bool_with_time(self.id.with("glyph"), self.s.playing(), self.motion.quick());
        // Solid unless turned off: it is the one symbol that must stand out.
        let f = self.icon_font(true);
        for (icon, k) in [(icons::PAUSE, k), (icons::PLAY, 1.0 - k)] {
            if k > 0.01 {
                // The triangle's visual centre sits left of its box.
                let nudge = if icon == icons::PLAY { size * 0.03 } else { 0.0 };
                text::icon(&self.p, at + vec2(nudge, 0.0), size * (0.55 + 0.45 * k), f.clone(), icon, alpha(color, k));
            }
        }
    }

    /// Transport as a row of round buttons with an accented play button.
    pub fn transport(&mut self, area: Rect, play: f32, icon: f32) {
        let items = self.items();
        let rects = self.place(&items, area, play);
        for (item, rect) in items.iter().zip(rects) {
            let primary = item.key == "play";
            let k = if primary { play * 0.46 } else { icon };
            if self.round_button(item, rect, rect.width() * k / if primary { play } else { 1.0 }, primary) {
                self.press(item);
            }
        }
    }

    /// A small icon button that is not part of the transport.
    pub fn small_button(&mut self, key: &str, rect: Rect, icon: char, label: &str, on: bool) -> bool {
        let r = self.bare_button(key, rect, label, true, on.then_some(true));
        let f = self.feel(&r, on);
        let l = &self.look;
        let radius = (rect.height() * 0.5).min(l.radius.max(4.0));
        self.p.rect_filled(rect, paint::round(radius), alpha(l.text, 0.09 * f.hover));
        let c = mix(mix(l.dim, l.text, f.hover), l.accent, f.on);
        let fam = self.icon_font(on);
        text::icon(&self.p, rect.center(), rect.height() * 0.56 * (1.0 - 0.1 * f.press), fam, icon, c);
        self.focus_ring(&r, rect, radius);
        self.tip(&r, label);
        r.clicked()
    }

    pub fn pin_button(&mut self, rect: Rect) {
        let label = if self.pinned { "Unpin" } else { "Keep open" };
        if self.small_button("pin", rect, icons::PUSH_PIN, label, self.pinned) {
            self.send(Action::Pin);
        }
    }

    pub fn close_button(&mut self, rect: Rect) {
        if self.small_button("close", rect, icons::X, "Close", false) {
            self.send(Action::Close);
        }
    }

    pub fn settings_button(&mut self, rect: Rect) {
        if self.small_button("settings", rect, icons::GEAR_SIX, "Settings", false) {
            self.send(Action::Settings);
        }
    }

    /// Keeps hover labels short-lived and out of the way while pressing.
    pub fn tip(&self, r: &Response, text: &str) {
        if !r.is_pointer_button_down_on() && !text.is_empty() {
            r.clone().on_hover_text(text);
        }
    }

    /// The player's name. Switches player when several are open.
    pub fn source(&mut self, rect: Rect, ty: &Type, align: Align) {
        let name = self.source_text().to_owned();
        let many = self.s.players > 1;
        if name.is_empty() {
            return;
        }
        let extra = if many { ty.size + 4.0 } else { 0.0 };
        let w = (ty.width_of(&self.p, &name) + extra).min(rect.width());
        let hit = Rect::from_min_max(
            pos2(align.align_size_within_range(w, rect.x_range()).min, rect.top()),
            pos2(align.align_size_within_range(w, rect.x_range()).max, rect.bottom()),
        );
        let mut ty = ty.clone();
        if many {
            let r = self.bare_button("source", hit.expand2(vec2(6.0, 2.0)), &format!("{name}, switch player"), true, None);
            let f = self.feel(&r, false);
            ty.color = mix(ty.color, self.look.text, f.hover);
            self.icon(pos2(hit.right() - ty.size * 0.5, hit.center().y), ty.size, icons::CARET_DOWN, ty.color);
            self.focus_ring(&r, hit.expand2(vec2(4.0, 1.0)), 4.0);
            self.tip(&r, "Switch player");
            if r.clicked() {
                self.send(Action::Cycle);
            }
        }
        ty.draw(&self.p, Rect::from_min_max(hit.min, pos2(hit.right() - extra, hit.bottom())), Align::Min, &name);
    }

    // Progress

    /// The position to show: the one being dragged to, or the real one.
    pub fn shown_fraction(&self) -> f32 {
        self.state.scrub.or(self.state.landing).unwrap_or_else(|| self.s.fraction())
    }

    pub fn shown_position(&self) -> f64 {
        self.state.scrub.or(self.state.landing).map_or(self.s.position, |f| f64::from(f) * self.s.duration)
    }

    /// Elapsed and total (or remaining) time as configured.
    pub fn times(&self) -> Option<(String, String)> {
        if !self.cfg.controls.show_progress || self.s.condition != Condition::Ready || self.s.duration <= 0.0 {
            return None;
        }
        let at = self.shown_position();
        match self.cfg.controls.time {
            TimeDisplay::Hidden => None,
            TimeDisplay::Total => Some((text::time(at), text::time(self.s.duration))),
            TimeDisplay::Remaining => Some((text::time(at), format!("-{}", text::time(self.s.duration - at)))),
        }
    }

    /// Scrubbing behaviour over `hit`, measured along `track`.
    pub fn scrubber(&mut self, hit: Rect, track: Rect) -> Response {
        let enabled = self.s.caps.seek && self.s.duration > 0.0 && self.s.condition == Condition::Ready;
        let at = self.shown_fraction();
        let seconds = self.shown_position();
        let mut r = self.control("progress", hit, Sense::click_and_drag(), enabled, || {
            WidgetInfo::slider(enabled, seconds, "Position in seconds")
        });
        if enabled {
            r = r.on_hover_and_drag_cursor(CursorIcon::PointingHand);
        }
        // A sideways arrow moves the position, so it must not move the focus.
        if r.has_focus() {
            let filter = egui::EventFilter { horizontal_arrows: true, ..Default::default() };
            self.ui.memory_mut(|m| m.set_focus_lock_filter(r.id, filter));
        }
        let pointer = r.interact_pointer_pos().map(|q| ((q.x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0));
        if r.is_pointer_button_down_on() || r.dragged() {
            let scrub = pointer.or(Some(at));
            // Times drawn before the bar still show the old spot this frame.
            if scrub != self.state.scrub {
                self.ui.ctx().request_repaint();
            }
            self.state.scrub = scrub;
        }
        if r.clicked() || r.drag_stopped() {
            let f = pointer.or(self.state.scrub).unwrap_or(at);
            self.state.scrub = None;
            self.state.landing = Some(f);
            self.send(Action::Media(Command::Seek(f64::from(f) * self.s.duration)));
        }
        self.steps(&r, |v, n| v.send(Action::Skip(f64::from(n * v.cfg.controls.skip_seconds))));
        r
    }

    /// Increment and decrement requests from assistive technology.
    pub fn steps(&mut self, r: &Response, f: impl Fn(&mut Self, f32)) {
        use egui::accesskit::Action as A;
        let n = self.ui.input(|i| {
            i.num_accesskit_action_requests(r.id, A::Increment) as f32
                - i.num_accesskit_action_requests(r.id, A::Decrement) as f32
        });
        if n != 0.0 {
            f(self, n);
        }
    }

    pub fn ink(&self) -> Ink {
        Ink { fill: self.look.accent, track: self.look.faint, knob: self.look.accent }
    }

    /// A progress bar in the configured style, centred in `area`.
    pub fn progress(&mut self, area: Rect, ink: Ink) {
        let h = self.look.bar_height;
        let track = Rect::from_center_size(area.center(), vec2(area.width(), h));
        let hit = track.expand2(vec2(4.0, (9.0 - h * 0.5).max(3.0)));
        let r = self.scrubber(hit, track);
        let f = self.feel(&r, false);
        self.progress_body(track, ink, f);
        self.focus_ring(&r, track.expand(3.0), h * 0.5 + 3.0);
    }

    /// Paints the bar without handling input.
    pub fn progress_body(&mut self, track: Rect, ink: Ink, f: Feel) {
        let at = self.shown_fraction();
        let off = if self.s.caps.seek || self.s.condition != Condition::Ready { 1.0 } else { 0.8 };
        let x = track.left() + track.width() * at;
        match self.look.bar {
            ProgressStyle::Segments => {
                let n = (track.width() / 7.0).round().max(8.0) as usize;
                let lit = at * n as f32;
                paint::columns(&self.p, track, n, 2.0, |i| mix(ink.track, ink.fill, lit - i as f32));
            }
            ProgressStyle::Barcode => self.barcode(track, at, f.hover),
            _ => {
                let grow = f.hover.max(f.press) * 1.0;
                let t = track.expand2(vec2(0.0, grow));
                let round = paint::round(t.height() * 0.5);
                self.p.rect_filled(t, round, ink.track);
                // Clipping keeps the cap round at the start and the edge exact.
                let clip = self.p.clip_rect().intersect(t.with_max_x(x).expand2(vec2(0.0, 2.0)));
                self.p.with_clip_rect(clip).rect_filled(t, round, alpha(ink.fill, off));
            }
        }
        let grip = self.grip(f);
        if grip > 0.01 && self.s.duration > 0.0 {
            let c = pos2(x.clamp(track.left() + 1.0, track.right() - 1.0), track.center().y);
            if self.look.bar == ProgressStyle::Line {
                self.knob(c, ink, f, grip);
            } else {
                let w = track.height() + 6.0;
                self.p.rect_filled(Rect::from_center_size(c, vec2(3.0, w)), 1.5, alpha(ink.knob, grip));
            }
        }
    }

    /// How far a slider's grip has come out.
    pub fn grip(&self, f: Feel) -> f32 {
        match self.look.handle {
            HandleMode::Always => 1.0,
            HandleMode::Never => 0.0,
            _ => f.hover.max(f.press),
        }
    }

    /// The round grip. Fluent and Poster draw the system's two-part version.
    pub fn knob(&self, c: Pos2, ink: Ink, f: Feel, grip: f32) {
        if matches!(self.look.design, Design::Fluent | Design::Poster) {
            let l = &self.look;
            let outer = if l.dark { paint::rgb(0x454545) } else { Color32::WHITE };
            self.p.circle_filled(c + vec2(0.0, 0.5), 10.6 * grip, black(0.16));
            self.p.circle_filled(c, 10.0 * grip, outer);
            self.p.circle_filled(c, (5.2 + 1.8 * f.hover - 1.6 * f.press) * grip, ink.knob);
        } else {
            self.p.circle_filled(c, (5.0 + 1.5 * f.press) * grip, ink.knob);
        }
    }

    /// The cover's own colours as a timeline: played columns in full colour,
    /// the rest faded.
    pub fn barcode(&mut self, track: Rect, at: f32, hover: f32) {
        let l = &self.look;
        let quiet = mix(l.panel, l.text, if l.dark { 0.16 } else { 0.13 });
        let bars = self.state.palette.as_ref().map(|p| &p.bars);
        let n = ((track.width() / 4.0) as usize).clamp(20, 240);
        let (panel, plain, dark) = (l.panel, mix(l.panel, l.text, 0.5), l.dark);
        let lit = at * n as f32;
        paint::columns(&self.p, track, n, 1.0, |i| {
            let own = bars.map_or(plain, |b| b[i * b.len() / n]);
            // Very dark or very light columns still need to show.
            let own = paint::ensure_contrast(own, panel, if dark { 1.7 } else { 1.35 });
            let rest = mix(quiet, own, 0.12 + 0.22 * hover);
            mix(rest, own, lit - i as f32)
        });
    }

    // Volume

    pub fn volume_icon(&self) -> char {
        match self.s.volume {
            Some(v) if v <= 0.0 => icons::SPEAKER_X,
            Some(v) if v < 0.4 => icons::SPEAKER_LOW,
            _ => icons::SPEAKER_HIGH,
        }
    }

    pub fn has_volume(&self) -> bool {
        self.cfg.controls.show_volume && self.s.volume.is_some()
    }

    pub fn mute_button(&mut self, rect: Rect) {
        let label = if self.s.volume == Some(0.0) { "Unmute" } else { "Mute" };
        if self.small_button("mute", rect, self.volume_icon(), label, false) {
            self.send(Action::Mute);
        }
    }

    /// Volume behaviour over `hit`, measured along `track`.
    pub fn volume_drag(&mut self, hit: Rect, track: Rect, vertical: bool) -> Response {
        let v = self.s.volume.unwrap_or(0.0);
        let enabled = self.s.volume.is_some();
        let r = self
            .control("volume", hit, Sense::click_and_drag(), enabled, || {
                WidgetInfo::slider(enabled, f64::from(v * 100.0).round(), "Volume")
            });
        let r = if enabled { r.on_hover_and_drag_cursor(CursorIcon::PointingHand) } else { r };
        if r.has_focus() {
            let filter = egui::EventFilter { vertical_arrows: true, ..Default::default() };
            self.ui.memory_mut(|m| m.set_focus_lock_filter(r.id, filter));
        }
        // A quick tap goes down and up within one frame, so it only shows as a click.
        let held = r.is_pointer_button_down_on() || r.dragged() || r.clicked();
        if let Some(q) = r.interact_pointer_pos().filter(|_| held) {
            let f = if vertical { (track.bottom() - q.y) / track.height() } else { (q.x - track.left()) / track.width() };
            let f = f.clamp(0.0, 1.0);
            if (f - v).abs() > 0.002 {
                self.send(Action::Volume(f));
            }
        }
        self.steps(&r, |v, n| v.send(Action::Nudge(n)));
        r
    }

    /// Volume eased between values, so that clicks and scrolls glide.
    pub fn shown_volume(&self) -> f32 {
        self.ui.ctx().animate_value_with_time(
            self.id.with("volume-shown"),
            self.s.volume.unwrap_or(0.0),
            self.motion.quick() * 0.6,
        )
    }

    /// A horizontal volume slider centred in `area`.
    pub fn volume(&mut self, area: Rect, ink: Ink, height: f32) {
        let track = Rect::from_center_size(area.center(), vec2(area.width(), height));
        let r = self.volume_drag(track.expand2(vec2(4.0, 9.0)), track, false);
        let f = self.feel(&r, false);
        let v = self.shown_volume();
        let x = track.left() + track.width() * v;
        let round = paint::round(height * 0.5);
        self.p.rect_filled(track, round, ink.track);
        self.p.with_clip_rect(self.p.clip_rect().intersect(track.with_max_x(x))).rect_filled(track, round, ink.fill);
        let grip = self.grip(f);
        if grip > 0.01 {
            self.knob(pos2(x, track.center().y), ink, f, grip);
        }
        self.focus_ring(&r, track.expand(3.0), height);
    }
}
