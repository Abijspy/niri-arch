#!/usr/bin/env bash
# Installer for the niri-arch desktop. Run as your normal user: ./install.sh
set -Eeuo pipefail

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
URL=https://github.com/Abijspy/niri-arch
VERSION="$(awk -F'"' '/^version = /{ print $2; exit }' "$HERE/studio/Cargo.toml")"
PKGS=(); PACKAGED=0; BUILD=0
DESKTOP_ID=io.github.abijspy.DesktopStudio
PANEL_ID=io.github.abijspy.DesktopPanel
SDDM_ID=io.github.abijspy.SddmStudio
ICONS=icons/hicolor/scalable/apps
DRY=0; PACKAGES=1; SDDM=1; YES=0; ACTION=install
BROWSER=''; TERMINAL=''; FILES=''; DEFAULTS=''; WITHOUT=(); RESULT=()
# Only set by the questions. Empty means: leave it as it is.
MODE=''; BAR=''; DOCK=''; KEYBOARD=''; SWITCH_LOGIN=''

usage() {
    cat <<'EOF'
Usage: ./install.sh [options]

Without options it asks what you want, step by step, and changes nothing before you agree.

  --yes             don't ask anything: everything, or what you chose last time
                    (pacman still asks before it installs)
  --theme NAME      catppuccin-mocha, tokyo-night, gruvbox-dark, rose-pine or nord
                    (default: the theme in use, or catppuccin-mocha)
  --browser NAME    firefox, chromium, vivaldi, epiphany, falkon, qutebrowser or none
                    (default: firefox if there is no browser)
  --terminal NAME   kitty, foot, alacritty or ghostty (default: kitty)
  --files NAME      nautilus, thunar, dolphin, nemo or pcmanfm-qt (default: nautilus)
  --without GROUP   leave out a group of packages; can be repeated. The groups are in
                    packages.txt: looks, sound, network, bluetooth, laptop, tools,
                    pictures, system
  --build           build the apps here instead of using the ready-built packages
  --no-packages     only copy files, install nothing with pacman
  --no-sddm         leave the login screen alone
  --dry-run         show what would happen, change nothing
  --restore         put back the config files from before the first install, remove the
                    SDDM theme, its settings and SDDM Studio
  -h, --help        show this help
EOF
}

while (( $# )); do
    case "$1" in
        --theme) THEME="${2:-}"; shift ;;
        --browser) BROWSER="${2:-}"; DEFAULTS+=" browser"; shift ;;
        --terminal) TERMINAL="${2:-}"; DEFAULTS+=" terminal"; shift ;;
        --files) FILES="${2:-}"; DEFAULTS+=" files"; shift ;;
        --without) WITHOUT+=("${2:-}"); shift ;;
        --build) BUILD=1 ;;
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
problem() { RESULT+=("$1"); warn "$1"; }    # shown again at the end
die()  { printf '\033[1;31mError:\033[0m %s\n' "$*" >&2; exit 1; }
run()  { if (( DRY )); then printf '    [dry run] %s\n' "$*"; else "$@"; fi; }
ask()  { # question; default is yes
    (( YES || DRY )) && return 0
    local answer; read -rp "    $1 [Y/n] " answer || return 1
    [[ ! "$answer" =~ ^[Nn] ]]
}
root() { if (( EUID == 0 )); then run "$@"; else run sudo "$@"; fi; }

# shellcheck source=installer/menu.sh
source "$HERE/installer/menu.sh"
# shellcheck source=installer/questions.sh
source "$HERE/installer/questions.sh"
ASK=0; if [[ -t 0 && -t 1 ]] && (( ! YES )); then ASK=1; fi
SUDO_PID=''
leave() { menu_end; [[ -z "$SUDO_PID" ]] || kill "$SUDO_PID" 2>/dev/null || true; }
trap leave EXIT
trap 'warn "Stopped at line $LINENO of ${BASH_SOURCE[0]##*/} ($BASH_COMMAND). Your old files are in $BACKUP_ROOT. You can run the installer again."' ERR

