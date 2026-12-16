# Settings file

Everything in the settings window is stored in one TOML file:

| | |
|---|---|
| Windows | `%APPDATA%\SparkMediaflyout\config.toml` |
| Linux | `$XDG_CONFIG_HOME/spark-mediaflyout/config.toml`, usually `~/.config/…` |

`--config <file>` uses another one. [config.example.toml](config.example.toml)
is the file with every setting at its default, each with its meaning and range.

- **Editing by hand** works while the program runs. Changes apply within a few
  seconds while the flyout or settings window is open, and otherwise the next
  time one opens. A hidden flyout does not watch the file.
- **`"auto"`** means the active design decides. Give a value to override it in
  every design.
- **Your comments stay.** Saving from the window only touches values that changed.
- **Mistakes do no harm.** A wrong or out-of-range value falls back or is
  clamped on its own, and the settings window says which. If the file is not
  valid TOML at all, a running program keeps its current settings. At startup it
  uses defaults, copies your file to `config.invalid.toml` and leaves the
  original alone until you change a setting.
- **Old files are upgraded.** `version` at the top records the layout. The
  previous file is kept as `config.old.toml`.

Import, export, reset and "open file" are under Settings → Advanced. An import
can be undone.

The position of a dragged flyout is kept apart, in `state.toml`, along with
the settings window's position, size and whether it was maximized when it last
closed. Wayland does not let apps place their windows, so there the settings
window gets back only its size and maximized state.

## Adding a setting

`src/config/schema.rs` is the only place a setting is declared: its type,
default, label, control, range and explanation. The file format, validation,
comments and settings window all come from that one line. Renaming or moving one
needs a step in `src/config/migrate.rs` and a higher `VERSION`. Afterwards,
run `cargo test --test config` with the environment variable `UPDATE_DOCS=1` to
refresh the example file.
