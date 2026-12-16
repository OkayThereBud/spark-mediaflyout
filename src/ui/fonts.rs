//! Typefaces: the bundled ones, the system's, and fallback for scripts the
//! bundled subsets do not cover.

use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
};

use egui::{
    FontData, FontDefinitions, FontFamily,
    epaint::text::{FallbackRequest, FontInsert, FontPriority, InsertFontFamily},
};
use skrifa::{FontRef, MetadataProvider};

use crate::config::{Config, FontChoice, IconSet, IconStyle};

pub const SYSTEM: &str = "system";
pub const INTER: &str = "inter";
pub const INSTRUMENT: &str = "instrument";
pub const OUTFIT: &str = "outfit";
pub const ARCHIVO: &str = "archivo";
pub const JERSEY: &str = "jersey";
const CUSTOM: &str = "custom";

pub fn family(name: &str) -> FontFamily {
    FontFamily::Name(name.into())
}

/// The family for a typeface setting, or `design` when it is automatic.
pub fn choose(choice: FontChoice, design: &'static str) -> &'static str {
    match choice {
        FontChoice::Auto => design,
        FontChoice::System => SYSTEM,
        FontChoice::Inter => INTER,
        FontChoice::Instrument => INSTRUMENT,
        FontChoice::Outfit => OUTFIT,
        FontChoice::Archivo => ARCHIVO,
        FontChoice::Jersey => JERSEY,
        FontChoice::Custom => CUSTOM,
    }
}

/// The settings window's icons: Phosphor Regular, with every icon.
pub const ICON: &str = "icon";

macro_rules! icon_fonts {
    ($( $set:ident $key:literal [$( $w:ident $wkey:literal ),+] ),+ $(,)?) => {
        /// The flyout's icon fonts, built by tools/icons/build.py: each holds
        /// the icons in `icons::FLYOUT` at the same code points.
        pub const ICON_FONTS: &[(IconSet, IconStyle, &str, &[u8])] = &[ $($(
            (
                IconSet::$set,
                IconStyle::$w,
                concat!("icon-", $key, "-", $wkey),
                include_bytes!(concat!("../../assets/fonts/icons/", $key, "-", $wkey, ".ttf")),
            ),
        )+)+ ];
    };
}

icon_fonts! {
    Phosphor "phosphor" [Thin "thin", Light "light", Regular "regular", Bold "bold", Fill "fill"],
    Fluent "fluent" [Regular "regular", Fill "fill"],
    Lucide "lucide" [Regular "regular"],
    MaterialOutlined "material-outlined" [Thin "thin", Light "light", Regular "regular", Bold "bold", Fill "fill"],
    MaterialRounded "material-rounded" [Thin "thin", Light "light", Regular "regular", Bold "bold", Fill "fill"],
    Tabler "tabler" [Thin "thin", Light "light", Regular "regular", Fill "fill"],
    Bootstrap "bootstrap" [Regular "regular", Fill "fill"],
}

/// The flyout's icon font for `set` in `style`, or the nearest weight it has.
pub fn icon_family(set: IconSet, style: IconStyle) -> FontFamily {
    let style = set.nearest(if style == IconStyle::Auto { IconStyle::Regular } else { style });
    let found = ICON_FONTS.iter().find(|f| f.0 == set && f.1 == style);
    family(found.map_or(ICON, |f| f.2))
}

/// Installs every family into `ctx`. Returns a message if the user's font
/// file could not be used; Inter stands in for it.
pub fn install(ctx: &egui::Context, cfg: &Config) -> Option<String> {
    let mut fonts = FontDefinitions::empty();
    let mut add = |name: &str, data: FontData, chain: &[&str]| {
        fonts.font_data.insert(name.to_owned(), Arc::new(data));
        let mut list = vec![name.to_owned()];
        list.extend(chain.iter().map(|s| (*s).to_owned()));
        fonts.families.insert(family(name), list);
    };
    macro_rules! bundled {
        ($name:expr, $file:literal, $chain:expr) => {
            add($name, FontData::from_static(include_bytes!(concat!("../../assets/fonts/", $file))), $chain)
        };
    }
    bundled!(INTER, "Inter.ttf", &[]);
    bundled!(INSTRUMENT, "InstrumentSans.ttf", &[INTER]);
    bundled!(OUTFIT, "Outfit.ttf", &[INTER]);
    bundled!(ARCHIVO, "Archivo.ttf", &[INTER]);
    bundled!(JERSEY, "Jersey10.ttf", &[INTER]);
    bundled!(ICON, "Phosphor.ttf", &[]);
    for (_, _, name, data) in ICON_FONTS {
        // Anything a set lacks comes from Phosphor rather than the system.
        add(name, FontData::from_static(data), &[ICON]);
    }

    let mut problem = None;
    let system = system_font();
    let custom = (cfg.typography.font == FontChoice::Custom).then(|| load_custom(&cfg.typography.font_file));
    let custom = custom.and_then(|c| c.map_err(|e| problem = Some(e)).ok());
    let mut missing = Vec::new();
    for (name, data) in [(SYSTEM, system), (CUSTOM, custom)] {
        match data {
            Some(d) => add(name, d, &[INTER]),
            None => missing.push(name),
        }
    }
    for name in missing {
        fonts.families.insert(family(name), vec![INTER.to_owned()]);
    }
    fonts.families.insert(FontFamily::Proportional, vec![INTER.to_owned()]);
    fonts.families.insert(FontFamily::Monospace, vec![INTER.to_owned()]);
    ctx.set_fonts(fonts);
    problem
}

/// Lets `ctx` find glyphs the installed fonts lack in the system's fonts.
pub fn install_fallback(ctx: &egui::Context) {
    ctx.add_font_provider(Arc::new(|r: &FallbackRequest<'_>| {
        // Icon fonts only ever get asked for icons.
        if matches!(r.family, FontFamily::Name(n) if n.starts_with("icon")) {
            return None;
        }
        let c = r.cluster.chars().next()?;
        let (name, data) = find_glyph(c)?;
        Some(FontInsert {
            name,
            data,
            families: vec![InsertFontFamily { family: r.family.clone(), priority: FontPriority::Lowest }],
        })
    }));
}