(( EUID != 0 )) || [[ -n "${NIRI_ARCH_ALLOW_ROOT:-}" ]] || die "Run this as your normal user. It asks for sudo when it needs it."
if [[ -z "$THEME" ]]; then
    THEME=catppuccin-mocha
    now="$(cat "$STATE/theme" 2>/dev/null || true)"
    if [[ -n "$now" && ( -f "$HERE/config/niri-arch/palettes/$now.conf" || -f "$CONF/niri-arch/palettes/$now.conf" ) ]]; then THEME="$now"; fi
else
    [[ -f "$HERE/config/niri-arch/palettes/$THEME.conf" ]] || die "No such theme: $THEME"
fi

# ---------- packages ----------
read_packages
one_of() { local want="$1" x; shift; for x in "$@"; do if [[ "$x" == "$want" ]]; then return 0; fi; done; return 1; }
one_of "${TERMINAL:-kitty}" "${TERMINALS[@]}" || die "--terminal takes ${TERMINALS[*]}"
one_of "${FILES:-nautilus}" "${MANAGERS[@]}" || die "--files takes ${MANAGERS[*]}"
one_of "${BROWSER:-none}" "${BROWSERS[@]}" || die "--browser takes ${BROWSERS[*]}"
for name in "${WITHOUT[@]}"; do
    [[ -n "${GROUP_TITLE[$name]:-}" ]] || die "No such group: $name (there is: ${GROUPS_ALL[*]})"
    CHOSEN[$name]=0
done

# Ask for the password once, and keep it valid while packages install.
get_sudo() {
    (( EUID != 0 && ! DRY )) || return 0
    command -v sudo >/dev/null || die "sudo is missing. As root, run: pacman -S sudo, then allow your user to use it."
    say "Your password is needed to install packages and the login screen"
    sudo -v || die "This user can't use sudo. As root, run: usermod -aG wheel $USER, allow the wheel group with visudo, then log in again."
    ( while sleep 50; do sudo -n true 2>/dev/null || exit; done ) &
    SUDO_PID=$!
}

# WANTED: what to install. SKIPPED: what isn't possible, with the reason.
choose_packages() { # required-only?
    local name group
    WANTED=("${GROUP_PACKAGES[required]}"); SKIPPED=()
    read -ra WANTED <<<"${WANTED[0]}"
    if (( ! ${#PKGS[@]} )) && { (( BUILD )) || [[ ! -x "$HERE/prebuilt/desktop-lock" ]]; }; then
        # rustup already provides Rust, and the rust package conflicts with it
        for name in ${GROUP_PACKAGES[build]}; do
            if [[ "$name" == rust ]] && command -v cargo >/dev/null; then continue; fi
            WANTED+=("$name")
        done
    fi
    for name in "${WANTED[@]}"; do
        if ! known "$name"; then
            (( DRY )) || die "$name isn't in the package lists. Check /etc/pacman.conf and your mirrors, then try again."
        fi
    done
    if (( SDDM )); then for name in ${GROUP_PACKAGES[login]}; do add_package "$name"; done; fi
    (( ! ${1:-0} )) || return 0
    for group in "${GROUPS_ALL[@]}"; do
        (( CHOSEN[$group] )) || continue
        for name in ${GROUP_PACKAGES[$group]}; do add_package "$name"; done
    done
    for name in "$BROWSER" "$TERMINAL" "$FILES"; do
        # kitty and nautilus are always there: the settings and file dialogs need them
        case "$name" in ''|none|kitty|nautilus) ;; *) add_package "$name" ;; esac
    done
}
known() { pacman -Si "$1" &>/dev/null || pacman -Qi "$1" &>/dev/null; }
installed() { pacman -Qq "$@" &>/dev/null; }
add_package() {
    # Two packages that can't be there together would stop the whole installation
    case "$1" in
        power-profiles-daemon) if installed tlp || installed tuned || installed auto-cpufreq; then SKIPPED+=("$1 (you use another power tool)"); return; fi ;;
        pipewire-pulse) if installed pulseaudio; then SKIPPED+=("$1 (you use PulseAudio)"); return; fi ;;
    esac
    if known "$1"; then WANTED+=("$1"); else SKIPPED+=("$1 (not in the package lists)"); fi
}

