//! Typed setting values and their conversion to and from TOML.

use std::fmt;

/// A setting value in transit between the typed config, TOML and the GUI.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Num(f64),
    Str(String),
    List(Vec<String>),
}

impl Value {
    pub fn as_str(&self) -> &str {
        match self {
            Value::Str(s) => s,
            _ => "",
        }
    }

    pub fn as_num(&self) -> Option<f64> {
        match self {
            Value::Num(n) => Some(*n),
            _ => None,
        }
    }

    pub fn is_auto(&self) -> bool {
        matches!(self, Value::Str(s) if s == "auto")
    }

    pub fn from_toml(item: &toml_edit::Value) -> Option<Self> {
        Some(match item {
            toml_edit::Value::Boolean(b) => Value::Bool(*b.value()),
            toml_edit::Value::Integer(i) => Value::Num(*i.value() as f64),
            toml_edit::Value::Float(f) => Value::Num(*f.value()),
            toml_edit::Value::String(s) => Value::Str(s.value().clone()),
            toml_edit::Value::Array(a) => Value::List(a.iter().map(|v| v.as_str().map(str::to_owned)).collect::<Option<_>>()?),
            _ => return None,
        })
    }

    pub fn to_toml(&self) -> toml_edit::Value {
        match self {
            Value::Bool(b) => (*b).into(),
            Value::Num(n) if n.fract() == 0.0 && n.abs() < 1e15 => (*n as i64).into(),
            Value::Num(n) => (*n).into(),
            Value::Str(s) => s.as_str().into(),
            Value::List(l) => l.iter().map(String::as_str).collect::<toml_edit::Array>().into(),
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_toml())
    }
}

/// How a setting is edited and validated. The same descriptor drives the
/// settings panel, the range check on load and the comment in the file.
#[derive(Clone, Copy, Debug)]
pub enum Control {
    Toggle,
    /// Numeric range. `auto` settings also accept `"auto"`: the design decides.
    Slider {
        min: f64,
        max: f64,
        step: f64,
        unit: &'static str,
        auto: bool,
    },
    /// Fixed options as `(value, label)`.
    Choice(&'static [(&'static str, &'static str)]),
    /// `#RRGGBB`; `auto` as above.
    Color {
        auto: bool,
    },
    Text {
        hint: &'static str,
    },
    /// Like `Ctrl+Alt+M`; empty means unbound.
    Hotkey,
    /// Free-form ordered list of names.
    List {
        hint: &'static str,
    },
    /// Every listed option exactly once, in a chosen order.
    Order(&'static [(&'static str, &'static str)]),
}

pub const fn slider(min: f64, max: f64, step: f64, unit: &'static str) -> Control {
    Control::Slider { min, max, step, unit, auto: false }
}

pub const fn auto(min: f64, max: f64, step: f64, unit: &'static str) -> Control {
    Control::Slider { min, max, step, unit, auto: true }
}

/// A parsed value and, when the input had to be adjusted, a note saying so.
pub type Parsed<T> = Result<(T, Option<String>), String>;

/// A Rust type usable as a setting.
pub trait Setting: Sized {
    fn to_value(&self) -> Value;
    fn from_value(v: &Value, c: &Control) -> Parsed<Self>;
}

impl Setting for bool {
    fn to_value(&self) -> Value {
        Value::Bool(*self)
    }
    fn from_value(v: &Value, _: &Control) -> Parsed<Self> {
        match v {
            Value::Bool(b) => Ok((*b, None)),
            _ => Err("expected true or false".into()),
        }
    }
}

fn number(v: &Value, c: &Control) -> Parsed<f64> {
    let Control::Slider { min, max, .. } = *c else {
        return Err("not a numeric setting".into());
    };
    match v {
        Value::Num(n) if n.is_finite() => {
            let k = n.clamp(min, max);
            Ok((k, (k != *n).then(|| format!("{n} is outside {min} to {max}; using {k}"))))
        }
        _ => Err(format!("expected a number from {min} to {max}")),
    }
}

impl Setting for f32 {
    fn to_value(&self) -> Value {
        // Rounded so that 0.92f32 is written as 0.92, not 0.9200000166893005.
        Value::Num((f64::from(*self) * 10_000.0).round() / 10_000.0)
    }
    fn from_value(v: &Value, c: &Control) -> Parsed<Self> {
        number(v, c).map(|(n, w)| (n as f32, w))
    }
}

impl Setting for u32 {
    fn to_value(&self) -> Value {
        Value::Num(f64::from(*self))
    }
    fn from_value(v: &Value, c: &Control) -> Parsed<Self> {
        number(v, c).map(|(n, w)| (n.round() as u32, w))
    }
}

impl Setting for String {
    fn to_value(&self) -> Value {
        Value::Str(self.clone())
    }
    fn from_value(v: &Value, c: &Control) -> Parsed<Self> {
        let Value::Str(s) = v else {
            return Err("expected text in quotes".into());
        };
        let s = s.trim();
        if matches!(c, Control::Hotkey) && !s.is_empty() {
            s.parse::<crate::input::Hotkey>()?;
        }
        Ok((s.to_owned(), None))
    }
}

impl Setting for Vec<String> {
    fn to_value(&self) -> Value {
        Value::List(self.clone())
    }
    fn from_value(v: &Value, c: &Control) -> Parsed<Self> {
        let Value::List(l) = v else {
            return Err("expected a list like [\"a\", \"b\"]".into());
        };
        let Control::Order(options) = c else {
            let l = l.iter().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect();
            return Ok((l, None));
        };
        // An ordering always ends up holding every option exactly once.
        let mut out: Vec<String> = Vec::new();
        for s in l {
            if options.iter().any(|(k, _)| k == s) && !out.contains(s) {
                out.push(s.clone());
            }
        }
        let clean = out.len() == l.len() && out.len() == options.len();
        for (k, _) in *options {
            if !out.iter().any(|s| s == k) {
                out.push((*k).to_owned());
            }
        }
        Ok((out, (!clean).then(|| "unknown, repeated or missing entries were repaired".into())))
    }
}

/// Either a concrete value or "let the active design decide".
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Auto<T> {
    #[default]
    Auto,
    Set(T),
}

impl<T: Copy> Auto<T> {
    pub fn or(self, design: T) -> T {
        match self {
            Auto::Auto => design,
            Auto::Set(v) => v,
        }
    }
}

impl<T: Setting> Setting for Auto<T> {
    fn to_value(&self) -> Value {
        match self {
            Auto::Auto => Value::Str("auto".into()),
            Auto::Set(v) => v.to_value(),
        }
    }
    fn from_value(v: &Value, c: &Control) -> Parsed<Self> {
        if v.is_auto() {
            return Ok((Auto::Auto, None));
        }
        T::from_value(v, c).map(|(t, w)| (Auto::Set(t), w)).map_err(|e| format!("{e}, or \"auto\""))
    }
}

/// An opaque sRGB colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn parse(s: &str) -> Option<Self> {
        let h = s.trim().trim_start_matches('#');
        if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let n = u32::from_str_radix(h, 16).ok()?;
        match h.len() {
            6 => Some(Self((n >> 16) as u8, (n >> 8) as u8, n as u8)),
            3 => {
                let x = |s: u32| (((n >> s) & 15) * 17) as u8;
                Some(Self(x(8), x(4), x(0)))
            }
            _ => None,
        }
    }

