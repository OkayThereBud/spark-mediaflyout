//! The single source of truth for every setting.
//!
//! One entry per setting declares its key, Rust type, default, label, control
//! and documentation. The macro expands that into the typed [`Config`]
//! structs and the [`FIELDS`] table, from which the settings panel, the file
//! writer, the validator and import/export all work. A setting therefore
//! cannot exist in the GUI without existing in the file, or the reverse.

use super::value::{Auto, Control, Rgb, Setting, Value, auto, slider};
use crate::choice;

choice!(
    /// The visual designs.
    Design {
        Poster = "poster" "Poster",
        Fluent = "fluent" "Fluent",
        Sliver = "sliver" "Sliver",
        Strata = "strata" "Strata",
        Gatefold = "gatefold" "Gatefold",
        Unit = "unit" "Field Unit",
    }
);
choice!(ThemeMode { System = "system" "System", Light = "light" "Light", Dark = "dark" "Dark" });
choice!(AccentSource {
    Design = "design" "Design",
    System = "system" "System",
    Artwork = "artwork" "Artwork",
    Custom = "custom" "Custom",
});
choice!(Backdrop { Desktop = "desktop" "Desktop", Artwork = "artwork" "Artwork", None = "none" "None" });
choice!(IconStyle {
    Auto = "auto" "Design",
    Thin = "thin" "Thin",
    Light = "light" "Light",
    Regular = "regular" "Regular",
    Bold = "bold" "Bold",
    Fill = "fill" "Filled",
});
choice!(IconSet {
    Phosphor = "phosphor" "Phosphor",
    Fluent = "fluent" "Fluent",
    Lucide = "lucide" "Lucide",
    MaterialOutlined = "material-outlined" "Material Outlined",
    MaterialRounded = "material-rounded" "Material Rounded",
    Tabler = "tabler" "Tabler",
    Bootstrap = "bootstrap" "Bootstrap",
});

