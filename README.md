# niri-arch

A niri desktop for Arch Linux with Waybar, Rofi and a matching SDDM login screen, plus two settings apps that share one look:

- **Desktop Studio** (`Mod+S`): every setting of the desktop in one window
- **SDDM Studio**: login screen theme and SDDM settings

Both apps are written in Rust with GTK 4.

![Desktop](docs/desktop.jpg)
![Desktop Studio](docs/studio.jpg)
![Login screen](docs/login.jpg)

## Install

You need Arch Linux with a normal user that can use `sudo`.

```sh
tar xf niri-arch.tar.gz
cd niri-arch
./install.sh --dry-run    # optional: shows every step, changes nothing
./install.sh
```

From a git clone, the installer first builds the two apps, which takes a few minutes. The `niri-arch.tar.gz` archive has them ready-built.

Restart and choose **Niri** on the login screen. Needs niri 26.04 or newer, for blur and optional includes.

The installer first copies your current niri, Waybar, Rofi, mako, kitty, swaylock and swayidle config to
`~/.local/share/niri-arch-backups/`. `./install.sh --restore` puts back the oldest copy and removes the SDDM theme and SDDM Studio.
Other options: `./install.sh --help`.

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
| `Mod+Shift+/` | Show all shortcuts |

## Desktop Studio

| Group | Pages |
| --- | --- |
| Connections | Network (Wi-Fi, wired, VPN), Bluetooth |
| Screen and sound | Displays (brightness, resolution, night light), Sound (volume, balance, devices, apps) |
| Input | Keyboard, Mouse and touchpad, Shortcuts |
| Look | Colors and wallpaper, Fonts and icons, Windows, Effects |
| Bar and menus | Waybar, Bar modules, Rofi, Notifications |
| Apps | Default apps, Startup, Terminal |
| Accounts | Users, Login screen, Privacy |
| System | Power, Storage, Updates, Printers, Date and time, Language, Accessibility |
| About | Distribution, desktop and hardware |

The groups are in the sidebar and their pages are tabs. `Ctrl+Page Down` and `Ctrl+Page Up` switch tabs.

**Users** adds and removes accounts, and changes names, pictures, passwords, account types, shells and groups. It can also block an account or sign someone out.
You can't block or remove your own account, or take the administrator role from the last one who has it.

**Default apps** also covers any other file type: type its ending and choose an app. `Mod+Return`, `Mod+E` and `Mod+B` open the terminal, file manager and browser you choose there.

`Ctrl+F` searches everything. Pages for the running system apply right away; the others have **Save** and **Undo last save**, up to 20 steps.
Before saving, the app asks niri to check the result. Monitor changes go back by themselves after 15 seconds unless you keep them.
`desktop-studio --page Sound` opens one page, which is what clicking the Waybar icons does.

Pages use the standard tools: NetworkManager, BlueZ, PipeWire, systemd, CUPS and others. If one is missing, the page offers to install it.
Tasks that need administrator rights ask in a password popup, from polkit-gnome or, if that is the one installed, polkit-kde-agent.

## Changing things

Use the two Studio apps, or edit files. Your own files are never overwritten and always win:

| File | For |
| --- | --- |
| `~/.config/niri/local.kdl` | Anything in niri |
| `~/.config/waybar/local.jsonc`, `local.css` | Waybar |
| `~/.config/rofi/local.rasi` | Rofi |
| `~/.config/kitty/local.conf` | kitty |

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

## Developing

```sh
cd studio
cargo test     # with niri installed, also checks every setting against it
cargo run --bin desktop-studio
```

`app/` holds both windows, `helper/` the small program that writes SDDM's files as root.

## Troubleshooting

- **No password popup:** install `polkit-gnome` or `polkit-kde-agent` and log in again.
- **niri shows a config error:** run `niri validate`.
- **Stutter on an older GPU:** Desktop Studio, Effects, turn off blur.
- **NVIDIA uses a lot of video memory:** see https://github.com/niri-wm/niri/wiki/Nvidia

## Credits

Layout ideas came from looking at public setups, mainly saatvik333/niri-dotfiles, 0xrinful/dotfiles and uiriansan/SilentSDDM.
No code or artwork was copied from them. Palettes are by the Catppuccin, Tokyo Night, Gruvbox, Rosé Pine and Nord projects.
The wallpapers are drawn by `tools/make_wallpapers.py`. MIT license.
