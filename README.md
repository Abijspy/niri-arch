# niri-arch

A niri desktop for Arch Linux with Waybar, Rofi and a matching SDDM login screen, plus two settings apps that share one look:

- **Desktop Studio** (`Mod+S`): every setting of the desktop in one window
- **SDDM Studio**: login screen theme and SDDM settings
- **Dock:** pinned and open apps, hidden until you need it
- **Bar popup** (click the clock): calendar, world clocks, timer, alarms, weather, status and a calculator

All of them are written in Rust with GTK 4.

![Desktop](docs/desktop.jpg)
![Desktop Studio](docs/studio.jpg)
![Calendar and weather popup](docs/panel.jpg)
![Login screen](docs/login.jpg)

## Install

You need Arch Linux with a normal user that can use `sudo`.

```sh
tar xf niri-arch.tar.gz
cd niri-arch
./install.sh
```

The installer asks what you want, step by step: packages and extras, login screen, terminal, file manager, browser, colors, dark or light, bar style, dock and keyboard layout.
It shows a summary at the end, and changes nothing before you agree. `Esc` goes back a step.

It installs the packages with pacman, together with all system updates, because Arch doesn't support partial upgrades. pacman lists them and asks once more.
If something goes wrong there, you can try again, renew Arch's package keys, or go on with fewer packages.

Restart and choose **Niri** on the login screen. Needs niri 26.04 or newer, for blur and optional includes.

**Later:** run `./install.sh` again to update. It keeps your settings and remembers your choices. The same menu brings back your old config, which was copied to `~/.local/share/niri-arch-backups/` first.

**Without questions:** `./install.sh --yes`. With `--dry-run` it only shows the steps. `./install.sh --help` lists all options, for example `--without bluetooth`.

