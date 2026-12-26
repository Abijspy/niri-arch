# shellcheck shell=bash disable=SC2034
# What the installer asks, and what it remembers for the next time.

declare -A GROUP_TITLE=() GROUP_PACKAGES=() CHOSEN=()
GROUPS_ALL=()
SAVED="$STATE/install.conf"
THEMES=(catppuccin-mocha tokyo-night gruvbox-dark rose-pine nord)
TERMINALS=(kitty foot alacritty ghostty)
TERMINAL_NAMES=("kitty|fits best: its settings are in Desktop Studio" "foot|small and quick" "Alacritty|fast and plain" "Ghostty|fast, with many features")
MANAGERS=(nautilus thunar dolphin nemo pcmanfm-qt)
MANAGER_NAMES=("Files (Nautilus)|from GNOME" "Thunar|light, from Xfce" "Dolphin|many features, from KDE" "Nemo|from Cinnamon" "PCManFM-Qt|very light, from LXQt")
BROWSERS=(firefox chromium vivaldi epiphany falkon qutebrowser none)
BROWSER_NAMES=("Firefox" "Chromium" "Vivaldi|many features" "GNOME Web|simple" "Falkon|light, from KDE" "qutebrowser|for the keyboard" "None|I have one, or install it myself")
BARS=(bar islands bubbles outline blocks glass underline clear)
BAR_NAMES=("One bar" "Islands|three separate pieces" "Bubbles|every module in a round pill" "Outline|thin accent frames" "Color blocks|every module in its own color" "Glass|see-through with a tint" "Underline|plain, with lines" "Clear|only text")

read_packages() {
    local row group=''
    while read -r row; do
        case "$row" in
            ''|'#'*) ;;
            '['*)
                group="${row#[}"; group="${group%%]*}"
                GROUP_PACKAGES[$group]=''
                case "$group" in required|build|login) ;; *) GROUPS_ALL+=("$group"); GROUP_TITLE[$group]="${row#*] }"; CHOSEN[$group]=1 ;; esac ;;
            *) GROUP_PACKAGES[$group]+="$row " ;;
        esac
    done <"$HERE/packages.txt"
}

# ---------- remembering ----------
remember() {
    (( ! DRY )) || return 0
    local group
    {
        echo "# What you chose in the installer, for the next update"
        echo "packages=$PACKAGES"
        echo "login=$SDDM"
        echo "browser=$BROWSER"
        echo "terminal=$TERMINAL"
        echo "files=$FILES"
        for group in "${GROUPS_ALL[@]}"; do echo "group.$group=${CHOSEN[$group]}"; done
    } >"$SAVED"
}
# Options on the command line win over what was chosen last time.
last_time() {
    local key value
    if [[ -f "$SAVED" ]]; then
        while IFS='=' read -r key value; do
            case "$key=$value" in
                packages=0) PACKAGES=0 ;;
                login=0) SDDM=0 ;;
                browser=*) if [[ -z "$BROWSER" ]] && one_of "$value" "${BROWSERS[@]}"; then BROWSER="$value"; fi ;;
                terminal=*) if [[ -z "$TERMINAL" ]] && one_of "$value" "${TERMINALS[@]}"; then TERMINAL="$value"; fi ;;
                files=*) if [[ -z "$FILES" ]] && one_of "$value" "${MANAGERS[@]}"; then FILES="$value"; fi ;;
                group.*=0) if [[ -n "${GROUP_TITLE[${key#group.}]:-}" ]]; then CHOSEN[${key#group.}]=0; fi ;;
            esac
        done <"$SAVED"
    fi
    if [[ -z "$BROWSER" ]]; then BROWSER="$(usual_browser)"; fi
}
usual_browser() {
    local name
    for name in firefox chromium google-chrome-stable brave librewolf zen-browser vivaldi-stable epiphany falkon qutebrowser; do
        if command -v "$name" >/dev/null; then echo none; return; fi
    done
    echo firefox
}

# A setting of an installed desktop
setting() { # key default
    local value=''
    if [[ -f "$CONF/niri-arch/studio.json" ]] && command -v jq >/dev/null; then value="$(jq -r --arg k "$1" '.values[$k] // empty' "$CONF/niri-arch/studio.json" 2>/dev/null || true)"; fi
    echo "${value:-$2}"
}
# ---------- facts ----------
current_login() {
    local name; name="$(basename "$(readlink -f /etc/systemd/system/display-manager.service 2>/dev/null || true)")"
    case "$name" in ''|display-manager.service) echo none ;; *) echo "${name%.service}" ;; esac
}
current_keyboard() {
    local layout
    layout="$(localectl status 2>/dev/null | sed -n 's/^ *X11 Layout: *//p')"
    [[ "$layout" == '(unset)' || -z "$layout" ]] && layout=us
    echo "$layout"
}
# Is the hardware for this group there? Prints why not.
missing_hardware() {
    case "$1" in
        bluetooth) compgen -G '/sys/class/bluetooth/*' >/dev/null || echo "no Bluetooth found" ;;
        laptop) compgen -G '/sys/class/power_supply/BAT*' >/dev/null || compgen -G '/sys/class/backlight/*' >/dev/null || echo "no battery found" ;;
    esac
}
theme_name() { sed -n 's/^name=//p' "$HERE/config/niri-arch/palettes/$1.conf"; }
# A few colored squares, where the terminal can show them
swatch() {
    local key hex
    [[ "${COLORTERM:-}" == truecolor || "${COLORTERM:-}" == 24bit || "$TERM" == *-direct || "$TERM" == *kitty* ]] || return 0
    for key in base surface accent accent2 red green blue; do
        hex="$(sed -n "s/^$key=#//p" "$1")"
        printf '\\e[48;2;%d;%d;%dm  ' "0x${hex:0:2}" "0x${hex:2:2}" "0x${hex:4:2}"
    done
    printf '\\e[0m'
}