impl IconSet {
    /// The weight choices this set really has, "Design" first.
    pub fn style_options(self) -> &'static [(&'static str, &'static str)] {
        const AUTO: (&str, &str) = ("auto", "Design");
        const THIN: (&str, &str) = ("thin", "Thin");
        const LIGHT: (&str, &str) = ("light", "Light");
        const REGULAR: (&str, &str) = ("regular", "Regular");
        const BOLD: (&str, &str) = ("bold", "Bold");
        const FILL: (&str, &str) = ("fill", "Filled");
        match self {
            Self::Fluent | Self::Bootstrap => &[AUTO, REGULAR, FILL],
            Self::Lucide => &[AUTO, REGULAR],
            Self::Tabler => &[AUTO, THIN, LIGHT, REGULAR, FILL],
            _ => &[AUTO, THIN, LIGHT, REGULAR, BOLD, FILL],
        }
    }

    /// The weights this set has, lightest first.
    pub fn weights(self) -> impl Iterator<Item = IconStyle> {
        self.style_options().iter().filter_map(|(k, _)| IconStyle::parse(k)).filter(|s| *s != IconStyle::Auto)
    }

    pub fn has(self, style: IconStyle) -> bool {
        self.weights().any(|s| s == style)
    }

    /// `style` if this set has it, otherwise the nearest weight it has,
    /// the lighter one on a tie.
    pub fn nearest(self, style: IconStyle) -> IconStyle {
        let rank = |s: IconStyle| s as i32;
        self.weights().min_by_key(|s| ((rank(*s) - rank(style)).abs(), rank(*s))).unwrap_or(IconStyle::Regular)
    }
}
choice!(FontChoice {
    Auto = "auto" "Design",
    System = "system" "System UI",
    Inter = "inter" "Inter",
    Instrument = "instrument-sans" "Instrument Sans",
    Outfit = "outfit" "Outfit",
    Archivo = "archivo" "Archivo",
    Jersey = "jersey" "Jersey 10",
    Custom = "custom" "Font file",
});
choice!(WindowAnim {
    Auto = "auto" "Design",
    Slide = "slide" "Slide",
    Scale = "scale" "Scale",
    Fade = "fade" "Fade",
    Unfold = "unfold" "Unfold",
    Drop = "drop" "Drop",
    None = "none" "None",
});
choice!(Easing {
    Smooth = "smooth" "Smooth",
    Snappy = "snappy" "Snappy",
    Spring = "spring" "Spring",
    Linear = "linear" "Linear",
});
choice!(ReduceMotion { System = "system" "System", On = "on" "On", Off = "off" "Off" });
choice!(Position {
    BottomRight = "bottom-right" "Bottom right",
    BottomCenter = "bottom-center" "Bottom centre",
    BottomLeft = "bottom-left" "Bottom left",
    TopRight = "top-right" "Top right",
    TopCenter = "top-center" "Top centre",
    TopLeft = "top-left" "Top left",
    Center = "center" "Screen centre",
    Cursor = "cursor" "At the pointer",
});
choice!(Screen { Cursor = "cursor" "With the pointer", Primary = "primary" "Primary", Index = "index" "By number" });
choice!(TextAlign { Auto = "auto" "Design", Left = "left" "Left", Center = "center" "Centre" });
choice!(ControlLayout {
    Auto = "auto" "Design",
    Left = "left" "Left",
    Center = "center" "Centred",
    Spread = "spread" "Spread",
});
choice!(ButtonStyle {
    Auto = "auto" "Design",
    Plain = "plain" "Plain",
    Filled = "filled" "Filled",
    Outline = "outline" "Outlined",
});
choice!(ProgressStyle {
    Auto = "auto" "Design",
    Line = "line" "Line",
    Segments = "segments" "Segments",
    Barcode = "barcode" "Cover barcode",
});
choice!(HandleMode {
    Auto = "auto" "Design",
    Always = "always" "Always",
    Hover = "hover" "On hover",
    Never = "never" "Never",
});
choice!(TimeDisplay {
    Total = "total" "Elapsed / total",
    Remaining = "remaining" "Elapsed / left",
    Hidden = "hidden" "Hidden",
});
choice!(VolumeTarget { Player = "player" "The player", System = "system" "Whole system" });
choice!(ArtPosition { Auto = "auto" "Design", Left = "left" "Left", Right = "right" "Right" });
choice!(ArtFallback { Pattern = "pattern" "Pattern", Note = "note" "Music note", Initials = "initials" "Initials" });
choice!(ArtAnim {
    Auto = "auto" "Design",
    Crossfade = "crossfade" "Crossfade",
    Slide = "slide" "Slide",
    Zoom = "zoom" "Zoom",
    None = "none" "None",
});
choice!(ArtClick {
    PlayPause = "play-pause" "Play or pause",
    Open = "open-player" "Open the player",
    None = "none" "Nothing",
});
choice!(DemoMode { Auto = "auto" "When idle", Always = "always" "Always", Never = "never" "Never" });
choice!(SessionPolicy {
    Smart = "smart" "What is playing",
    System = "system" "System choice",
    Preferred = "preferred" "Preferred only",
});
choice!(LinuxDisplay { Auto = "auto" "Automatic", X11 = "x11" "X11 / XWayland", Wayland = "wayland" "Wayland" });
choice!(LinuxMixer { Auto = "auto" "Automatic", Wpctl = "wpctl" "PipeWire", Pactl = "pactl" "PulseAudio" });
choice!(GpuBackend { Auto = "auto" "Automatic", Dx12 = "dx12" "Direct3D 12", Vulkan = "vulkan" "Vulkan", Gl = "gl" "OpenGL" });
choice!(GpuPower { Low = "low" "Low power", High = "high" "Performance" });
choice!(LogLevel {
    Error = "error" "Errors",
    Warn = "warn" "Warnings",
    Info = "info" "Info",
    Debug = "debug" "Debug",
    Trace = "trace" "Trace",
});

