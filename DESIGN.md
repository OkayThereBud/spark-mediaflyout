# Design

Notes on why the flyout and its settings window look the way they do. Code
changes that touch the look should follow them or update them.

## Flyout

- **Six designs, each its own object** (Fluent, Sliver, Strata, Gatefold, Field
  Unit, Poster), so switching design changes more than colours. Sliver,
  Strata, Gatefold and Field Unit have their own typeface.
- **Fluent** follows the system font and accent, to sit with the desktop.
  Poster builds on it.
- **Poster is the default**: it puts the cover first, which is what people look
  at when a track changes.
- **Accents**: blue in Sliver, indigo in Strata, orange in Field Unit (darker on
  the light panel so it stays at 3:1). The cover or a custom colour can
  replace them.
- **Reduce motion**, or the system setting, makes the animations instant, in
  the flyout and in the settings window.

## Settings window

- **Inter**, so the settings stay neutral and the previews show the designs'
  own typefaces without competing with them.
- **One height, radius and focus ring** for every control (`widgets.rs`).
  Outlines, switches and slider tracks are at least 3:1 against the
  background, and text at least 4.5:1, in both themes.
- **The accent marks the chosen thing**: the selected design, a switch that is
  on, the chosen option, keyboard focus.
- **Previews beside the settings** from 960 px of window width, so a change
  shows before the flyout opens.