# ---------- the questions ----------
ask_parts() {
    local now; now="$(current_login)"
    ITEMS=("Packages|install and update what the desktop needs, with pacman" "Login screen|SDDM with the matching theme")
    ON=("$PACKAGES" "$SDDM")
    many "What should be installed?" "The desktop itself always is: niri, the bar, launcher, dock, notifications and the settings apps. Your present config is backed up first." || return 1
    PACKAGES=${ON[0]} SDDM=${ON[1]}
    SWITCH_LOGIN=no
    (( SDDM )) || return 0
    case "$now" in
        sddm) SWITCH_LOGIN='' ;;
        none) SWITCH_LOGIN=yes ;;
        *)
            one "You log in with $now now" "Only one login screen can run. Switching takes effect after a restart." 0 \
                "Switch to SDDM|with the matching theme" "Keep $now|SDDM is installed, but not used" || return 1
            if [[ "$PICK" == 0 ]]; then SWITCH_LOGIN=yes; fi ;;
    esac
}
ask_groups() {
    (( PACKAGES )) || return 0
    local group why
    ITEMS=(); ON=()
    for group in "${GROUPS_ALL[@]}"; do
        why="$(missing_hardware "$group")"
        if [[ -n "$why" && -z "${ASKED_GROUPS:-}" && ! -f "$SAVED" ]]; then CHOSEN[$group]=0; fi
        ITEMS+=("${GROUP_TITLE[$group]}|${why:-${GROUP_PACKAGES[$group]% }}"); ON+=("${CHOSEN[$group]}")
    done
    ASKED_GROUPS=1
    many "Which extras do you want?" "Anything you leave out is simply missing on the bar and in the settings. You can run the installer again later." || return 1
    local i; for i in "${!GROUPS_ALL[@]}"; do CHOSEN[${GROUPS_ALL[$i]}]=${ON[$i]}; done
}
# Pick one of a list of apps. CHOICE is its package.
ask_app() { # title text current values-array names-array
    local -n values="$4" names="$5"
    local i at=0
    for i in "${!values[@]}"; do if [[ "${values[$i]}" == "$3" ]]; then at=$i; fi; done
    one "$1" "$2" "$at" "${names[@]}" || return 1
    CHOICE="${values[$PICK]}"
}
ask_terminal() { ask_app "Which terminal?" "Mod+Return opens it. kitty is installed in any case, because the settings use it for passwords and updates." "$TERMINAL" TERMINALS TERMINAL_NAMES || return 1; TERMINAL="$CHOICE"; }
ask_files() { ask_app "Which file manager?" "Mod+E opens it. Nautilus is installed in any case, because the windows for opening and saving files come from it." "$FILES" MANAGERS MANAGER_NAMES || return 1; FILES="$CHOICE"; }
ask_browser() { ask_app "Which web browser?" "Mod+B opens it, and links open in it." "$BROWSER" BROWSERS BROWSER_NAMES || return 1; BROWSER="$CHOICE"; }
ask_theme() {
    local i at=0 text='' list=()
    for i in "${!THEMES[@]}"; do
        [[ "${THEMES[$i]}" == "$THEME" ]] && at=$i
        list+=("$(theme_name "${THEMES[$i]}")")
        text+="$(swatch "$HERE/config/niri-arch/palettes/${THEMES[$i]}.conf")"
        [[ -z "$text" ]] || text+="  $(theme_name "${THEMES[$i]}")\n"
    done
    one "Which colors?" "For the whole desktop. Switch any time with Mod+Shift+T, or let the wallpaper decide in the settings.${text:+\n\n$text}" "$at" "${list[@]}" || return 1
    THEME="${THEMES[$PICK]}"
}
ask_mode() {
    one "Dark or light?" "Every theme has both sides. Mod+Shift+M switches." "$([[ "$MODE" == light ]] && echo 1 || echo 0)" "Dark" "Light" || return 1
    if [[ "$PICK" == 1 ]]; then MODE=light; else MODE=dark; fi
}
ask_bar() {
    local i at=0
    for i in "${!BARS[@]}"; do [[ "${BARS[$i]}" == "$BAR" ]] && at=$i; done
    one "How should the bar look?" "Mod+Ctrl+T switches it." "$at" "${BAR_NAMES[@]}" || return 1
    BAR="${BARS[$PICK]}"
}
ask_dock() {
    local at=0 list=("hide until needed" always off)
    [[ "$DOCK" == always ]] && at=1
    [[ "$DOCK" == off ]] && at=2
    one "Do you want a dock?" "With pinned and open apps, at the bottom of the screen." "$at" "Hidden until needed|push the pointer to the bottom edge" "Always there" "No dock" || return 1
    DOCK="${list[$PICK]}"
}
ask_keyboard() {
    local now help='Codes like us, in, de or fr. Several are separated by commas, and Mod+Alt+Space switches between them.' code bad known=/usr/share/X11/xkb/rules/base.lst
    now="${KEYBOARD:-$(current_keyboard)}"
    while true; do
        one "Which keyboard layout?" "$help" 0 "$now|as it is now" "Another one|type its code" || return 1
        if [[ "$PICK" == 0 ]]; then KEYBOARD="$now"; return 0; fi
        line "Which keyboard layout?" "$help" "$now" || continue
        PICK="${PICK// /}" bad=''
        [[ "$PICK" =~ ^[a-z]+(,[a-z]+){0,3}$ ]] || bad="$PICK"
        if [[ -z "$bad" && -f "$known" ]]; then
            for code in ${PICK//,/ }; do
                awk -v code="$code" '/^!/ { on = ($2 == "layout") } on && $1 == code { found = 1 } END { exit !found }' "$known" || bad="$code"
            done
        fi
        if [[ -z "$bad" ]]; then KEYBOARD="$PICK"; return 0; fi
        help="There is no layout \"$bad\". Use codes like us, in, de or fr, separated by commas."
    done
}
ask_summary() {
    local text='' group names=()
    if (( PACKAGES )); then
        for group in "${GROUPS_ALL[@]}"; do if (( CHOSEN[$group] )); then names+=("${GROUP_TITLE[$group]}"); fi; done
        text+="Packages:  the desktop"; for group in "${names[@]}"; do text+="; $group"; done
        text+="\n           Arch is updated at the same time, as it should be.\n"
    else text+="Packages:  none\n"; fi
    if (( SDDM )); then
        case "$SWITCH_LOGIN" in yes) text+="Login:     SDDM, from the next start\n" ;; no) text+="Login:     SDDM is installed, but not used\n" ;; *) text+="Login:     SDDM theme\n" ;; esac
    else text+="Login:     stays as it is\n"; fi
    if (( PACKAGES && ! UPDATE )); then text+="Apps:      ${TERMINAL:-kitty}, ${FILES:-nautilus}, $( [[ "$BROWSER" == none ]] && echo "no new browser" || echo "$BROWSER")\n"; fi
    if (( UPDATE )); then text+="Looks:     your settings stay as they are\n"
    else text+="Looks:     $(theme_name "$THEME"), $MODE; bar: $BAR; dock: $DOCK\nKeyboard:  $KEYBOARD\n"; fi
    text+="Backup:    ${BACKUP_ROOT/#$HOME/\~}"
    (( ! DRY )) || text+="\n\nThis is a dry run: every step is shown, nothing is changed."
    one "Ready?" "$text" 0 "$( (( UPDATE )) && echo Update || echo Install )" "Change something" "Quit" || return 1
    case "$PICK" in 1) return 1 ;; 2) menu_end; exit 0 ;; esac
}

