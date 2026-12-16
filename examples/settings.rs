//! Renders pages of the settings window to PNG files without opening it.
//!
//! `cargo run --example settings -- <folder> [filter]`

use std::path::{Path, PathBuf};

use egui::{Color32, Context, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2, pos2, vec2};
use spark_mediaflyout::{app::gpu::Offscreen, config::*, flyout::Desktop, media::Player, settings::Panel, ui::fonts};

struct Shot {
    name: String,
    page: &'static str,
    dark: bool,
    size: Vec2,
    scale: f32,
    cfg: Config,
    scroll: f32,
    click: Vec<Pos2>,
    typed: &'static str,
    issues: bool,
}

fn shot(name: &str, page: &'static str, dark: bool) -> Shot {
    Shot {
        name: name.into(),
        page,
        dark,
        size: vec2(1180.0, 780.0),
        scale: 1.0,
        cfg: Config::default(),
        scroll: 0.0,
        click: vec![],
        typed: "",
        issues: false,
    }
}

fn take(off: &mut Offscreen, s: &Shot) -> image::RgbaImage {
    off.reset();
    let ctx = Context::default();
    fonts::install(&ctx, &s.cfg);
    fonts::install_fallback(&ctx);
    let desktop = Desktop { dark: s.dark, ..Default::default() };
    let mut cfg = s.cfg.clone();
    let mut player = Player::new(&cfg, None);
    let mut panel = Panel::default();
    panel.show_section(s.page);
    if s.issues {
        panel.set_issues(parse("version = 3\n[appearance]\nopacity = 400\ntheme = \"purple\"\n").expect("toml").issues);
        panel.set_problem("hotkeys", Some("Ctrl+Alt+M is already used by another program.".into()));
    }
    let px = [(s.size.x * s.scale) as u32, (s.size.y * s.scale) as u32];
    let frames = 24 + s.click.len() * 10;
    for i in 0..frames {
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, s.size)),
            time: Some(10.0 + i as f64 * 0.05),
            max_texture_side: Some(off.gpu.max_texture_side()),
            ..Default::default()
        };
        if let Some(v) = input.viewports.get_mut(&input.viewport_id) {
            v.native_pixels_per_point = Some(s.scale);
        }
        if s.scroll > 0.0 && i == 3 {
            input.events.push(Event::PointerMoved(pos2(400.0, 400.0)));
            input.events.push(Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -s.scroll),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            });
        }
        if i >= 12
            && let Some(&p) = s.click.get((i - 12) / 10)
        {
            match (i - 12) % 10 {
                0 => input.events.push(Event::PointerMoved(p)),
                n @ (1 | 2) => input.events.push(Event::PointerButton {
                    pos: p,
                    button: PointerButton::Primary,
                    pressed: n == 1,
                    modifiers: Modifiers::NONE,
                }),
                _ => {}
            }
        }
        if i == 15 + s.click.len().saturating_sub(1) * 10 && !s.typed.is_empty() {
            input.events.push(Event::Text(s.typed.into()));
        }
        let out = ctx.run_ui(input, |ui| {
            panel.show(
                ui,
                &mut cfg,
                &mut player,
                &desktop,
                Path::new(r"C:\Users\you\AppData\Roaming\SparkMediaflyout\config.toml"),
            );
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
    let dir = PathBuf::from(args.next().unwrap_or_else(|| "target/settings".into()));
    let filter = args.next().unwrap_or_default();
    std::fs::create_dir_all(&dir).expect("create folder");

    let mut shots = vec![shot("designs-dark", "", true), shot("designs-light", "", false)];
    for s in SECTIONS {
        shots.push(shot(&format!("{}-dark", s.key), s.key, true));
        shots.push(shot(&format!("{}-light", s.key), s.key, false));
    }
    shots.push(Shot { scroll: 5000.0, ..shot("end-advanced", "advanced", true) });
    shots.push(Shot { scroll: 600.0, ..shot("end-appearance", "appearance", false) });
    shots.push(Shot { size: vec2(720.0, 560.0), ..shot("small-designs", "", true) });
    shots.push(Shot { size: vec2(720.0, 560.0), ..shot("small-controls", "controls", true) });
    shots.push(Shot { issues: true, ..shot("issues", "general", true) });
    shots.push(Shot { click: vec![pos2(90.0, 30.0)], typed: "cover", ..shot("search", "general", true) });
    shots.push(Shot { scale: 2.0, ..shot("hidpi", "appearance", true) });
    let mut off = Offscreen::new(&Config::default()).expect("gpu");
    for s in shots.iter().filter(|s| s.name.contains(&filter)) {
        take(&mut off, s).save(dir.join(format!("{}.png", s.name))).expect("write");
        println!("{}", s.name);
    }
}