/// Transport buttons, in their default order.
pub const BUTTONS: &[(&str, &str)] = &[
    ("shuffle", "Shuffle"),
    ("rewind", "Skip back"),
    ("previous", "Previous"),
    ("play", "Play / pause"),
    ("next", "Next"),
    ("forward", "Skip forward"),
    ("repeat", "Repeat"),
];

/// One setting, with type-erased access to its place in [`Config`].
pub struct Field {
    pub section: &'static str,
    pub key: &'static str,
    pub label: &'static str,
    pub doc: &'static str,
    pub control: Control,
    pub get: fn(&Config) -> Value,
    /// Validates and stores. `Ok(Some(note))` means the value was adjusted.
    pub set: fn(&mut Config, &Value) -> Result<Option<String>, String>,
    /// Whether the setting has any effect given the others.
    pub active: fn(&Config) -> bool,
}

impl Field {
    pub fn path(&self) -> String {
        format!("{}.{}", self.section, self.key)
    }
    pub fn default(&self) -> Value {
        (self.get)(&Config::default())
    }

    /// How the setting is edited given the others: the icon weights on offer
    /// are the ones the chosen set has.
    pub fn control_for(&self, c: &Config) -> Control {
        match (self.section, self.key) {
            ("appearance", "icon_style") => Control::Choice(c.appearance.icon_set.style_options()),
            _ => self.control,
        }
    }

    /// The value as the panel shows it: a weight the set lacks shows as the
    /// one it uses instead.
    pub fn shown(&self, c: &Config) -> Value {
        match (self.section, self.key) {
            ("appearance", "icon_style") if c.appearance.icon_style != IconStyle::Auto => {
                c.appearance.icon_set.nearest(c.appearance.icon_style).to_value()
            }
            _ => (self.get)(c),
        }
    }
}

/// A group of settings: one TOML table, one page in the panel.
pub struct Section {
    pub key: &'static str,
    pub title: &'static str,
    pub doc: &'static str,
}

fn always(_: &Config) -> bool {
    true
}

macro_rules! active {
    () => {
        always
    };
    ($when:expr) => {
        $when
    };
}