install_packages() {
    command -v pacman >/dev/null || die "pacman not found. This installer is for Arch Linux (or use --no-packages)."
    local less=0 new
    while true; do
        say "Installing packages"
        if [[ -e /var/lib/pacman/db.lck ]] && (( ! DRY )); then
            warn "pacman is locked. Another program is installing something, or one was interrupted (then remove /var/lib/pacman/db.lck)."
        elif root pacman -Sy; then
            choose_packages "$less"
            for name in "${SKIPPED[@]}"; do note "Without $name"; done
            new="$(pacman -T "${WANTED[@]}" 2>/dev/null | wc -l || true)"
            note "$new of ${#WANTED[@]} packages are new. pacman shows them and asks before it starts."
            # Together with all updates: Arch does not support partial upgrades.
            if root pacman -Su --needed "${WANTED[@]}"; then return 0; fi
        fi
        (( ASK )) || die "The packages could not be installed. Nothing else was changed."
        printf '\n'; read -rsp "    Press Enter to see what you can do. " _ || true
        STEP='Packages'
        one "The packages weren't all installed" "The reason is in pacman's messages above this screen. Your config has not been touched yet." 0 \
            "Try again|for example after a lost connection" \
            "Renew Arch's keys, then try again|if it said \"invalid or corrupted package\" or \"unknown trust\"" \
            "Try with only what the desktop needs|leaves out all optional groups" \
            "Go on without packages|only if you install them yourself" \
            "Stop here" || PICK=4
        case "$PICK" in
            0) ;;
            1) root pacman -Sy --needed archlinux-keyring || true ;;
            2) less=1 ;;
            3) return 0 ;;
            4) warn "Run  sudo pacman -Syu  before you install anything else."; exit 1 ;;
        esac
    done
}

