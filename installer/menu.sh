# shellcheck shell=bash disable=SC2034
# Menus for the installer. Plain bash and plain letters, so they also work on a bare console.
#   one  TITLE TEXT START "Label|hint"...   pick one; PICK is its number
#   many TITLE TEXT                         tick several of ITEMS; ON holds 1 or 0 for each
#   line TITLE TEXT DEFAULT                 type something; PICK is the text
# All return 0 to go on and 1 to go back.

B=$'\e[1m' D=$'\e[2m' P=$'\e[35m' N=$'\e[0m'
STEP='' PICK='' ITEMS=() ON=()

menu_open=0
menu_start() { menu_open=1; printf '\e[?25l'; }
menu_end() { if (( menu_open )); then printf '\e[?25h%s' "$N"; menu_open=0; fi; }

menu_size() {
    local size; size="$(stty size 2>/dev/null || echo '24 80')"
    ROWS="${size% *}" COLS="${size#* }"
    (( ROWS >= 10 )) || ROWS=24
    (( COLS >= 30 )) || COLS=80
}
# Print text, wrapped at words, and count its lines in USED
menu_text() {
    local row wrapped
    [[ -n "$1" ]] || return 0
    # fold would count color codes as letters, so rows with colors stay as they are
    wrapped="$(printf '%b\n' "$1" | while IFS= read -r row; do
        if [[ "$row" == *$'\e'* ]]; then printf '%s\n' "$row"; else fold -s -w "$(( COLS - 4 ))" <<<"$row"; fi
    done)"
    while IFS= read -r row; do printf '  %s\n' "$row"; USED=$(( USED + 1 )); done <<<"$wrapped"
}
menu_head() { # title text
    menu_size
    printf '\e[2J\e[H\n  %s%sniri-arch%s  %s%s%s\n\n  %s%s%s\n' "$B" "$P" "$N" "$D" "$STEP" "$N" "$B" "$1" "$N"
    USED=5
    menu_text "$2"
    printf '\n'
}
# KEY is up, down, space, enter, back, all, quit or a letter
menu_key() {
    local k rest=''
    IFS= read -rsn1 k || { KEY=quit; return; }
    case "$k" in
        $'\e')
            IFS= read -rsn2 -t 0.1 rest || true
            case "$rest" in '[A'|OA) KEY=up ;; '[B'|OB) KEY=down ;; '[D'|OD) KEY=back ;; '[C'|OC) KEY=enter ;; '') KEY=back ;; *) KEY=other ;; esac ;;
        '') KEY=enter ;;
        ' ') KEY=space ;;
        k) KEY=up ;;
        j) KEY=down ;;
        b|$'\x7f') KEY=back ;;
        a) KEY=all ;;
        q) KEY=quit ;;
        *) KEY="$k" ;;
    esac
}
menu_quit() {
    printf '\n  %sStop here? Nothing has been changed so far. [y/N]%s ' "$B" "$N"
    local k; IFS= read -rsn1 k || k=y
    if [[ "$k" == [Yy] ]]; then menu_end; printf '\n\n'; exit 0; fi
}
# One row, cut to the width of the screen
menu_row() { # active mark label hint
    local room=$(( COLS - 8 - ${#2} )) label="$3" hint="$4"
    label="${label:0:room}"
    hint="${hint:0:$(( room - ${#label} > 3 ? room - ${#label} - 3 : 0 ))}"
    if (( $1 )); then printf '  %s%s> %s%s%s' "$B" "$P" "$2" "$label" "$N"; else printf '    %s%s' "$2" "$label"; fi
    [[ -z "$hint" ]] || printf '   %s%s%s' "$D" "$hint" "$N"
    printf '\e[K\n'
}
# Which part of a long list to show: FROM and SHOW
menu_window() { # active count
    SHOW=$(( ROWS - USED - 5 )); (( SHOW >= 3 )) || SHOW=3
    (( SHOW <= $2 )) || SHOW=$2
    FROM=$(( $1 - SHOW / 2 ))
    (( FROM <= $2 - SHOW )) || FROM=$(( $2 - SHOW ))
    (( FROM >= 0 )) || FROM=0
}

one() {
    local title="$1" text="$2" at="$3" i mark; shift 3
    local list=("$@") start="$at"
    menu_start
    while true; do
        menu_head "$title" "$text"
        menu_window "$at" "${#list[@]}"
        for (( i = FROM; i < FROM + SHOW; i++ )); do
            mark='( ) '; if (( i == start )); then mark='(*) '; fi
            menu_row "$(( i == at ))" "$mark" "${list[$i]%%|*}" "$([[ "${list[$i]}" != *'|'* ]] || printf '%s' "${list[$i]#*|}")"
        done
        printf '\n  %sUp/Down: move   Enter: choose   Esc: back   q: quit%s' "$D" "$N"
        menu_key
        case "$KEY" in
            up) at=$(( (at + ${#list[@]} - 1) % ${#list[@]} )) ;;
            down) at=$(( (at + 1) % ${#list[@]} )) ;;
            enter|space) PICK="$at"; menu_end; printf '\n'; return 0 ;;
            back) menu_end; return 1 ;;
            quit) menu_quit ;;
        esac
    done
}

many() {
    local title="$1" text="$2" at=0 i mark full
    menu_start
    while true; do
        menu_head "$title" "$text"
        menu_window "$at" "${#ITEMS[@]}"
        for (( i = FROM; i < FROM + SHOW; i++ )); do
            mark='[ ] '; if (( ON[i] )); then mark='[x] '; fi
            menu_row "$(( i == at ))" "$mark" "${ITEMS[$i]%%|*}" "$([[ "${ITEMS[$i]}" != *'|'* ]] || printf '%s' "${ITEMS[$i]#*|}")"
        done
        printf '\n  %sUp/Down: move   Space: tick   a: all or none   Enter: go on   Esc: back%s' "$D" "$N"
        menu_key
        case "$KEY" in
            up) at=$(( (at + ${#ITEMS[@]} - 1) % ${#ITEMS[@]} )) ;;
            down) at=$(( (at + 1) % ${#ITEMS[@]} )) ;;
            space) ON[at]=$(( 1 - ON[at] )) ;;
            all)
                full=1; for i in "${ON[@]}"; do if (( ! i )); then full=0; fi; done
                for i in "${!ON[@]}"; do ON[i]=$(( 1 - full )); done ;;
            enter) menu_end; printf '\n'; return 0 ;;
            back) menu_end; return 1 ;;
            quit) menu_quit ;;
        esac
    done
}

line() {
    local answer
    menu_head "$1" "$2"
    printf '  %sEnter alone keeps: %s%s\n\n  > ' "$D" "${3:-nothing}" "$N"
    IFS= read -r answer || return 1
    PICK="${answer:-$3}"
}