macro_rules! schema {
    ($(
        $sec:ident: $Sec:ident $title:literal $sdoc:literal {
            $( $key:ident: $ty:ty = $def:expr, $label:literal, $ctl:expr, $doc:literal $(, if $when:expr)?; )*
        }
    )*) => {
        $(
            #[doc = $sdoc]
            #[derive(Clone, Debug, PartialEq)]
            pub struct $Sec { $( #[doc = $doc] pub $key: $ty, )* }
            impl Default for $Sec {
                fn default() -> Self { Self { $( $key: $def, )* } }
            }
        )*

        /// The complete, validated configuration.
        #[derive(Clone, Debug, PartialEq, Default)]
        pub struct Config { $( pub $sec: $Sec, )* }

        pub static SECTIONS: &[Section] = &[
            $( Section { key: stringify!($sec), title: $title, doc: $sdoc }, )*
        ];

        pub static FIELDS: &[Field] = &[ $( $(
            Field {
                section: stringify!($sec),
                key: stringify!($key),
                label: $label,
                doc: $doc,
                control: $ctl,
                get: |c| c.$sec.$key.to_value(),
                set: |c, v| {
                    let (value, note) = <$ty as Setting>::from_value(v, &$ctl)?;
                    c.$sec.$key = value;
                    Ok(note)
                },
                active: active!($($when)?),
            },
        )* )* ];
    };
}

use Control::{Choice, Color, Hotkey, List, Order, Text, Toggle};

schema! {
    general: General "General" "Startup, background behaviour and the design in use." {
        design: Design = Design::Poster, "Design", Choice(Design::OPTIONS),
            "Which of the six designs the flyout uses.";
        start_with_system: bool = false, "Start with the system", Toggle,
            "Launch in the background when you sign in.";
        open_on_launch: bool = true, "Open on launch", Toggle,
            "Show the flyout when the app is started by hand. Launches at sign-in always stay hidden.";
        run_in_background: bool = true, "Keep running in the background", Toggle,
            "When off, dismissing the flyout quits the app.";
        show_tray_icon: bool = true, "Tray icon", Toggle,
            "Show an icon in the notification area. Click it to open the flyout.";
    }

    appearance: Appearance "Appearance" "Colour, material and size. \"auto\" keeps the active design's own value." {
        theme: ThemeMode = ThemeMode::System, "Theme", Choice(ThemeMode::OPTIONS),
            "Light or dark version of the design.";
        accent_source: AccentSource = AccentSource::Design, "Accent", Choice(AccentSource::OPTIONS),
            "Where the highlight colour comes from.";
        accent_color: Rgb = Rgb(0x2F, 0x8C, 0xFF), "Accent colour", Color { auto: false },
            "Used when the accent is set to custom.", if |c| c.appearance.accent_source == AccentSource::Custom;
        background_color: Auto<Rgb> = Auto::Auto, "Background colour", Color { auto: true },
            "Replaces the panel colour of the design.";
        opacity: Auto<f32> = Auto::Auto, "Opacity", auto(0.2, 1.0, 0.01, ""),
            "How solid the panel is over its backdrop. 1 is fully opaque.";
        backdrop: Backdrop = Backdrop::Desktop, "Backdrop", Choice(Backdrop::OPTIONS),
            "What shows through a translucent panel: the blurred desktop, the blurred artwork or nothing.";
        blur_intensity: f32 = 28.0, "Blur", slider(0.0, 60.0, 1.0, "px"),
            "How strongly the backdrop is blurred.", if |c| c.appearance.backdrop != Backdrop::None;
        corner_radius: Auto<f32> = Auto::Auto, "Corner radius", auto(0.0, 48.0, 1.0, "px"),
            "Roundness of the panel.";
        border_width: Auto<f32> = Auto::Auto, "Border thickness", auto(0.0, 4.0, 0.5, "px"),
            "Outline around the panel.";
        shadow: Auto<f32> = Auto::Auto, "Shadow", auto(0.0, 1.0, 0.05, ""),
            "Strength of the shadow under the panel.";
        gradients: bool = true, "Gradients", Toggle,
            "Shaded surfaces and lighting. Off gives flat fills.";
        icon_set: IconSet = IconSet::Bootstrap, "Icon set", Choice(IconSet::OPTIONS),
            "The look of the flyout's icons. The settings window keeps its own.";
        icon_style: IconStyle = IconStyle::Auto, "Icon weight", Choice(IconStyle::OPTIONS),
            "Line weight of the icons. A set without this weight uses the nearest one it has.";
        solid_icons: bool = true, "Solid play button", Toggle,
            "Draw play and pause, and shuffle and repeat while on, filled. Off draws them like the other icons.",
            if |c| c.appearance.icon_set.has(IconStyle::Fill);
        scale: f32 = 1.0, "Scale", slider(0.75, 1.75, 0.05, "x"),
            "Size of the whole flyout, on top of the display's own scaling.";
        width: Auto<f32> = Auto::Auto, "Width", auto(280.0, 960.0, 4.0, "px"),
            "Width of the flyout. Each design has its own minimum.";
        padding: Auto<f32> = Auto::Auto, "Padding", auto(6.0, 36.0, 1.0, "px"),
            "Space between the panel edge and its contents.";
        spacing: f32 = 1.0, "Spacing", slider(0.5, 1.8, 0.05, "x"),
            "Multiplies the gaps between elements.";
        compact: bool = false, "Compact mode", Toggle,
            "A smaller version of the design with secondary details removed.";
    }

    typography: Typography "Typography" "Typefaces and text size." {
        font: FontChoice = FontChoice::Auto, "Typeface", Choice(FontChoice::OPTIONS),
            "Each design has its own typeface; pick one here to use it everywhere.";
        font_file: String = String::new(), "Font file", Text { hint: "Path to a .ttf or .otf" },
            "Used when the typeface is set to a font file.", if |c| c.typography.font == FontChoice::Custom;
        size: f32 = 1.0, "Text size", slider(0.8, 1.4, 0.05, "x"),
            "Multiplies every text size in the flyout.";
        weight: Auto<f32> = Auto::Auto, "Title weight", auto(300.0, 900.0, 50.0, ""),
            "Boldness of the title. 400 is regular, 700 is bold.";
        align: TextAlign = TextAlign::Auto, "Title alignment", Choice(TextAlign::OPTIONS),
            "Alignment of the title and artist.";
        marquee: bool = true, "Scroll long text", Toggle,
            "Glide text that does not fit. Off truncates it.";
        marquee_speed: f32 = 32.0, "Scroll speed", slider(10.0, 120.0, 2.0, "px/s"),
            "How fast long text glides.", if |c| c.typography.marquee;
    }

    motion: Motion "Motion" "How the flyout opens, closes and reacts." {
        open_animation: WindowAnim = WindowAnim::Auto, "Open animation", Choice(WindowAnim::OPTIONS),
            "How the flyout appears.";
        close_animation: WindowAnim = WindowAnim::Auto, "Close animation", Choice(WindowAnim::OPTIONS),
            "How the flyout leaves.";
        duration: f32 = 220.0, "Duration", slider(60.0, 800.0, 10.0, "ms"),
            "Length of the open animation. Closing takes two thirds of it and other transitions scale with it.";
        easing: Easing = Easing::Smooth, "Easing", Choice(Easing::OPTIONS),
            "The feel of movement.";
        hover_effects: bool = true, "Hover effects", Toggle,
            "Controls respond when the pointer is over them.";
        reduce_motion: ReduceMotion = ReduceMotion::System, "Reduce motion", Choice(ReduceMotion::OPTIONS),
            "Replace movement with instant changes. System follows the accessibility setting.";
    }

    window: Window "Window" "Where the flyout opens and when it goes away." {
        position: Position = Position::BottomRight, "Position", Choice(Position::OPTIONS),
            "Where the flyout opens.";
        offset_x: f32 = 12.0, "Horizontal margin", slider(0.0, 400.0, 1.0, "px"),
            "Distance from the left or right screen edge.";
        offset_y: f32 = 12.0, "Vertical margin", slider(0.0, 400.0, 1.0, "px"),
            "Distance from the taskbar or the top or bottom screen edge.";
        remember_position: bool = false, "Remember where I drag it", Toggle,
            "Reopen at the last dragged position instead of the one above.";
        draggable: bool = true, "Draggable", Toggle,
            "Move the flyout by dragging an empty part of it.";
        screen: Screen = Screen::Cursor, "Screen", Choice(Screen::OPTIONS),
            "Which monitor to open on.";
        screen_number: u32 = 1, "Screen number", slider(1.0, 8.0, 1.0, ""),
            "Used when the screen is chosen by number. Falls back to the primary screen if it is disconnected.",
            if |c| c.window.screen == Screen::Index;
        always_on_top: bool = true, "Always on top", Toggle,
            "Stay above other windows.";
        cover_taskbar: bool = false, "Cover the taskbar", Toggle,
            "Measure the margins from the edge of the screen, so the flyout opens over the taskbar. Dragging can put it there either way.";
        focus_on_open: bool = true, "Take keyboard focus", Toggle,
            "Keyboard shortcuts work straight away. Off leaves focus where it was.";
        close_on_outside_click: bool = false, "Close when clicking outside", Toggle,
            "Dismiss when another window is clicked. Pinning the flyout overrides this.";
        close_on_escape: bool = true, "Close with Escape", Toggle,
            "Dismiss with the Escape key.";
        auto_close: bool = false, "Close automatically", Toggle,
            "Dismiss after a period without interaction. Hovering pauses the countdown. Off, a flyout opened from the tray icon still closes after the track change duration.";
        auto_close_delay: f32 = 6.0, "Close after", slider(1.0, 60.0, 1.0, "s"),
            "Idle time before closing automatically.", if |c| c.window.auto_close;
        show_in_taskbar: bool = false, "Show in the taskbar", Toggle,
            "Flyouts normally stay out of the taskbar and the window switcher.";
        open_on_track_change: bool = true, "Open when the track changes", Toggle,
            "Also when playback starts, pauses or stops, for example with the media keys of the keyboard. Appears briefly without taking focus, then closes after the delay below.";
        track_change_delay: f32 = 4.0, "Track change duration", slider(1.0, 20.0, 1.0, "s"),
            "How long the flyout stays when it opened by itself or from the tray icon, counted from the last time it was used. Hovering pauses the countdown.";
        quiet_in_fullscreen: bool = false, "Stay quiet in full screen", Toggle,
            "Do not open by itself over games, videos or presentations.", if |c| c.window.open_on_track_change;
    }

    hotkeys: Hotkeys "Hotkeys" "Global shortcuts. An empty shortcut is disabled." {
        enabled: bool = true, "Global hotkeys", Toggle,
            "Listen for these shortcuts in every app.";
        toggle: String = "Ctrl+Alt+M".into(), "Open or close", Hotkey,
            "Show or dismiss the flyout.", if |c| c.hotkeys.enabled;
        play_pause: String = String::new(), "Play / pause", Hotkey,
            "Play or pause the active player.", if |c| c.hotkeys.enabled;
        next: String = String::new(), "Next track", Hotkey,
            "Skip to the next track.", if |c| c.hotkeys.enabled;
        previous: String = String::new(), "Previous track", Hotkey,
            "Go back a track.", if |c| c.hotkeys.enabled;
        volume_up: String = String::new(), "Volume up", Hotkey,
            "Raise the volume by one step.", if |c| c.hotkeys.enabled;
        volume_down: String = String::new(), "Volume down", Hotkey,
            "Lower the volume by one step.", if |c| c.hotkeys.enabled;
    }

    controls: Controls "Controls" "Buttons, the progress bar and volume." {
        order: Vec<String> = BUTTONS.iter().map(|b| b.0.to_owned()).collect(), "Button order", Order(BUTTONS),
            "Order of the playback buttons. Hidden buttons keep their place.";
        show_previous: bool = true, "Previous button", Toggle, "P works without it.";
        show_play: bool = true, "Play button", Toggle, "Space works without it.";
        show_next: bool = true, "Next button", Toggle, "N works without it.";
        show_shuffle: bool = true, "Shuffle button", Toggle, "S works without it.";
        show_repeat: bool = true, "Repeat button", Toggle, "R works without it.";
        show_skip: bool = false, "Skip buttons", Toggle,
            "Show buttons that jump back and forward within the track.";
        skip_seconds: f32 = 10.0, "Skip length", slider(5.0, 60.0, 5.0, "s"),
            "How far the skip buttons and the arrow keys jump.";
        restart_first: bool = false, "Previous restarts the track", Toggle,
            "After three seconds, previous goes to the start of the track first.";
        layout: ControlLayout = ControlLayout::Auto, "Layout", Choice(ControlLayout::OPTIONS),
            "How the buttons are distributed.";
        button_style: ButtonStyle = ButtonStyle::Auto, "Button style", Choice(ButtonStyle::OPTIONS),
            "Background of the buttons.";
        button_size: Auto<f32> = Auto::Auto, "Button size", auto(24.0, 64.0, 1.0, "px"),
            "Size of the standard buttons. The play button scales along.";
        button_spacing: Auto<f32> = Auto::Auto, "Button spacing", auto(0.0, 28.0, 1.0, "px"),
            "Gap between buttons.";
        show_progress: bool = true, "Progress bar", Toggle, "The left and right arrows seek without it.";
        progress_style: ProgressStyle = ProgressStyle::Auto, "Progress style", Choice(ProgressStyle::OPTIONS),
            "The barcode is drawn from the colours of the cover.", if |c| c.controls.show_progress;
        progress_height: Auto<f32> = Auto::Auto, "Progress height", auto(2.0, 28.0, 1.0, "px"),
            "Thickness of the progress bar.", if |c| c.controls.show_progress;
        progress_handle: HandleMode = HandleMode::Auto, "Progress handle", Choice(HandleMode::OPTIONS),
            "When the grip is visible.", if |c| c.controls.show_progress;
        time: TimeDisplay = TimeDisplay::Total, "Time", Choice(TimeDisplay::OPTIONS),
            "How time is shown next to the progress bar.", if |c| c.controls.show_progress;
        show_volume: bool = true, "Volume control", Toggle, "The up and down arrows change the volume without it.";
        volume_target: VolumeTarget = VolumeTarget::Player, "Volume controls", Choice(VolumeTarget::OPTIONS),
            "Use the player's own volume where it has one, otherwise the system volume. Windows only has the system volume.";
        volume_step: f32 = 5.0, "Volume step", slider(1.0, 20.0, 1.0, "%"),
            "Change per scroll notch, arrow key or hotkey press.";
        scroll_volume: bool = true, "Scroll to change volume", Toggle,
            "Scrolling anywhere on the flyout changes the volume.";
        show_settings: bool = true, "Settings button", Toggle,
            "Show the settings button. Ctrl+, and the tray menu always work.";
        show_pin: bool = true, "Pin button", Toggle,
            "Show the button that keeps the flyout open.";
        show_close: bool = true, "Close button", Toggle,
            "Show the button that closes the flyout. Escape and the hotkey work without it.";
    }

    artwork: Artwork "Artwork" "The album cover and the colours taken from it." {
        show: bool = true, "Show artwork", Toggle, "The cover settings below apply only while this is on.";
        size: Auto<f32> = Auto::Auto, "Size", auto(40.0, 420.0, 2.0, "px"),
            "Edge length of the cover.", if |c| c.artwork.show;
        position: ArtPosition = ArtPosition::Auto, "Position", Choice(ArtPosition::OPTIONS),
            "Side of the panel the cover sits on. Strata stacks vertically, so there it moves the volume column. Poster centres the cover, so there it matters once the cover is smaller than the panel.",
            if |c| c.artwork.show;
        corner_radius: Auto<f32> = Auto::Auto, "Corner radius", auto(0.0, 60.0, 1.0, "px"),
            "Roundness of the cover.", if |c| c.artwork.show;
        blur: f32 = 0.0, "Blur", slider(0.0, 40.0, 1.0, "px"),
            "Softens the cover itself.", if |c| c.artwork.show;
        saturation: f32 = 1.0, "Saturation", slider(0.0, 2.0, 0.05, "x"),
            "0 is black and white, 1 is the original.", if |c| c.artwork.show;
        shadow: Auto<f32> = Auto::Auto, "Shadow", auto(0.0, 1.0, 0.05, ""),
            "Shadow under the cover.", if |c| c.artwork.show;
        wash: Auto<f32> = Auto::Auto, "Background wash", auto(0.0, 1.0, 0.05, ""),
            "Tints the panel with the blurred cover.";
        dynamic_colors: bool = false, "Dynamic colours", Toggle,
            "Let designs take colours from the cover by themselves. Off uses their fixed palette, unless the accent, backdrop or wash is set to use the artwork. Sliver's barcode is always made from the cover.";
        transition: ArtAnim = ArtAnim::None, "Track change", Choice(ArtAnim::OPTIONS),
            "Animation when the cover changes.", if |c| c.artwork.show;
        fallback: ArtFallback = ArtFallback::Pattern, "Without artwork", Choice(ArtFallback::OPTIONS),
            "Shown when a track has no cover.", if |c| c.artwork.show;
        click: ArtClick = ArtClick::PlayPause, "Clicking the cover", Choice(ArtClick::OPTIONS),
            "What a click on the cover does.", if |c| c.artwork.show;
    }

    media: Media "Media" "Which players to follow and what to show about them." {
        session: SessionPolicy = SessionPolicy::Smart, "Follow", Choice(SessionPolicy::OPTIONS),
            "How the active player is chosen when several are open. When all are paused, the last one that played stays.";
        preferred_player: String = String::new(), "Preferred player", Text { hint: "spotify" },
            "Part of a player's name. It wins whenever it is available.";
        priority: Vec<String> = vec!["spotify".into(), "vlc".into()], "Player priority", List { hint: "Player name" },
            "Earlier names win when several players are playing.", if |c| c.media.session == SessionPolicy::Smart;
        ignored: Vec<String> = Vec::new(), "Ignored players", List { hint: "Player name" },
            "Players the flyout never shows.";
        show_artist: bool = true, "Artist", Toggle, "Show the artist.";
        show_album: bool = true, "Album", Toggle, "Show the album where the design has room.";
        show_source: bool = true, "Player name", Toggle, "Show which app is playing.";
        demo: DemoMode = DemoMode::Auto, "Demo player", Choice(DemoMode::OPTIONS),
            "Fictional sample tracks with working controls. When idle means no real player was found.";
        refresh: f32 = 1000.0, "Position refresh", slider(250.0, 5000.0, 250.0, "ms"),
            "How often to ask the player for its position while the flyout is open. Other changes arrive immediately.";
    }

    windows: Windows "Windows" "Windows-only integration. Ignored on Linux." {
        crop_spotify_artwork: bool = true, "Crop Spotify's frame", Toggle,
            "Spotify adds a border and its logo to covers it sends to Windows. This removes them.";
        hide_from_capture: bool = false, "Hide from screen capture", Toggle,
            "Keep the flyout out of screenshots, recordings and screen sharing.";
    }

    linux: Linux "Linux" "Linux-only integration. Ignored on Windows." {
        display: LinuxDisplay = LinuxDisplay::Auto, "Display protocol", Choice(LinuxDisplay::OPTIONS),
            "Automatic prefers X11 or XWayland, because Wayland does not let apps position their windows. Needs a restart.";
        mixer: LinuxMixer = LinuxMixer::Auto, "System mixer", Choice(LinuxMixer::OPTIONS),
            "Tool used to change the system volume.";
        ignore_proxies: bool = true, "Ignore proxy players", Toggle,
            "Skip playerctld, which repeats other players.";
        remote_artwork: bool = true, "Download artwork", Toggle,
            "Fetch covers that players publish as web links. Off shows only local covers.";
    }

    advanced: Advanced "Advanced" "Performance, logging and developer options." {
        max_fps: u32 = 60, "Frame rate limit", slider(15.0, 240.0, 5.0, "fps"),
            "Upper limit while something is moving. Nothing is drawn while the flyout is still or hidden.";
        vsync: bool = true, "Vertical sync", Toggle,
            "Avoids tearing. Off lowers latency slightly.";
        gpu_backend: GpuBackend = GpuBackend::Auto, "Graphics API", Choice(GpuBackend::OPTIONS),
            "Automatic picks Direct3D 12 on Windows and Vulkan or OpenGL on Linux. Needs a restart.";
        gpu_power: GpuPower = GpuPower::Low, "Graphics card", Choice(GpuPower::OPTIONS),
            "Preferred card on machines with two. Needs a restart.";
        release_gpu: bool = true, "Free graphics memory when hidden", Toggle,
            "Uses less memory in the background. The first open after a pause takes slightly longer.";
        log_level: LogLevel = LogLevel::Info, "Log level", Choice(LogLevel::OPTIONS),
            "How much detail the log contains.";
        log_to_file: bool = false, "Write a log file", Toggle,
            "Saves the log next to the configuration file.";
        show_fps: bool = false, "Show FPS and frame timing", Toggle,
            "Developer option: overlay with frames per second, time and count. Frames are only drawn when something moves, so a still flyout shows a low number.";
        show_bounds: bool = false, "Show hit areas", Toggle,
            "Developer option: outline everything that can be clicked.";
    }
}

/// Looks a field up by its `section.key` path.
pub fn field(path: &str) -> Option<&'static Field> {
    let (s, k) = path.split_once('.')?;
    FIELDS.iter().find(|f| f.section == s && f.key == k)
}
