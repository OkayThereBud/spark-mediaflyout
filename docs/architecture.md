# How it is built

## Why egui

The flyout needs a small transparent window, custom-drawn controls, per-pixel
effects and almost no cost while hidden. What was weighed:

| | |
|---|---|
| **egui + wgpu** (chosen) | Immediate drawing makes six different layouts cheap, and nothing runs when no frame is asked for. The window loop stays ours. Its stock widgets look like a tool, so none are used: every control is painted by this crate. |
| Tauri | A web view: more memory, and most of the interface would be JavaScript. |
| Slint, iced | Good toolkits, but their styling and window models give less control over blur, material and entrance animation. |
| WinUI and GTK | Two interfaces to write and keep alike. |

egui provides layout, input, text shaping and accessibility output. wgpu draws
through Direct3D 12 on Windows and Vulkan or OpenGL on Linux. winit opens the
windows, driven by our own shell instead of eframe, because the flyout has to be
prepared before it is shown and released after it is hidden.

## Parts

| | |
|---|---|
| `app/` | Event loop, graphics setup, the flyout window, placement, command line |
| `flyout/` | State, look and shared controls of the flyout; knows no window |
| `designs/` | One file per design: layout and paint only |
| `settings/` | Settings window, design studio, live previews |
| `media/` | Sessions, player choice, optimistic updates, covers and their colours, demo player |
| `config/` | Schema, file handling, upgrades |
| `platform/` | One interface with a `windows` and a `linux` implementation |
| `ui/` | Fonts, icons, text, painting helpers, motion, backdrop blur |

System calls live only in `platform/`.

## Threads

The interface runs on the main thread and does not wait for players. Media,
mixer, tray, hotkeys and file dialogs have their own threads and send a `Signal`
through the event loop. Commands go back over a channel. A click shows its
result at once and is corrected if the player answers differently.

## Drawing

A frame is drawn only when something changes: an animation, a progress tick,
input. Hidden means no frames. A minute after hiding, the graphics device is
released too (`advanced.release_gpu`).

The flyout and the previews in the studio share one code path, so a preview
cannot differ from the real thing.

## Tests

`cargo test` covers the settings file (round trips, bad values, upgrades,
damaged files), placement on several monitors, all six designs with clicks and
keys, and the settings window. It draws off screen and needs no desktop.

To look at the results:

```
cargo run --example snapshot -- <folder>    # designs in many states
cargo run --example settings -- <folder>    # pages of the settings window
cargo run --example icon                    # writes the icon files
```

The flyout's icon fonts in `assets/fonts/icons` are made by
`tools/icons/build.py` from pinned releases of each icon set. It keeps only the
icons listed in `FLYOUT` in `src/ui/icons.rs`, at Phosphor's code points, so
change that list and run it again (`pip install fonttools brotli`, then
`python tools/icons/build.py --cache <folder>`) to add one.
