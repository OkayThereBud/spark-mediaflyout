//! Renders the flyout to PNG files without opening a window.
//!
//! `cargo run --example snapshot -- <folder> [filter]`

use std::{collections::BTreeMap, path::PathBuf};

use egui::{Color32, Context, Event, Pos2, RawInput, Rect, pos2, vec2};
use spark_mediaflyout::{
    app::gpu::Offscreen,
    config::*,
    flyout::{Desktop, Flyout, Frame},
    media::{Command, Event as MediaEvent, Player, Session},
    ui::{
        backdrop::{Backdrop, PixelRect},
        fonts,
        motion::{Motion, Stage},
        wallpaper,
    },
};

struct Shot {
    cfg: Config,
    dark: bool,
    scale: f32,
    track: usize,
    paused: bool,
    /// Where to click at the start.
    click: Option<Pos2>,
    stage: Option<f32>,
    real: Option<Vec<Session>>,
    silent: bool,
}

impl Shot {
    fn new(design: Design, dark: bool) -> Self {
        let mut cfg = Config::default();
        cfg.general.design = design;
        cfg.appearance.theme = if dark { ThemeMode::Dark } else { ThemeMode::Light };
        Self { cfg, dark, scale: 2.0, track: 0, paused: false, click: None, stage: None, real: None, silent: false }
    }
    fn with(mut self, f: impl FnOnce(&mut Self)) -> Self {
        f(&mut self);
        self
    }
}

const MARGIN: f32 = 44.0;

fn take(off: &mut Offscreen, shot: &Shot) -> image::RgbaImage {
    off.reset();
    let cfg = &shot.cfg;
    let ctx = Context::default();
    fonts::install(&ctx, cfg);
    fonts::install_fallback(&ctx);
    let desktop = Desktop { dark: shot.dark, ..Default::default() };
    let size = Flyout::size(cfg, &desktop) + vec2(MARGIN, MARGIN) * 2.0;
    let px = [(size.x * shot.scale) as u32, (size.y * shot.scale) as u32];
    let wall = wallpaper::render(px[0], px[1], shot.dark);
    let mut backdrop = Backdrop::default();
    backdrop.set(Some(wallpaper::snapshot(&wall, PixelRect { x: 0, y: 0, w: px[0] as i32, h: px[1] as i32 })));
    let (tx, _rx) = std::sync::mpsc::channel();
    let mut player = Player::new(cfg, (shot.real.is_some() || shot.silent).then_some(tx));
    if let Some(list) = &shot.real {
        player.on_event(MediaEvent::Sessions(list.clone()));
    }
    for _ in 0..shot.track {
        player.command(Command::Next);
    }
    player.command(Command::Seek(83.0));
    if shot.paused {
        player.command(Command::PlayPause);
    }
    let mut flyout = Flyout::new("snapshot");
    let mut texture = None;
    let frames = 14;
    for i in 0..frames {
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(10.0 + f64::from(i) * 0.1),
            max_texture_side: Some(off.gpu.max_texture_side()),
            ..Default::default()
        };
        if let Some(v) = input.viewports.get_mut(&input.viewport_id) {
            v.native_pixels_per_point = Some(shot.scale);
        }
        if let Some(p) = shot.click {
            let pos = p + vec2(MARGIN, MARGIN);
            input.events.push(Event::PointerMoved(pos));
            if let pressed @ 2..4 = i {
                let (button, modifiers) = (egui::PointerButton::Primary, egui::Modifiers::NONE);
                input.events.push(Event::PointerButton { pos, button, pressed: pressed == 2, modifiers });
            }
        }
        let out = ctx.run_ui(input, |ui| {
            let t = texture.get_or_insert_with(|| {
                let image = egui::ColorImage::from_rgba_unmultiplied([px[0] as usize, px[1] as usize], wall.as_raw());
                ui.ctx().load_texture("wall", image, Default::default())
            });
            let full = ui.ctx().content_rect();
            ui.painter().image(t.id(), full, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            let glass = backdrop.glass(ui.ctx(), cfg.appearance.blur_intensity, [0, 0], shot.scale);
            let stage = shot.stage.map(|t| Stage {
                anim: spark_mediaflyout::flyout::Look::resolve(cfg, &desktop, None).open,
                t: Motion::new(cfg, false).ease(t),
                edge: vec2(0.0, 1.0),
                fold: None,
            });
            let frame = Frame { desktop, glass, stage, ..Default::default() };
            flyout.show(ui, pos2(MARGIN, MARGIN), cfg, &mut player, &frame);
        });
        if i + 1 == frames {
            return off.image(&ctx, out, px, Color32::BLACK).expect("render");
        }
        off.skip(out);
    }
    unreachable!()
}

fn main() {
    spark_mediaflyout::logging::init();
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().unwrap_or_else(|| "target/snapshots".into()));
    let filter = args.next().unwrap_or_default();
    std::fs::create_dir_all(&dir).expect("create folder");

    let mut shots: BTreeMap<String, Shot> = BTreeMap::new();
    for d in Design::ALL.iter().copied() {
        let k = d.key();
        for (theme, dark) in [("dark", true), ("light", false)] {
            shots.insert(format!("{k}-{theme}"), Shot::new(d, dark));
        }
        shots.insert(format!("{k}-compact"), Shot::new(d, true).with(|s| s.cfg.appearance.compact = true));
        for track in 1..5 {
            shots.insert(format!("{k}-track{track}"), Shot::new(d, track % 2 == 0).with(|s| s.track = track));
        }
        shots.insert(format!("{k}-loading"), Shot::new(d, true).with(|s| s.silent = true));
        shots.insert(
            format!("{k}-idle"),
            Shot::new(d, false).with(|s| {
                s.real = Some(Vec::new());
                s.cfg.media.demo = DemoMode::Never;
            }),
        );
        shots.insert(format!("{k}-noart"), Shot::new(d, true).with(|s| s.cfg.artwork.show = false));
        shots.insert(
            format!("{k}-nocover"),
            Shot::new(d, true).with(|s| {
                let mut x = Session::new("firefox", "Firefox");
                x.track.title = "Ocean waves, 10 hours — 雨の音 (Live)".into();
                x.playback = spark_mediaflyout::media::Playback::Playing;
                x.caps.play_pause = true;
                s.real = Some(vec![x]);
            }),
        );
        if d == Design::Poster {
            for &set in IconSet::ALL {
                for style in set.weights() {
                    let name = format!("icons-{}-{}", set.key(), style.key());
                    shots.insert(
                        name,
                        Shot::new(d, true).with(|s| {
                            s.cfg.appearance.icon_set = set;
                            s.cfg.appearance.icon_style = style;
                        }),
                    );
                }
            }
            // The volume slider rises from the speaker in the corner.
            let click = |s: &mut Shot| s.click = Some((Flyout::size(&s.cfg, &Desktop::default()) - vec2(26.0, 37.0)).to_pos2());
            shots.insert(format!("{k}-volume"), Shot::new(d, true).with(click));
        }
        shots.insert(format!("{k}-opening"), Shot::new(d, true).with(|s| s.stage = Some(0.28)));
    }
    let mut off = Offscreen::new(&Config::default()).expect("graphics");
    for (name, shot) in shots.iter().filter(|(n, _)| filter.split(',').any(|f| n.contains(f))) {
        take(&mut off, shot).save(dir.join(format!("{name}.png"))).expect("save");
        println!("{name}");
    }
}