    pub fn color(self) -> egui::Color32 {
        egui::Color32::from_rgb(self.0, self.1, self.2)
    }
}

impl From<egui::Color32> for Rgb {
    fn from(c: egui::Color32) -> Self {
        Self(c.r(), c.g(), c.b())
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }
}

impl Setting for Rgb {
    fn to_value(&self) -> Value {
        Value::Str(self.to_string())
    }
    fn from_value(v: &Value, _: &Control) -> Parsed<Self> {
        Rgb::parse(v.as_str()).map(|c| (c, None)).ok_or_else(|| "expected a colour like \"#8B5CF6\"".into())
    }
}

/// Declares an enum whose variants map to fixed config strings.
#[macro_export]
macro_rules! choice {
    ($(#[$m:meta])* $name:ident { $($var:ident = $val:literal $label:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name { $($var),+ }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$var),+];
            pub const OPTIONS: &'static [(&'static str, &'static str)] = &[$(($val, $label)),+];
            pub fn key(self) -> &'static str { Self::OPTIONS[self as usize].0 }
            pub fn label(self) -> &'static str { Self::OPTIONS[self as usize].1 }
            pub fn parse(s: &str) -> Option<Self> {
                Self::OPTIONS.iter().position(|(k, _)| *k == s).map(|i| Self::ALL[i])
            }
        }

        impl $crate::config::Setting for $name {
            fn to_value(&self) -> $crate::config::Value {
                $crate::config::Value::Str(self.key().into())
            }
            fn from_value(v: &$crate::config::Value, _: &$crate::config::Control)
                -> Result<(Self, Option<String>), String>
            {
                Self::parse(v.as_str()).map(|v| (v, None)).ok_or_else(|| {
                    let all: Vec<_> = Self::OPTIONS.iter().map(|(k, _)| format!("\"{k}\"")).collect();
                    format!("expected one of {}", all.join(", "))
                })
            }
        }
    };
}
