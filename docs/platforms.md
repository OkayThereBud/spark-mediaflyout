# What differs between systems

| | Windows | Linux |
|---|---|---|
| Players | System media sessions: Spotify, browsers and most others | MPRIS over D-Bus: Spotify, browsers, VLC, mpv with its MPRIS plugin |
| Player volume | None: Windows can't reach a player's own slider, so the volume control changes the system volume | What the player offers over MPRIS |
| System volume | Core Audio | `wpctl` or `pactl` |
| Hotkeys | Yes | X11: yes. Wayland: if the desktop offers the shortcuts portal |
| Tray icon | Yes | KDE and most others. GNOME needs the AppIndicator extension |
| Theme, accent, reduced motion | Followed live | Followed live through the settings portal |
| Position of your choice | Yes | X11 and XWayland. Not on native Wayland |
| Desktop blurred behind the flyout | Yes | X11 only |
| Start with the system | `Run` key of your user | `~/.config/autostart`; as a Flatpak, the background portal |

## Limits worth knowing

- **The blurred background is a picture** taken just before the flyout opens, so
  a video behind it does not keep moving. This keeps the blur the same for every
  design and system. Where the screen cannot be captured, the glass is tinted
  from the cover instead.
- **Players decide what they support.** Buttons a player does not offer are
  dimmed. Some report a feature and then ignore it: mpv's MPRIS plugin does that
  with shuffle.

### Linux

- **Wayland does not let programs place their windows**, keep them on top or
  grab keys. The default is therefore XWayland, where position and staying on
  top work. `linux.display = "wayland"` switches to native Wayland, where the
  compositor decides where the flyout appears.
- **Without the shortcuts portal** on Wayland, add a shortcut for
  `spark-mediaflyout toggle` in your desktop's keyboard settings.
- **Rounded corners and shadows need a compositor** on X11. Every common desktop
  has one.
- **With no window manager at all**, clicking elsewhere does not close the
  flyout, because nothing moves the keyboard focus. Escape and the hotkey do.
- **Panels and docks** may stay above the flyout when it is placed over them;
  the window manager decides that.
- **As a Flatpak** the program asks the desktop's background portal to start it
  with the system. The desktop may ask you first, or refuse; the settings window
  then says so.

## What has been tried

| | |
|---|---|
| Windows 11 | Opening, real media sessions (play, seek, skip, shuffle, repeat), tray icon, hotkey registration, start with the system, settings window |
| Debian 13 in a virtual display: X11 with openbox, with and without compositor | Opening, hotkey, mouse, wheel, dragging, outside click, covers, tray, live theme change, file dialogs, start with the system, settings window, with mpv |
| Debian 13, native Wayland with sway | Opening, hiding, settings window, the advice when hotkeys are unavailable |

Which [packages](../packaging/README.md#what-has-been-tried) were tried, and on what, is listed with them.

Not tried yet: the volume control changing the Windows volume,
more than one physical monitor (only the placement code is
tested for that), the Wayland shortcuts portal, GNOME and KDE sessions, and on
Windows dragging and outside clicks with a real mouse.
