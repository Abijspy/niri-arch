# niri-arch

A niri desktop for Arch Linux with Waybar, Rofi and a matching SDDM login screen, plus two settings apps that share one look:

- **Desktop Studio** (`Mod+S`): niri, Waybar, Rofi, colors, wallpaper, monitors, shortcuts
- **SDDM Studio**: login screen theme and SDDM settings

![Desktop](docs/desktop.jpg)
![Login screen](docs/login.jpg)

## Install

You need Arch Linux with a normal user that can use `sudo`.

```sh
tar xf niri-arch.tar.gz
cd niri-arch
./install.sh --dry-run    # optional: shows every step, changes nothing
./install.sh
```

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

## Changing things

Use the two Studio apps, or edit files. Your own files are never overwritten and always win:

| File | For |
| --- | --- |
| `~/.config/niri/local.kdl` | Anything in niri |
| `~/.config/waybar/local.jsonc`, `local.css` | Waybar |
| `~/.config/rofi/local.rasi` | Rofi |
| `~/.config/kitty/local.conf` | kitty |

Files named `studio.*` are written by Desktop Studio, and `colors.*` by the theme switcher, so edits there are lost.
Desktop Studio asks niri to check its settings before saving, and **Undo last save** goes back up to 20 saves.

Themes: Catppuccin Mocha, Tokyo Night, Gruvbox Dark, Rosé Pine and Nord. Make your own in Desktop Studio under Colors.
From a terminal: `nr-theme set nord`, or `nr-theme set nord --login` to change the login screen too (asks for your password).
If `nr-theme` isn't found, add `~/.local/bin` to your PATH.

## SDDM Studio

It works with any installed SDDM theme, not only the included one (Ridgeline), and shows whatever settings that theme offers.
Settings go to `/etc/sddm.conf.d/zz-sddm-studio.conf`. Saving asks for an administrator password.

`sddm-studio --list` shows every setting and which file it comes from. `--set`, `--theme`, `--preset`, `--preview` and `--undo` also work without the window.

**If the login screen doesn't start:** press `Ctrl+Alt+F3`, log in, then run

```sh
sudo rm /etc/sddm.conf.d/zz-sddm-studio.conf
sudo systemctl restart sddm
```

## Troubleshooting

- **niri shows a config error:** run `niri validate`.
- **Stutter on an older GPU:** Desktop Studio, Effects, turn off blur.
- **NVIDIA uses a lot of video memory:** see https://github.com/niri-wm/niri/wiki/Nvidia

## Credits

Layout ideas came from looking at public setups, mainly saatvik333/niri-dotfiles, 0xrinful/dotfiles and uiriansan/SilentSDDM.
No code or artwork was copied from them. Palettes are by the Catppuccin, Tokyo Night, Gruvbox, Rosé Pine and Nord projects.
The wallpapers are drawn by `tools/make_wallpapers.py`. MIT license.