questions() {
    local steps at=0 list=() acts=()
    UPDATE=0
    last_time
    if [[ -d "$CONF/niri-arch" ]]; then
        list+=("Update|keeps all your settings and choices"); acts+=(update)
        list+=("Install again and choose everything anew|settings you change here are replaced, the others stay"); acts+=(new)
    else
        list+=("Install"); acts+=(new)
    fi
    if compgen -G "$BACKUP_ROOT/*" >/dev/null; then list+=("Go back to my old config|from before the first install"); acts+=(restore); fi
    list+=("Quit"); acts+=(quit)
    local notes="A niri desktop for Arch Linux. Nothing is changed before the last question."
    if ! command -v pacman >/dev/null; then notes+="\n\nThis isn't Arch Linux: pacman is missing. Only the files can be copied here."; PACKAGES=0; fi
    if (( $(df --output=avail -k / | tail -n1) < 4000000 )); then notes+="\n\nLess than 4 GB of disk space is free, which may not be enough."; fi
    while true; do
        STEP=Welcome
        one "Welcome" "$notes" 0 "${list[@]}" || { menu_quit; continue; }
        case "${acts[$PICK]}" in
            quit) exit 0 ;;
            restore) ACTION=restore; return ;;
            update) UPDATE=1; steps=(ask_summary) ;;
            new)
                UPDATE=0; MODE="${MODE:-$(cat "$STATE/mode" 2>/dev/null || echo dark)}"; BAR="${BAR:-$(setting bar_style bar)}"; DOCK="${DOCK:-$(setting dock "hide until needed")}"
                KEYBOARD="${KEYBOARD:-$(setting layouts "")}"
                steps=(ask_parts ask_groups ask_terminal ask_files ask_browser ask_theme ask_mode ask_bar ask_dock ask_keyboard ask_summary) ;;
        esac
        at=0
        local forward=1
        while (( at >= 0 && at < ${#steps[@]} )); do
            # Steps that don't apply are passed in both directions
            if (( ! PACKAGES )) && [[ "${steps[$at]}" =~ ^ask_(groups|terminal|files|browser)$ ]]; then at=$(( at + (forward ? 1 : -1) )); continue; fi
            STEP="Step $(( at + 1 )) of ${#steps[@]}"
            if "${steps[$at]}"; then at=$(( at + 1 )); forward=1; else at=$(( at - 1 )); forward=0; fi
        done
        (( at < 0 )) || break
        if (( UPDATE )); then MODE='' BAR='' DOCK=''; fi
    done
    if (( UPDATE )); then MODE='' BAR='' DOCK='' KEYBOARD='' SWITCH_LOGIN=no; fi
    if (( ! UPDATE && PACKAGES )); then DEFAULTS="terminal files browser"; fi
}
