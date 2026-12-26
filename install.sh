#!/usr/bin/env bash
# Installer for the niri-arch desktop. Run as your normal user: ./install.sh
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CONF="${XDG_CONFIG_HOME:-$HOME/.config}"
STATE="${XDG_STATE_HOME:-$HOME/.local/state}/niri-arch"
BACKUP_ROOT="$HOME/.local/share/niri-arch-backups"
DIRS=(niri waybar rofi mako kitty swaylock swayidle niri-arch)
# personal files that survive a reinstall
KEEP=(niri/local.kdl waybar/local.jsonc waybar/local.css rofi/local.rasi kitty/local.conf niri-arch/studio.json niri-arch/clock.json)
THEME=""
BUILD_DIR="${XDG_CACHE_HOME:-$HOME/.cache}/niri-arch-build"
BINS=""
DESKTOP_ID=io.github.abijspy.DesktopStudio
PANEL_ID=io.github.abijspy.DesktopPanel
SDDM_ID=io.github.abijspy.SddmStudio
DRY=0; PACKAGES=1; SDDM=1; YES=0; ACTION=install

usage() {
    cat <<'EOF'
Usage: ./install.sh [options]

  --theme NAME      catppuccin-mocha, tokyo-night, gruvbox-dark, rose-pine or nord
                    (default: the theme in use, or catppuccin-mocha)
  --no-packages     only copy files, install nothing with pacman
  --no-sddm         leave the login screen alone
  --yes             don't ask questions (pacman still asks before it installs)
  --dry-run         show what would happen, change nothing
  --restore         put back the config files from before the first install, remove the
                    SDDM theme, its settings and SDDM Studio
  -h, --help        show this help
EOF
}

while (( $# )); do
    case "$1" in
        --theme) THEME="${2:-}"; shift ;;
        --no-packages) PACKAGES=0 ;;
        --no-sddm) SDDM=0 ;;
        --yes) YES=1 ;;
        --dry-run) DRY=1 ;;
        --restore) ACTION=restore ;;
        -h|--help) usage; exit 0 ;;
        *) echo "Unknown option: $1" >&2; usage >&2; exit 1 ;;
    esac
    shift
done

say()  { printf '\n\033[1;35m==>\033[0m \033[1m%s\033[0m\n' "$*"; }
note() { printf '    %s\n' "$*"; }
warn() { printf '\033[1;33m    Warning:\033[0m %s\n' "$*" >&2; }
die()  { printf '\033[1;31mError:\033[0m %s\n' "$*" >&2; exit 1; }
run()  { if (( DRY )); then printf '    [dry run] %s\n' "$*"; else "$@"; fi; }
ask()  { # question; default is yes
    (( YES || DRY )) && return 0
    local answer; read -rp "    $1 [Y/n] " answer || return 1
    [[ ! "$answer" =~ ^[Nn] ]]
}
root() { if (( EUID == 0 )); then run "$@"; else run sudo "$@"; fi; }

trap 'warn "Stopped at line $LINENO. Your old files are in $BACKUP_ROOT"' ERR

(( EUID != 0 )) || [[ -n "${NIRI_ARCH_ALLOW_ROOT:-}" ]] || die "Run this as your normal user. It asks for sudo when it needs it."
if [[ -z "$THEME" ]]; then
    THEME=catppuccin-mocha
    now="$(cat "$STATE/theme" 2>/dev/null || true)"
    if [[ -n "$now" && ( -f "$HERE/config/niri-arch/palettes/$now.conf" || -f "$CONF/niri-arch/palettes/$now.conf" ) ]]; then THEME="$now"; fi
else
    [[ -f "$HERE/config/niri-arch/palettes/$THEME.conf" ]] || die "No such theme: $THEME"
fi