**The apps come as Arch packages:** `niri-arch-apps` (Desktop Studio, dock, calendar popup) and `niri-arch-sddm` (login theme, SDDM Studio). GitHub builds them, and pacman knows them like any other package. The installer takes them from the `packages` folder of `niri-arch.tar.gz`, or downloads them from the [releases page](https://github.com/Abijspy/niri-arch/releases) and checks their checksums. If there are none for this version, or with `--build`, it builds the apps on your computer, which takes a few minutes.

**Updating:** when there is a new release, a notification says so and the bar counts it. Open **Desktop Studio > System > Updates** and press **Update…**, or run `~/.config/niri-arch/bin/nr-upgrade install`. It downloads the release, checks it, shows what is new and asks before it installs. Your settings and `local.*` files stay; the old config is saved. The check asks GitHub every few hours and can be turned off on the same page. `pacman -Syu` alone doesn't know about new releases.

## Shortcuts

`Mod` is the Super (Windows) key.

| Keys | Action |
| --- | --- |
| `Mod+Space` | App launcher |
| `Mod+Return` | Terminal |
| `Mod+S` | Desktop Studio |
| `Mod+E`, `Mod+B` | Files, web browser |
| `Mod+Y` | Clipboard history |
| `Mod+X` | Power menu |
| `Mod+Shift+T`, `Mod+Shift+W` | Theme, wallpaper |
| `Mod+O` | Overview |
| `Mod+Q`, `Mod+F`, `Mod+V` | Close, maximize, float |
| `Mod+arrows` or `Mod+HJKL` | Move focus; add `Ctrl` to move the window |
| `Mod+1` to `Mod+9` | Workspace; add `Ctrl` to move the column there |
| `Super+Alt+L` | Lock |
| `Print` | Screenshot |
| `Mod+Print` | Screenshot menu |
| `Mod+Shift+M` | Light or dark |
| `Mod+Shift+.` | Emoji |
| `Mod+Shift+C` | Calculator |
| `Mod+Shift+X` | Copy text from the screen |
| `Mod+Shift+G` | Game mode |
| `Mod+Ctrl+D` | Dock on or off |
| `Mod+Ctrl+T` | Bar style |
| `Mod+Ctrl+B`, `Mod+Shift+B` | Hide or show the bar, reload it |
| `Mod+Shift+/` | Show all shortcuts |

## The bar

| Click | Opens |
| --- | --- |
| Clock | Calendar. Right-click: timer |
| Weather | Forecast. It shows up once you choose a city in the popup |
| Timer or next event | Calendar. Only there while a timer runs, or an event or alarm is less than an hour away |
| Battery | Status: battery time, power mode, volume, brightness, Wi-Fi, Bluetooth, processor and memory |
| Camera | Screenshot of an area. Right-click: window, screen, 5-second delay, color picker |

A second click or `Esc` closes the popup. A click elsewhere closes it too if you turn off focus by mouse (Mouse and touchpad).

**Calendar** reads every `.ics` file under `~/.local/share/calendars`, also ones synced by [vdirsyncer](https://vdirsyncer.pimutils.org). Events you add go in `personal/` there.
Events from other calendars can be seen but not changed. Rare repeat rules, such as "the last workday of the month", show only their first date.

**Alarms and timers** ring while you are logged in and the computer is awake.

**Weather** comes from [Open-Meteo](https://open-meteo.com), free for non-commercial use and without an account. It is sent the coordinates of the city you choose, and nothing before you choose one.

### Styles and layouts

![Bar styles: One bar, Islands, Bubbles, Outline, Color blocks, Glass, Underline, Clear](docs/bars.jpg)

| | |
| --- | --- |
| Bar style (`Mod+Ctrl+T`) | One bar, Islands, Bubbles, Outline, Color blocks, Glass, Underline, Clear |
| Layout | Standard, Workspaces in the middle, Taskbar, Minimal. Or drag the modules yourself |
| Pinned apps | Up to 12 app icons on the bar |
| Tools group | Clipboard, wallpaper, bar style, night light, power mode, shortcuts and settings, folded behind one icon |
| Fold the system group | Processor, memory and updates behind one icon |
| Show the bar | Always, or only while the overview is open |

These are in Desktop Studio under **Waybar** and **Bar modules**. Every style works with every color theme.

To make your own style, copy one from `~/.config/waybar/styles/` to `my-something.css` there. It then appears in the list, and updates keep it.
Put `nr:pieces` in its first comment if the bar is drawn as separate pieces.

`desktop-studio --set bar_style=islands` changes a setting from a script.

## The dock

Push the pointer to the bottom edge to show it. It also shows in the overview and on an empty workspace.

| Click | Does |
| --- | --- |
| Left | Opens the app, or goes to its window. Again: its next window |
| Middle | Opens another window |
| Right | Windows, new window, pin or unpin, close |

Dots show open windows. Size, edge (bottom, left or right), pinned apps, and always or never showing it are in Desktop Studio under **Dock**. `Mod+Ctrl+D` turns it off and on.

## Colors

### Light and dark

`Mod+Shift+M` switches the whole desktop, and tells apps to follow. Every theme has both sides; for your own themes the light side is made from the two accent colors.
The login screen keeps its own theme.

![Light mode and the dock](docs/light.jpg)

### Colors from the wallpaper

Turn it on in Desktop Studio under **Colors**, or pick **my-wallpaper** with `Mod+Shift+T`. Every wallpaper change then makes a new theme for the whole desktop.
Wallpapers can also change by themselves, every 5 minutes to 3 hours.

## Desktop Studio

| Group | Pages |
| --- | --- |
| Connections | Network (Wi-Fi, wired, VPN), Bluetooth |
| Screen and sound | Displays (brightness, resolution, night light), Sound (volume, balance, devices, apps), Screenshots |
| Input | Keyboard, Mouse and touchpad, Other pointers (TrackPoint, trackball, tablet, touchscreen), Shortcuts |
| Look | Colors and wallpaper, Fonts and icons, Effects |
| Windows | Windows, Workspaces, Overview (blur, corners, window switcher), Window rules, Panel rules |
| Bar and menus | Waybar, Bar modules, Dock, Clock and weather, Rofi, Notifications |
| Apps | Default apps, Startup, Terminal |
| Accounts | Users, Login screen, Privacy |
| System | Power, Storage, Updates, Printers, Date and time, Language, Accessibility, Advanced |
| About | Distribution, desktop and hardware |

The groups are in the sidebar and their pages are tabs. `Ctrl+Page Down` and `Ctrl+Page Up` switch tabs.

**Users** adds and removes accounts, and changes names, pictures, passwords, account types, shells and groups. It can also block an account or sign someone out.
You can't block or remove your own account, or take the administrator role from the last one who has it.

The installer offers kitty, foot, Alacritty and Ghostty as terminal. foot, Alacritty and Ghostty follow the theme if they had no config before; their other settings are in their own config. kitty and Nautilus are always installed, because the settings apps and file dialogs use them.

**The lock screen** (`Super+Alt+L`) looks like the login screen, so its layout, clock, wallpaper and colors come from SDDM Studio. For your desktop's wallpaper and colors instead, see System > Power. It is a program of its own, `desktop-lock`; swaylock is there in case it stops. If your password isn't taken, press `Ctrl+Alt+F3`, log in there and run `pkill -USR1 desktop-lock`, then go back with `Ctrl+Alt+F1` or `F2`.

**Default apps** also covers any other file type: type its ending and choose an app. `Mod+Return`, `Mod+E` and `Mod+B` open the terminal, file manager and browser you choose there.

`Ctrl+F` searches everything. Pages for the running system apply right away; the others have **Save** and **Undo last save**, up to 20 steps.
Before saving, the app asks niri to check the result. Monitor changes go back by themselves after 15 seconds unless you keep them.
`desktop-studio --page Sound` opens one page, which is what clicking the Waybar icons does.

Pages use the standard tools: NetworkManager, BlueZ, PipeWire, systemd, CUPS and others. If one is missing, the page offers to install it.
Tasks that need administrator rights ask in a password popup, from polkit-gnome or, if that is the one installed, polkit-kde-agent.

## Small tools

- **Emoji:** search by name or meaning. It is typed where the cursor is, and copied.
- **Calculator:** also percentages (`200 + 10%`), brackets, powers, roots and `sin 30`. Old results stay in the list.
- **Copy text from the screen:** mark an area, press `Space`, and its text is copied. For other languages, install for example `tesseract-data-hin` and set `eng+hin` in Desktop Studio under **Screenshots**.
- **Game mode:** turns off animations, blur, shadows, notifications and the screen lock, and uses full power if the computer can switch. Turning it off restores everything.

## niri settings

Desktop Studio covers niri's layout, looks, animations, input devices, monitors, overview, window switcher, named workspaces, window rules, shortcuts and environment.
**Shortcuts** has a list of everything niri can do. Every save is checked by niri first.

**Blur for single apps** is in Look > Effects: choose the app and how see-through it is. Blur only shows through a see-through window, so its text and pictures become a little see-through too.

**For special cases** there are rules for bars, menus and other panels (Windows > Panel rules), a gap, column width and own resolution per monitor (Displays > More for this monitor), gradient borders, six looks for opening and closing windows or your own shader file, and switches for graphics problems (System > Advanced).

Not in the app, but possible in `~/.config/niri/local.kdl`: the keys inside the window switcher, a layout per named workspace, and the Mod key for niri inside a window.

## Changing things

Use the two Studio apps, or edit files. Your own files are never overwritten and always win:

| File | For |
| --- | --- |
| `~/.config/niri/local.kdl` | Anything in niri |
| `~/.config/waybar/local.jsonc`, `local.css` | Waybar |
| `~/.config/rofi/local.rasi` | Rofi |
| `~/.config/kitty/local.conf` | kitty |

The installer also keeps your alarms, clocks and city (`~/.config/niri-arch/clock.json`).

Files named `studio.*` are written by Desktop Studio, and `colors.*` by the theme switcher, so edits there are lost.

Themes: Catppuccin Mocha, Tokyo Night, Gruvbox Dark, Rosé Pine and Nord. Make your own in Desktop Studio under Colors.
From a terminal: `nr-theme set nord`, or `nr-theme set nord --login` to change the login screen too (asks for your password).
If `nr-theme` or `desktop-studio` isn't found, add `~/.local/bin` to your PATH.

## SDDM Studio

It works with any installed SDDM theme, not only the included one (Ridgeline), and shows whatever settings that theme offers.
Settings go to `/etc/sddm.conf.d/zz-sddm-studio.conf`. Saving asks for an administrator password.

`sddm-studio --list` shows every setting and which file it comes from. `--set`, `--theme`, `--preset`, `--preview` and `--undo` also work without the window.

**If the login screen doesn't start:** press `Ctrl+Alt+F3`, log in, then run

```sh
sudo rm /etc/sddm.conf.d/zz-sddm-studio.conf
sudo systemctl restart sddm
```

What changed in each version is in [release-notes.md](release-notes.md).

## Developing

`.github/workflows/packages.yml` builds the packages on every push and tries the installer on a clean Arch system. To publish a release: raise the version in `studio/Cargo.toml`, add it to `release-notes.md`, then on GitHub open **Actions > Packages > Run workflow** and tick **Publish**. To build the packages yourself: `cd packaging && makepkg -s`.

```sh
cd studio
cargo test     # with niri installed, also checks every setting against it
cargo run --bin desktop-studio
```

`app/` holds the windows, `dock/` the dock, `helper/` the small program that writes SDDM's files as root.

## Troubleshooting

- **No password popup:** install `polkit-gnome` or `polkit-kde-agent` and log in again.
- **niri shows a config error:** run `niri validate`.
- **Stutter on an older GPU:** Desktop Studio, Effects, turn off blur.
- **NVIDIA uses a lot of video memory:** see https://github.com/niri-wm/niri/wiki/Nvidia

## Credits

Layout ideas came from looking at public setups, mainly saatvik333/niri-dotfiles, 0xrinful/dotfiles and uiriansan/SilentSDDM.
No code or artwork was copied from them. Palettes are by the Catppuccin, Tokyo Night, Gruvbox, Rosé Pine and Nord projects.
The wallpapers are drawn by `tools/make_wallpapers.py`. MIT license.
