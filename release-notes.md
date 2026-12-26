# Release notes

A niri desktop for Arch Linux with Waybar, Rofi, an SDDM login theme and settings apps written in Rust.

## New in 1.7.0

- **Blur for single apps:** choose an app and how see-through it is (Look > Effects)
- **The installer asks for your terminal, file manager and web browser** and sets them as default
- **More niri settings:** panel rules, layout and own resolution per monitor, gradient borders, looks for opening and closing windows, and an Advanced page for graphics problems

## New in 1.6.0

- **Guided installer:** choose packages, login screen, browser, colors, bar style, dock and keyboard with the arrow keys. It also updates, repairs a failed package step and brings back your old config

## New in 1.5.0

- **All common niri settings in Desktop Studio:** window rules, named workspaces, overview and its blur, window switcher, tab bar, borders, shadows, each animation, TrackPoint, trackball, tablet, touchscreen, environment variables and more
- **Calculator** in the bar popup, **emoji picker**, **copy text from the screen** and **game mode**

## New in 1.4.0

- **Light mode** (`Mod+Shift+M`) for the whole desktop, with a light side for every theme
- **Dock:** pinned and open apps at the bottom, left or right, hidden until needed

## New in 1.3.0

- **Eight bar styles** (`Mod+Ctrl+T`), four layouts, and room for your own styles
- **Pinned apps, a taskbar and fold-out groups** on the bar
- **Colors from the wallpaper** for the whole desktop, and wallpapers that change by themselves
- **Show the bar only in the overview**, plus shortcuts to hide or reload it

## New in 1.2.0

- **Bar popup** (click the clock): calendar with events and reminders, world clocks, timer, stopwatch, alarms, weather and status
- **Status:** battery time, power mode, volume, brightness, Wi-Fi, Bluetooth, processor and memory
- **Screenshot button:** area, window, whole screen, 5-second delay and color picker
- **Desktop Studio:** new pages *Screenshots* and *Clock and weather*

## New in 1.1.0

- **Grouped pages** in the Desktop Studio sidebar, so settings are easier to find
- **Accounts:** manage the users on the computer
- **Default apps** for more file types, **left and right balance** for sound, and an About page with details of your distribution

## New in 1.0.0

- **Desktop Studio covers the whole desktop:** network, Bluetooth, sound, displays, power, users, language, storage, updates, privacy and accessibility, with a search across all settings
- **Both settings apps rewritten in Rust** with GTK 4
- **Password popup** from polkit-gnome or polkit-kde-agent

## Install or update

Needs Arch Linux (x86_64) and niri 26.04 or newer. Download `niri-arch.tar.gz` from the [releases page](https://github.com/Abijspy/niri-arch/releases) if it is there; it has the apps ready-built. Or clone this repository, and the installer builds them.

```sh
sha256sum -c niri-arch.tar.gz.sha256    # optional
tar xf niri-arch.tar.gz
cd niri-arch
./install.sh
```

The installer backs up your current config first and keeps your own settings. `./install.sh --restore` goes back.
The "Source code" files that GitHub adds have no ready-built apps, so the installer builds them, which takes a few minutes.

## Not tested yet

Tested in a nested niri session, not on a full Arch install. Still unchecked: package installation, a real SDDM login, the password popup, live weather, a real battery and the alarm sound.