# ---------- packages ----------
install_packages() {
    command -v pacman >/dev/null || die "pacman not found. This installer is for Arch Linux (or use --no-packages)."
    say "Installing packages"
    local section='' name required=() extra=() build=() wanted=() missing=()
    while read -r name; do
        case "$name" in
            ''|'#'*) ;;
            '['*) section="$name" ;;
            *) case "$section" in
                   '[required]') required+=("$name") ;;
                   '[build]') build+=("$name") ;;
                   *) extra+=("$name") ;;
               esac ;;
        esac
    done <"$HERE/packages.txt"
    # rustup already provides Rust, and the rust package conflicts with it
    if [[ ! -x "$HERE/prebuilt/desktop-dock" ]]; then
        for name in "${build[@]}"; do
            if [[ "$name" == rust ]] && command -v cargo >/dev/null; then continue; fi
            required+=("$name")
        done
    fi
    # Refresh and upgrade together: Arch does not support partial upgrades.
    root pacman -Syu
    for name in "${required[@]}"; do
        if pacman -Si "$name" &>/dev/null || pacman -Qi "$name" &>/dev/null; then wanted+=("$name"); else missing+=("$name"); fi
    done
    (( ${#missing[@]} == 0 || DRY )) || die "Not found in the repositories: ${missing[*]}"
    for name in "${extra[@]}"; do
        # It conflicts with other power tools, which would stop the whole installation
        if [[ "$name" == power-profiles-daemon ]] && pacman -Qq 2>/dev/null | grep -qxE 'tlp|tuned|tuned-ppd|auto-cpufreq'; then
            note "Skipping $name: you use another power tool"; continue
        fi
        if pacman -Si "$name" &>/dev/null || pacman -Qi "$name" &>/dev/null; then wanted+=("$name"); else warn "Skipping $name: not in the repositories"; fi
    done
    root pacman -S --needed "${wanted[@]}"
}

# ---------- Desktop Studio and SDDM Studio ----------
prebuilt_works() { [[ -x "$HERE/prebuilt/desktop-dock" && -x "$HERE/prebuilt/desktop-studio" ]] && "$HERE/prebuilt/desktop-studio" --version &>/dev/null; }

build_studio() {
    if prebuilt_works; then
        BINS="$HERE/prebuilt"
        return
    fi
    say "Building Desktop Studio and SDDM Studio (a few minutes the first time)"
    command -v cargo >/dev/null || (( DRY )) || die "Rust is missing. Install it with: sudo pacman -S rust"
    run cargo build --release --locked --manifest-path "$HERE/studio/Cargo.toml" --target-dir "$BUILD_DIR"
    BINS="$BUILD_DIR/release"
}

# ---------- user files ----------
backup() {
    BACKUP="$BACKUP_ROOT/$(date +%Y%m%d-%H%M%S)"
    say "Backing up your current config to $BACKUP"
    run mkdir -p "$BACKUP"
    local d
    for d in "${DIRS[@]}"; do
        if [[ -e "$CONF/$d" || -L "$CONF/$d" ]]; then
            run cp -a "$CONF/$d" "$BACKUP/"
            note "$d"
        fi
    done
}

copy_config() {
    say "Installing config files"
    local d f saved
    saved="$(mktemp -d)"
    for f in "${KEEP[@]}"; do
        if [[ -f "$CONF/$f" ]]; then mkdir -p "$saved/$(dirname "$f")"; cp "$CONF/$f" "$saved/$f"; note "Keeping your $f"; fi
    done
    for f in "$CONF"/niri-arch/palettes/my-*.conf; do      # themes made in Desktop Studio
        if [[ -f "$f" ]]; then mkdir -p "$saved/niri-arch/palettes"; cp "$f" "$saved/niri-arch/palettes/"; fi
    done
    for f in "$CONF"/waybar/styles/my-*.css; do            # your own bar styles
        if [[ -f "$f" ]]; then mkdir -p "$saved/waybar/styles"; cp "$f" "$saved/waybar/styles/"; fi
    done
    for d in "${DIRS[@]}"; do
        # Only replaces a folder after backup() has copied it.
        run rm -rf -- "${CONF:?}/$d"
        run mkdir -p "$CONF/$d"
        if [[ -d "$HERE/config/$d" ]]; then run cp -r "$HERE/config/$d/." "$CONF/$d/"; fi
    done
    run mkdir -p "$CONF/niri-arch/wallpapers" "$STATE" "$HOME/Pictures/Screenshots" "$HOME/Pictures/Wallpapers"
    run cp -r "$HERE/wallpapers/." "$CONF/niri-arch/wallpapers/"
    run chmod +x "$CONF"/niri-arch/bin/nr-*
    (( DRY )) || cp -r "$saved/." "$CONF/"
    rm -rf "$saved"
    run mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications"
    run rm -f "$HOME/.local/bin/desktop-studio" "$HOME/.local/bin/desktop-panel" "$HOME/.local/bin/desktop-dock" "$HOME/.local/share/applications/desktop-studio.desktop"
    run install -m755 "$BINS/desktop-studio" "$HOME/.local/bin/desktop-studio"
    run install -m755 "$BINS/desktop-panel" "$HOME/.local/bin/desktop-panel"
    run install -m755 "$BINS/desktop-dock" "$HOME/.local/bin/desktop-dock"
    if (( DRY )); then note "[dry run] add Desktop Studio and the calendar to the app menu"; else
        sed "s|^Exec=[^ ]*|Exec=\"$HOME/.local/bin/desktop-panel\"|" "$HERE/studio/data/$PANEL_ID.desktop" >"$HOME/.local/share/applications/$PANEL_ID.desktop"
        sed "s|^Exec=.*|Exec=\"$HOME/.local/bin/desktop-studio\"|" "$HERE/studio/data/$DESKTOP_ID.desktop" >"$HOME/.local/share/applications/$DESKTOP_ID.desktop"
    fi
    for f in nr-theme nr-wallpaper; do run ln -sf "$CONF/niri-arch/bin/$f" "$HOME/.local/bin/$f"; done
    if [[ -f "$STATE/theme" && -e "$STATE/wallpaper" && "$(cat "$STATE/theme")" == "$THEME" ]]; then
        run "$CONF/niri-arch/bin/nr-theme" set "$THEME" --keep-wallpaper
    else
        run "$CONF/niri-arch/bin/nr-theme" set "$THEME"
    fi
    run "$HOME/.local/bin/desktop-studio" --apply || warn "Your Desktop Studio settings could not be applied"
    if command -v gsettings >/dev/null && [[ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ]]; then
        # Only the first time: later these are your choices
        if [[ "$(gsettings get org.gnome.desktop.interface icon-theme 2>/dev/null)" == "'Adwaita'" ]]; then
            run gsettings set org.gnome.desktop.interface color-scheme prefer-dark || true
            run gsettings set org.gnome.desktop.interface icon-theme Papirus-Dark || true
        fi
        run gsettings set org.gnome.desktop.interface font-name 'Inter 11' || true
    fi
    if command -v niri >/dev/null && ! (( DRY )); then
        if niri validate -c "$CONF/niri/config.kdl" >/dev/null 2>&1; then note "niri accepts the config"; else warn "niri reports a problem. Run: niri validate"; fi
    fi
}

# ---------- login screen ----------
install_sddm() {
    say "Installing the SDDM theme and SDDM Studio"
    root rm -rf /usr/share/sddm/themes/ridgeline.new
    root mkdir -p /usr/share/sddm/themes /usr/share/applications /usr/share/polkit-1/actions /etc/sddm.conf.d
    root cp -r "$HERE/sddm-theme" /usr/share/sddm/themes/ridgeline.new
    # Keep what you changed in SDDM Studio
    if [[ -d /usr/share/sddm/themes/ridgeline ]]; then
        if [[ -f /usr/share/sddm/themes/ridgeline/theme.conf.user ]]; then
            root cp /usr/share/sddm/themes/ridgeline/theme.conf.user /usr/share/sddm/themes/ridgeline.new/
        fi
        local f
        for f in /usr/share/sddm/themes/ridgeline/backgrounds/studio-*; do
            [[ ! -f "$f" ]] || root cp "$f" /usr/share/sddm/themes/ridgeline.new/backgrounds/
        done
        root rm -rf /usr/share/sddm/themes/ridgeline
    fi
    root mv /usr/share/sddm/themes/ridgeline.new /usr/share/sddm/themes/ridgeline
    root chown -R root:root /usr/share/sddm/themes/ridgeline
    root chmod -R u=rwX,go=rX /usr/share/sddm/themes/ridgeline
    root rm -rf /usr/lib/sddm-studio /usr/share/applications/sddm-studio.desktop /usr/bin/sddm-studio
    root install -Dm755 "$BINS/sddm-studio" /usr/bin/sddm-studio
    root install -Dm755 "$BINS/sddm-studio-helper" /usr/lib/sddm-studio/helper
    root install -m644 "$HERE/studio/data/$SDDM_ID.desktop" /usr/share/applications/
    root install -m644 "$HERE/studio/data/org.sddmstudio.policy" /usr/share/polkit-1/actions/
    local LOGIN_COLORS="$THEME"
    [[ -f "$HERE/sddm-theme/presets/$THEME.conf" ]] || LOGIN_COLORS=catppuccin-mocha

    # The first install selects the theme. Later runs leave your choice alone.
    if [[ ! -f /etc/sddm.conf.d/zz-sddm-studio.conf ]]; then
        root sddm-studio --theme ridgeline
        root sddm-studio --preset "$LOGIN_COLORS"
    fi
    if [[ -f /etc/sddm.conf ]] && grep -Eq '^[[:space:]]*Current[[:space:]]*=' /etc/sddm.conf; then
        warn "/etc/sddm.conf also picks a theme, and it wins. Open SDDM Studio, then Login, and choose \"Manage them here\"."
    fi
    [[ -d /run/systemd/system ]] || return 0
    local current
    current="$(basename "$(readlink -f /etc/systemd/system/display-manager.service 2>/dev/null || true)")"
    if [[ -z "$current" || "$current" == display-manager.service ]]; then
        if ask "Start SDDM automatically at boot?"; then root systemctl enable sddm.service || warn "SDDM could not be enabled"; fi
    elif [[ "$current" != sddm.service ]]; then
        if ask "Your login screen is now $current. Switch to SDDM?"; then
            root systemctl disable "$current"
            root systemctl enable sddm.service
        fi
    fi
}

services() {
    [[ -d /run/systemd/system ]] || return 0
    say "Turning on services"
    if systemctl cat NetworkManager.service &>/dev/null; then
        if systemctl is-enabled systemd-networkd.service iwd.service dhcpcd.service connman.service 2>/dev/null | grep -qx enabled; then
            warn "Another network service is already on, so NetworkManager stays off. The Waybar network menu needs it."
        else
            root systemctl enable --now NetworkManager.service
        fi
    fi
    if systemctl cat bluetooth.service &>/dev/null; then root systemctl enable --now bluetooth.service; fi
}

restore() {
    local first d
    first="$(find "$BACKUP_ROOT" -mindepth 1 -maxdepth 1 -type d 2>/dev/null | sort | head -n1)"
    [[ -n "$first" ]] || die "No backup found in $BACKUP_ROOT"
    say "Restoring $first"
    ask "This replaces your current niri, Waybar, Rofi, mako, kitty, swaylock and swayidle config. Go on?" || exit 0
    backup
    for d in "${DIRS[@]}"; do
        run rm -rf -- "${CONF:?}/$d"
        if [[ -e "$first/$d" || -L "$first/$d" ]]; then run cp -a "$first/$d" "$CONF/"; note "$d"; fi
    done
    run rm -f "$HOME/.local/bin/nr-theme" "$HOME/.local/bin/nr-wallpaper" "$HOME/.local/bin/desktop-studio" "$HOME/.local/bin/desktop-panel" "$HOME/.local/bin/desktop-dock" \
        "$HOME/.local/share/applications/$PANEL_ID.desktop" "$HOME/.local/share/applications/$DESKTOP_ID.desktop"
    if (( SDDM )); then
        say "Removing the SDDM theme and SDDM Studio"
        root rm -rf /usr/share/sddm/themes/ridgeline /usr/lib/sddm-studio
        root rm -f /etc/sddm.conf.d/zz-sddm-studio.conf /usr/bin/sddm-studio "/usr/share/applications/$SDDM_ID.desktop" \
            /usr/share/polkit-1/actions/org.sddmstudio.policy
    fi
    say "Done. Installed packages and enabled services were left as they are."
}

if [[ "$ACTION" == restore ]]; then restore; exit 0; fi
if (( PACKAGES )); then install_packages; fi
build_studio
backup
copy_config
if (( SDDM )); then install_sddm; fi
if (( PACKAGES )); then services; fi

say "Done"
note "Restart, then choose Niri on the login screen."
note "Mod+Space opens apps, Mod+Return a terminal, Mod+S settings, Mod+Shift+/ lists all shortcuts."
note "Monitors and keyboard layout go in $CONF/niri/local.kdl"
if [[ -d /sys/module/nvidia ]]; then
    note "NVIDIA card found. If niri uses a lot of video memory, see https://github.com/niri-wm/niri/wiki/Nvidia"
fi