# ---------- Desktop Studio and SDDM Studio ----------
# GitHub Actions builds these as Arch packages. They are in the release archive (packages/) and on
# the releases page. Fills PKGS, or leaves it empty: then the apps are built here.
find_apps() {
    local names=(niri-arch-apps) name file dir="$BUILD_DIR/packages/$VERSION" files=()
    if (( SDDM )); then names+=(niri-arch-sddm); fi
    (( ! BUILD )) || return 0
    if [[ "$(uname -m)" != x86_64 ]]; then return 0; fi
    say "Getting the apps"
    for name in "${names[@]}"; do
        file="$HERE/packages/$name-$VERSION-1-x86_64.pkg.tar.zst"
        if [[ -f "$file" ]]; then files+=("$file"); fi
    done
    if (( ${#files[@]} == ${#names[@]} )); then PKGS=("${files[@]}"); note "Version $VERSION, from this folder"; return 0; fi
    if [[ -d "$HERE/.git" ]] && git -C "$HERE" rev-parse -q --verify "v$VERSION" &>/dev/null && ! git -C "$HERE" diff --quiet "v$VERSION" -- studio sddm-theme; then
        note "This copy is newer than the released $VERSION, so the apps are built here"; return 0
    fi
    files=()
    if (( DRY )); then
        if curl -fsIL -o /dev/null "$URL/releases/download/v$VERSION/SHA256SUMS" 2>/dev/null; then
            note "[dry run] download ${names[*]} $VERSION"; PKGS=("${names[@]}")
        else note "Version $VERSION has no ready-built packages online, so the apps would be built here"; fi
        return 0
    fi
    mkdir -p "$dir"
    if ! curl -fsSL --retry 2 -o "$dir/SHA256SUMS" "$URL/releases/download/v$VERSION/SHA256SUMS" 2>/dev/null; then
        note "Version $VERSION has no ready-built packages online, so the apps are built here"; return 0
    fi
    for name in "${names[@]}"; do
        file="$name-$VERSION-1-x86_64.pkg.tar.zst"
        note "Downloading $file"
        # The second try is for a broken file from an earlier download
        if ! right_file "$dir" "$file"; then
            curl -fL --retry 2 -# -o "$dir/$file" "$URL/releases/download/v$VERSION/$file" || true
            if ! right_file "$dir" "$file"; then rm -f "$dir/$file"; warn "$file could not be downloaded correctly, so the apps are built here"; return 0; fi
        fi
        files+=("$dir/$file")
    done
    PKGS=("${files[@]}")
}
right_file() { # folder file
    local sum
    sum="$(awk -v f="$2" '$2 == f { print $1 }' "$1/SHA256SUMS")"
    [[ -f "$1/$2" && -n "$sum" && "$(sha256sum <"$1/$2")" == "$sum  -" ]]
}
install_apps() {
    say "Installing the apps"
    # Older versions put these files there without a package. Only those may be replaced.
    if root pacman -U --needed --noconfirm --overwrite '/usr/bin/sddm-studio' --overwrite '/usr/lib/sddm-studio/*' \
        --overwrite "/usr/share/applications/$SDDM_ID.desktop" --overwrite "/usr/share/$ICONS/$SDDM_ID.svg" --overwrite '/usr/share/polkit-1/actions/org.sddmstudio.policy' \
        --overwrite '/usr/share/sddm/themes/ridgeline/*' "${PKGS[@]}"; then PACKAGED=1; BINS=/usr/bin
    else warn "The packages could not be installed, so the apps are built here"; PKGS=(); build_studio; fi
}
prebuilt_works() { [[ -x "$HERE/prebuilt/desktop-lock" && -x "$HERE/prebuilt/desktop-studio" ]] && "$HERE/prebuilt/desktop-studio" --version &>/dev/null; }

build_studio() {
    if (( ! BUILD )) && prebuilt_works; then
        BINS="$HERE/prebuilt"
        return
    fi
    # The ready-built ones may not fit an older or different system
    # shellcheck disable=SC2086
    if ! command -v cargo >/dev/null && (( PACKAGES )); then root pacman -S --needed ${GROUP_PACKAGES[build]}; fi
    say "Building the apps (a few minutes the first time)"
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
    run rm -f "$HOME/.local/bin/desktop-studio" "$HOME/.local/bin/desktop-panel" "$HOME/.local/bin/desktop-dock" "$HOME/.local/bin/desktop-lock" "$HOME/.local/share/applications/desktop-studio.desktop"
    if (( PACKAGED )); then
        # The shortcuts, the bar and older settings of yours look in ~/.local/bin
        for f in desktop-studio desktop-panel desktop-dock desktop-lock; do run ln -sf "/usr/bin/$f" "$HOME/.local/bin/$f"; done
        run rm -f "$HOME/.local/share/applications/$PANEL_ID.desktop" "$HOME/.local/share/applications/$DESKTOP_ID.desktop" "$HOME/.local/share/$ICONS/$DESKTOP_ID.svg"
    else
        run install -m755 "$BINS/desktop-studio" "$HOME/.local/bin/desktop-studio"
        run install -m755 "$BINS/desktop-panel" "$HOME/.local/bin/desktop-panel"
        run install -m755 "$BINS/desktop-dock" "$HOME/.local/bin/desktop-dock"
        run install -m755 "$BINS/desktop-lock" "$HOME/.local/bin/desktop-lock"
        run install -Dm644 "$HERE/studio/data/icons/$DESKTOP_ID.svg" -t "$HOME/.local/share/$ICONS"
        if (( DRY )); then note "[dry run] add Desktop Studio and the calendar to the app menu"; else
            sed "s|^Exec=[^ ]*|Exec=\"$HOME/.local/bin/desktop-panel\"|" "$HERE/studio/data/$PANEL_ID.desktop" >"$HOME/.local/share/applications/$PANEL_ID.desktop"
            sed "s|^Exec=.*|Exec=\"$HOME/.local/bin/desktop-studio\"|" "$HERE/studio/data/$DESKTOP_ID.desktop" >"$HOME/.local/share/applications/$DESKTOP_ID.desktop"
        fi
    fi
    for f in nr-theme nr-wallpaper; do run ln -sf "$CONF/niri-arch/bin/$f" "$HOME/.local/bin/$f"; done
    if [[ -f "$STATE/theme" && -e "$STATE/wallpaper" && "$(cat "$STATE/theme")" == "$THEME" ]]; then
        run "$CONF/niri-arch/bin/nr-theme" set "$THEME" --keep-wallpaper || problem "The colors could not be set. Try: nr-theme set $THEME"
    else
        run "$CONF/niri-arch/bin/nr-theme" set "$THEME" || problem "The colors could not be set. Try: nr-theme set $THEME"
    fi
    run "$HOME/.local/bin/desktop-studio" --apply || problem "Your settings could not be applied. Open Desktop Studio to see why."
    if command -v gsettings >/dev/null && [[ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ]]; then
        # Only the first time: later these are your choices
        if [[ "$(gsettings get org.gnome.desktop.interface icon-theme 2>/dev/null)" == "'Adwaita'" ]]; then
            run gsettings set org.gnome.desktop.interface color-scheme prefer-dark || true
            run gsettings set org.gnome.desktop.interface icon-theme Papirus-Dark || true
        fi
        run gsettings set org.gnome.desktop.interface font-name 'Inter 11' || true
    fi
}

# ---------- login screen ----------
copy_sddm() {   # without the package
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
    root install -Dm644 "$HERE/studio/data/icons/$SDDM_ID.svg" -t "/usr/share/$ICONS"
    root install -m644 "$HERE/studio/data/org.sddmstudio.policy" /usr/share/polkit-1/actions/
}

install_sddm() {
    say "Installing the SDDM theme and SDDM Studio"
    root mkdir -p /etc/sddm.conf.d
    if (( ! PACKAGED )); then copy_sddm; fi
    local LOGIN_COLORS="$THEME"
    [[ -f "$HERE/sddm-theme/presets/$THEME.conf" ]] || LOGIN_COLORS=catppuccin-mocha

    # The first install selects the theme. Later runs leave your choice alone.
    if [[ ! -f /etc/sddm.conf.d/zz-sddm-studio.conf ]]; then
        root sddm-studio --theme ridgeline || problem "The login theme could not be chosen. Do it in SDDM Studio."
        root sddm-studio --preset "$LOGIN_COLORS" || warn "The colors of the login screen could not be set"
    fi
    if [[ -f /etc/sddm.conf ]] && grep -Eq '^[[:space:]]*Current[[:space:]]*=' /etc/sddm.conf; then
        warn "/etc/sddm.conf also picks a theme, and it wins. Open SDDM Studio, then Login, and choose \"Manage them here\"."
    fi
    [[ -d /run/systemd/system && "$SWITCH_LOGIN" != no ]] || return 0
    local current
    current="$(basename "$(readlink -f /etc/systemd/system/display-manager.service 2>/dev/null || true)")"
    if [[ -z "$current" || "$current" == display-manager.service ]]; then
        if [[ "$SWITCH_LOGIN" == yes ]] || ask "Start SDDM automatically at boot?"; then root systemctl enable sddm.service || problem "SDDM doesn't start at boot yet. Run: sudo systemctl enable sddm"; fi
    elif [[ "$current" != sddm.service ]]; then
        if [[ "$SWITCH_LOGIN" == yes ]] || ask "Your login screen is now $current. Switch to SDDM?"; then
            root systemctl disable "$current" || true
            root systemctl enable sddm.service || problem "SDDM doesn't start at boot yet. Run: sudo systemctl enable sddm"
        fi
    fi
}

services() {
    [[ -d /run/systemd/system ]] || return 0
    say "Turning on services"
    if (( CHOSEN[network] )) && systemctl cat NetworkManager.service &>/dev/null; then
        if systemctl is-enabled systemd-networkd.service iwd.service dhcpcd.service connman.service 2>/dev/null | grep -qx enabled; then
            warn "Another network service is already on, so NetworkManager stays off. The Waybar network menu needs it."
        else
            root systemctl enable --now NetworkManager.service || problem "NetworkManager could not be started"
        fi
    fi
    if (( CHOSEN[bluetooth] )) && systemctl cat bluetooth.service &>/dev/null; then root systemctl enable --now bluetooth.service || problem "Bluetooth could not be started"; fi
}

restore() {
    local first d f
    first="$(find "$BACKUP_ROOT" -mindepth 1 -maxdepth 1 -type d 2>/dev/null | sort | head -n1)"
    [[ -n "$first" ]] || die "No backup found in $BACKUP_ROOT"
    say "Restoring $first"
    ask "This replaces your current niri, Waybar, Rofi, mako, kitty, swaylock and swayidle config. Go on?" || exit 0
    backup
    for d in "${DIRS[@]}"; do
        run rm -rf -- "${CONF:?}/$d"
        if [[ -e "$first/$d" || -L "$first/$d" ]]; then run cp -a "$first/$d" "$CONF/"; note "$d"; fi
    done
    for d in niri-arch-apps niri-arch-sddm; do
        if [[ "$d" == niri-arch-sddm ]] && (( ! SDDM )); then continue; fi
        if command -v pacman >/dev/null && installed "$d"; then root pacman -R --noconfirm "$d" || warn "$d could not be removed"; fi
    done
    run rm -f "$HOME/.local/bin/nr-theme" "$HOME/.local/bin/nr-wallpaper" "$HOME/.local/bin/desktop-studio" "$HOME/.local/bin/desktop-panel" "$HOME/.local/bin/desktop-dock" "$HOME/.local/bin/desktop-lock" \
        "$HOME/.local/share/applications/$PANEL_ID.desktop" "$HOME/.local/share/applications/$DESKTOP_ID.desktop" "$HOME/.local/share/$ICONS/$DESKTOP_ID.svg"
    f="$CONF/autostart/blueman.desktop"
    if [[ -f "$f" ]] && grep -q '^X-NiriArch=true' "$f"; then run rm -f "$f"; fi
    if (( SDDM )); then
        say "Removing the SDDM theme and SDDM Studio"
        root rm -rf /usr/share/sddm/themes/ridgeline /usr/lib/sddm-studio
        root rm -f /etc/sddm.conf.d/zz-sddm-studio.conf /usr/bin/sddm-studio "/usr/share/applications/$SDDM_ID.desktop" "/usr/share/$ICONS/$SDDM_ID.svg" \
            /usr/share/polkit-1/actions/org.sddmstudio.policy
    fi
    say "Done. Installed packages and enabled services were left as they are."
}

# ---------- what was chosen in the questions ----------
choices() {
    local studio="$HOME/.local/bin/desktop-studio" change
    if [[ -n "$MODE" ]]; then run "$CONF/niri-arch/bin/nr-theme" mode "$MODE" || warn "Light or dark mode could not be set"; fi
    # Without a layout of its own, niri follows the system
    if [[ "$KEYBOARD" == "$(current_keyboard)" && -z "$(setting layouts "")" ]]; then KEYBOARD=''; fi
    for change in ${BAR:+"bar_style=$BAR"} ${DOCK:+"dock=$DOCK"} ${KEYBOARD:+"layouts=$KEYBOARD"}; do
        run "$studio" --set "$change" || warn "Not set: $change"
    done
    one_bluetooth_icon
    default_apps
}

# The bar already has a Bluetooth icon. Blueman's helper would add a second one at every login, and
# starts by itself when its window opens. Desktop Studio > Startup turns it on again: that writes
# this file too, so the choice stays.
one_bluetooth_icon() {
    local from=/etc/xdg/autostart/blueman.desktop to="$CONF/autostart/blueman.desktop"
    [[ -f "$from" && ! -e "$to" ]] || return 0
    if (( DRY )); then echo "    [dry run] don't start Blueman's own icon at login"; return 0; fi
    mkdir -p "$CONF/autostart"
    sed 's/^\[Desktop Entry\]$/&\nHidden=true\nX-NiriArch=true/' "$from" >"$to"
}

# The desktop file of a package's app, if it is installed
desktop_file() {
    local name list=()
    case "$1" in
        kitty|firefox|chromium|thunar|nemo|pcmanfm-qt) list=("$1.desktop") ;;
        foot) list=(org.codeberg.dnkl.foot.desktop foot.desktop) ;;
        alacritty) list=(Alacritty.desktop) ;;
        ghostty) list=(com.mitchellh.ghostty.desktop) ;;
        nautilus) list=(org.gnome.Nautilus.desktop) ;;
        dolphin) list=(org.kde.dolphin.desktop) ;;
        vivaldi) list=(vivaldi-stable.desktop vivaldi.desktop) ;;
        epiphany) list=(org.gnome.Epiphany.desktop) ;;
        falkon) list=(org.kde.falkon.desktop) ;;
        qutebrowser) list=(org.qutebrowser.qutebrowser.desktop) ;;
    esac
    for name in "${list[@]}"; do if [[ -f "/usr/share/applications/$name" ]]; then echo "$name"; return 0; fi; done
}
# Only right after the questions or an option: later, Desktop Studio > Default apps decides.
default_apps() {
    [[ -n "$DEFAULTS" ]] || return 0
    say "Setting your default apps"
    local what app file terms="$CONF/xdg-terminals.list" kind kinds
    for what in terminal files browser; do
        [[ " $DEFAULTS " == *" $what "* ]] || continue
        case "$what" in
            terminal) app="${TERMINAL:-kitty}"; kinds=() ;;
            files) app="${FILES:-nautilus}"; kinds=(inode/directory) ;;
            browser) app="${BROWSER:-none}"; kinds=(x-scheme-handler/http x-scheme-handler/https text/html application/xhtml+xml) ;;
        esac
        [[ "$app" != none ]] || continue
        if (( DRY )); then echo "    [dry run] make $app the default for: $what"; continue; fi
        file="$(desktop_file "$app")"
        if [[ -z "$file" ]]; then problem "$app isn't installed, so it isn't the default for: $what"; continue; fi
        if [[ "$what" == terminal ]]; then
            # The first line wins. Others that were there stay behind it.
            { echo "$file"; if [[ -f "$terms" ]]; then grep -vxF "$file" "$terms" || true; fi; } >"$terms.new"
            mv -f "$terms.new" "$terms"
            terminal_colors "$app"
        fi
        for kind in "${kinds[@]}"; do xdg-mime default "$file" "$kind" || problem "$app could not be made the default for: $what"; done
        note "${what^}: $app"
    done
}
# kitty is part of the desktop. The others get a small config that follows the theme, if they have none.
terminal_colors() {
    local file text
    case "$1" in
        foot) file="$CONF/foot/foot.ini"; text="include=$STATE/colors/foot.ini