fn load_custom(path: &str) -> Result<FontData, String> {
    if path.is_empty() {
        return Err("No font file is set. Using Inter.".into());
    }
    let bytes = fs::read(path).map_err(|e| format!("Cannot read {path}: {e}. Using Inter."))?;
    FontRef::from_index(&bytes, 0).map_err(|e| format!("{path} is not a usable font: {e}. Using Inter."))?;
    Ok(FontData::from_owned(bytes))
}

#[cfg(windows)]
fn font_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts")
}

/// The interface font of the desktop.
#[cfg(windows)]
fn system_font() -> Option<FontData> {
    ["SegUIVar.ttf", "segoeui.ttf"].iter().find_map(|f| fs::read(font_dir().join(f)).ok()).map(FontData::from_owned)
}

#[cfg(not(windows))]
fn system_font() -> Option<FontData> {
    let out = std::process::Command::new("fc-match").args(["-f", "%{file}", "system-ui"]).output().ok()?;
    let bytes = fs::read(String::from_utf8(out.stdout).ok()?.trim()).ok()?;
    FontRef::from_index(&bytes, 0).ok()?;
    Some(FontData::from_owned(bytes))
}

/// Candidate fallback files, most useful first.
#[cfg(windows)]
fn candidates() -> Vec<PathBuf> {
    let dir = font_dir();
    [
        "segoeui.ttf",
        "YuGothM.ttc",
        "msyh.ttc",
        "malgun.ttf",
        "msjh.ttc",
        "Nirmala.ttc",
        "Nirmala.ttf",
        "LeelawUI.ttf",
        "ebrima.ttf",
        "gadugi.ttf",
        "seguisym.ttf",
        "seguiemj.ttf",
        "msgothic.ttc",
        "simsun.ttc",
    ]
    .iter()
    .map(|f| dir.join(f))
    .filter(|p| p.exists())
    .collect()
}

#[cfg(not(windows))]
fn candidates() -> Vec<PathBuf> {
    let mut dirs = vec![PathBuf::from("/usr/share/fonts"), PathBuf::from("/usr/local/share/fonts")];
    if let Some(h) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(h).join(".local/share/fonts"));
    }
    let mut found = Vec::new();
    while let Some(d) = dirs.pop() {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            } else if p.extension().is_some_and(|e| ["ttf", "otf", "ttc"].iter().any(|x| e.eq_ignore_ascii_case(x))) {
                found.push(p);
            }
        }
    }
    // Regular sans faces first; a fallback in italic or serif looks wrong.
    found.sort_by_key(|p| {
        let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        (!n.contains("regular"), !n.contains("sans"), n.contains("italic") || n.contains("mono"), n)
    });
    found
}

/// Finds an installed font with a glyph for `c`.
fn find_glyph(c: char) -> Option<(String, FontData)> {
    static FILES: OnceLock<Vec<PathBuf>> = OnceLock::new();
    static LOADED: Mutex<BTreeMap<PathBuf, FontData>> = Mutex::new(BTreeMap::new());
    let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    for path in FILES.get_or_init(candidates) {
        let data = match loaded.get(path) {
            Some(d) => d.clone(),
            None => {
                let Ok(bytes) = fs::read(path) else { continue };
                FontData::from_owned(bytes)
            }
        };
        let covers = FontRef::from_index(data.font.as_ref().as_ref(), 0)
            .is_ok_and(|f| f.charmap().map(c).is_some_and(|g| g.to_u32() != 0));
        if covers {
            // Only fonts that are used stay in memory.
            loaded.insert(path.clone(), data.clone());
            return Some((path.to_string_lossy().into_owned(), data));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::icons;

    #[test]
    fn every_icon_font_has_every_flyout_icon() {
        for (set, style, name, data) in ICON_FONTS {
            let font = FontRef::new(data).unwrap_or_else(|e| panic!("{name}: {e}"));
            let map = font.charmap();
            for &c in icons::FLYOUT {
                assert!(map.map(c).is_some(), "{name} lacks U+{:04X}", c as u32);
            }
            assert!(set.has(*style), "{name} is not offered");
        }
    }

    #[test]
    fn every_offered_weight_has_a_font() {
        for &set in IconSet::ALL {
            for style in set.weights() {
                assert!(ICON_FONTS.iter().any(|f| f.0 == set && f.1 == style), "{set:?} {style:?}");
            }
        }
    }

    #[test]
    fn a_missing_weight_uses_the_nearest() {
        assert_eq!(IconSet::Lucide.nearest(IconStyle::Fill), IconStyle::Regular);
        assert_eq!(IconSet::Fluent.nearest(IconStyle::Thin), IconStyle::Regular);
        assert_eq!(IconSet::Tabler.nearest(IconStyle::Bold), IconStyle::Regular);
        assert_eq!(IconSet::Phosphor.nearest(IconStyle::Thin), IconStyle::Thin);
        assert_eq!(icon_family(IconSet::Lucide, IconStyle::Bold), family("icon-lucide-regular"));
        assert_eq!(icon_family(IconSet::Phosphor, IconStyle::Auto), family("icon-phosphor-regular"));
    }
}