[main]
font=JetBrainsMono Nerd Font:size=11
pad=12x12" ;;
        alacritty) file="$CONF/alacritty/alacritty.toml"; text="[general]
import = [\"$STATE/colors/alacritty.toml\"]

[font]
size = 11
normal = { family = \"JetBrainsMono Nerd Font\" }

[window]
padding = { x = 12, y = 12 }" ;;
        ghostty) file="$CONF/ghostty/config"; text="config-file = $STATE/colors/ghostty
font-family = JetBrainsMono Nerd Font
font-size = 11
window-padding-x = 12
window-padding-y = 12" ;;
        *) return 0 ;;
    esac
    if [[ -e "$file" ]]; then
        if ! grep -qF "$STATE/colors/" "$file"; then note "You have a config for $1, so it keeps its own colors. The matching ones are in ${STATE/#$HOME/\~}/colors/."; fi
        return 0
    fi
    mkdir -p "$(dirname "$file")"
    printf '# Made by the niri-arch installer. Change it as you like.\n%s\n' "$text" >"$file"
}

# Is everything there that the desktop can't do without?
check() {
    say "Checking"
    local name missing=() version
    for name in niri waybar rofi mako kitty swaylock swayidle awww jq magick notify-send wl-copy; do
        command -v "$name" >/dev/null || missing+=("$name")
    done
    if (( ${#missing[@]} )); then
        RESULT+=("Missing: ${missing[*]}")
        warn "Missing programs: ${missing[*]}. Run ./install.sh again to install them."
    fi
    if command -v niri >/dev/null; then
        version="$(niri --version 2>/dev/null | grep -oE '[0-9]+\.[0-9]+' | head -n1 || true)"
        if [[ -n "$version" && "$(printf '%s\n26.04\n' "$version" | sort -V | head -n1)" != 26.04 ]]; then
            RESULT+=("niri $version is too old: 26.04 or newer is needed")
            warn "niri $version is too old. Update with: sudo pacman -Syu"
        fi
        if (( ! DRY )); then
            if niri validate -c "$CONF/niri/config.kdl" &>/dev/null; then note "niri accepts the config"
            else RESULT+=("niri reports a problem in the config. Run: niri validate"); warn "niri reports a problem. Run: niri validate"; fi
        fi
    fi
    (( ${#RESULT[@]} )) || note "Everything is in place"
}

finish() {
    local text="Mod is the Super (Windows) key.\n\nMod+Space   apps\nMod+Return  terminal\nMod+S       all settings\nMod+Shift+/ all shortcuts" name first="Restart now"
    if (( DRY )); then say "That was a dry run. Nothing was changed."; return 0; fi
    say "Done"
    note "Restart, then choose Niri on the login screen."
    note "Mod+Space opens apps, Mod+Return a terminal, Mod+S settings, Mod+Shift+/ lists all shortcuts."
    note "Your old config is in $BACKUP"
    if [[ -d /sys/module/nvidia ]]; then
        note "NVIDIA card found. If niri uses a lot of video memory, see https://github.com/niri-wm/niri/wiki/Nvidia"
    fi
    (( ASK )) || return 0
    printf '\n'; read -rsp "    Press Enter to finish. " _ || true
    for name in "${RESULT[@]}"; do text+="\n\nTo fix: $name"; done
    STEP='Finished'
    local at=1; if (( ${#RESULT[@]} == 0 )); then at=0; fi
    if one "niri-arch is installed" "$text" "$at" "$first|then choose Niri on the login screen" "Later"; then
        if [[ "$PICK" == 0 ]]; then systemctl reboot; fi
    fi
    printf '\n'
}

if [[ "$ACTION" == restore ]]; then restore; exit 0; fi
if (( ASK )); then questions; if [[ "$ACTION" == restore ]]; then restore; exit 0; fi
elif (( ! YES && ! DRY )); then die "This isn't a terminal, so nothing can be asked. Use --yes, or --help for more."
else last_time; fi
if (( PACKAGES || SDDM )); then get_sudo; fi
if (( PACKAGES )); then find_apps; install_packages; fi
if (( ${#PKGS[@]} )); then install_apps; else build_studio; fi
backup
copy_config
choices
if (( SDDM )); then install_sddm; fi
if (( PACKAGES )); then services; fi
remember
check
finish
