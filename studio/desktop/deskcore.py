"""Desktop Studio without the window: settings, defaults and the files made from them.

Every change is stored in ~/.config/niri-arch/studio.json. From it this module writes
small override files next to the shipped configs, which it never edits:
  niri/studio.kdl  waybar/studio.jsonc  waybar/studio.css  rofi/studio.rasi
  swayidle/config  niri-arch/studio.env
"""
import json
import os
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

CONF = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config")
STATE = Path(os.environ.get("XDG_STATE_HOME") or Path.home() / ".local/state") / "niri-arch"
ROOT = CONF / "niri-arch"
STORE = ROOT / "studio.json"
UNDO = STATE / "studio-undo.json"
BIN = ROOT / "bin"

# page, heading, key, kind, default, label, help, low, high
_S = []


def _add(page, heading, *rows):
    for row in rows:
        key, kind, default, label = row[:4]
        rest = list(row[4:]) + ["", 0, 9999][len(row[4:]):]
        _S.append((page, heading, key, kind, default, label, *rest))


_add("Windows", "Layout",
     ("gaps", "int", "12", "Gap between windows", "In pixels.", 0, 80),
     ("column_width", "choice:one third|half|two thirds|full", "half", "Width of new windows"),
     ("center", "choice:never|when it doesn't fit|always", "when it doesn't fit", "Center the focused column"),
     ("center_single", "bool", "true", "Center a window that is alone"),
     ("no_csd", "bool", "true", "Hide title bars", "Apps pick this up when they are reopened."))
_add("Windows", "Look",
     ("radius", "int", "14", "Corner radius", "", 0, 40),
     ("ring", "int", "2", "Focus outline width", "0 turns the outline off.", 0, 12),
     ("shadow", "bool", "true", "Shadows"),
     ("inactive_opacity", "int", "100", "Opacity of unfocused windows (%)", "", 30, 100))
_add("Effects", "Blur",
     ("blur", "bool", "true", "Blur behind the bar, menus and terminal", "Turn this off if animations stutter."),
     ("blur_passes", "int", "3", "Blur strength", "Higher is smoother and costs more graphics power.", 1, 6))
_add("Effects", "Motion",
     ("animations", "bool", "true", "Animations"),
     ("speed", "int", "100", "Animation speed (%)", "200 is twice as fast.", 25, 400),
     ("overview_zoom", "int", "50", "Workspace size in the overview (%)", "", 10, 75),
     ("hot_corner", "bool", "true", "Open the overview from the top left corner"))
_add("Input", "Keyboard",
     ("layouts", "text", "", "Layouts", "Codes separated by commas, for example us,in. Empty uses the system layout. Mod+Alt+Space switches."),
     ("variants", "text", "", "Layout variants", "One per layout, separated by commas. For example “,hin-wx”."),
     ("xkb_options", "text", "", "Keyboard options", "For example caps:escape."),
     ("repeat_delay", "int", "300", "Delay before a held key repeats (ms)", "", 100, 2000),
     ("repeat_rate", "int", "40", "Repeats per second", "", 1, 100),
     ("numlock", "bool", "true", "Num Lock on at start"))
_add("Input", "Touchpad",
     ("tap", "bool", "true", "Tap to click"),
     ("tp_natural", "bool", "true", "Natural scrolling"),
     ("dwt", "bool", "true", "Ignore the touchpad while typing"),
     ("tp_speed", "int", "20", "Pointer speed", "From -100 to 100.", -100, 100))
_add("Input", "Mouse",
     ("mouse_flat", "bool", "true", "Turn off mouse acceleration"),
     ("mouse_natural", "bool", "false", "Natural scrolling"),
     ("mouse_speed", "int", "0", "Pointer speed", "From -100 to 100.", -100, 100),
     ("focus_mouse", "bool", "true", "Focus the window under the pointer"),
     ("warp", "bool", "true", "Move the pointer to the focused window"))
_add("Input", "Cursor",
     ("cursor_theme", "cursor", "Adwaita", "Cursor theme"),
     ("cursor_size", "int", "24", "Cursor size", "", 12, 96),
     ("cursor_hide", "bool", "true", "Hide the cursor while typing"))
_add("Session", "When you step away",
     ("lock_after", "int", "5", "Lock the screen after (minutes)", "0 means never.", 0, 600),
     ("screen_off_after", "int", "6", "Turn the screen off after (minutes)", "0 means never.", 0, 600),
     ("sleep_after", "int", "0", "Sleep after (minutes)", "0 means never.", 0, 600),
     ("lock_on_sleep", "bool", "true", "Lock the screen before sleeping"))
_add("Waybar", "Shape",
     ("bar_position", "choice:top|bottom", "top", "Position"),
     ("bar_floating", "bool", "true", "Floating bar", "Off attaches it to the edge of the screen."),
     ("bar_height", "int", "38", "Height", "", 24, 72),
     ("bar_margin", "int", "8", "Distance from the screen edge", "Only when floating.", 0, 60),
     ("bar_side_margin", "int", "12", "Distance from the sides", "Only when floating.", 0, 800),
     ("bar_radius", "int", "14", "Corner radius", "Only when floating.", 0, 40),
     ("bar_opacity", "int", "72", "Opacity (%)", "", 0, 100))
_add("Waybar", "Text",
     ("bar_font", "font", "Inter", "Font"),
     ("bar_font_size", "int", "13", "Text size", "", 9, 24),
     ("clock", "text", "%a %d %b   %H:%M", "Clock format", "%H:%M gives 21:05, %I:%M %p gives 09:05 PM, %a %d %b gives Fri 25 Dec."),
     ("title_length", "int", "42", "Longest window title", "In characters.", 5, 200))
_add("Waybar", "Workspaces",
     ("ws_style", "choice:numbers|dots", "numbers", "Workspace style"),
     ("ws_all", "bool", "false", "Show the workspaces of every monitor"))
_add("Rofi", "Shape",
     ("rofi_position", "choice:center|top", "center", "Position"),
     ("rofi_width", "int", "640", "Width", "", 300, 1800),
     ("rofi_lines", "int", "7", "Rows", "", 1, 20),
     ("rofi_columns", "int", "1", "Columns", "", 1, 6),
     ("rofi_radius", "int", "18", "Corner radius", "", 0, 40),
     ("rofi_opacity", "int", "85", "Opacity (%)", "", 20, 100))
_add("Rofi", "Content",
     ("rofi_font", "font", "Inter", "Font"),
     ("rofi_font_size", "int", "12", "Text size", "", 8, 28),
     ("rofi_icons", "bool", "true", "Show app icons"),
     ("rofi_icon_size", "int", "28", "Icon size", "", 12, 96),
     ("rofi_placeholder", "text", "Search", "Text in the empty search box"),
     ("rofi_tabs", "bool", "true", "Show the tabs at the bottom", "Apps, Run, Windows and Files. Ctrl+Tab switches either way."),
     ("rofi_matching", "choice:fuzzy|normal|prefix", "fuzzy", "Search method", "“fuzzy” finds Firefox when you type ffx."))
SCHEMA = _S
KIND = {row[2]: row[3] for row in SCHEMA}
DEFAULT = {row[2]: row[4] for row in SCHEMA}

# Waybar modules people can arrange, and what to call them
MODULES = {
    "custom/launcher": "App launcher", "niri/workspaces": "Workspaces", "niri/window": "Window title", "clock": "Clock",
    "custom/dnd": "Do not disturb", "mpris": "Now playing", "privacy": "Screen share and microphone", "group/system": "System group",
    "group/devices": "Device group", "tray": "Tray icons", "idle_inhibitor": "Stay awake", "custom/power": "Power menu",
    "custom/updates": "Updates", "cpu": "Processor", "memory": "Memory", "temperature": "Heat warning", "niri/language": "Keyboard layout",
    "bluetooth": "Bluetooth", "network": "Network", "pulseaudio": "Volume", "backlight": "Brightness", "battery": "Battery",
}
AREAS = {
    "modules-left": ("Left", ["custom/launcher", "niri/workspaces", "niri/window"]),
    "modules-center": ("Center", ["clock", "custom/dnd"]),
    "modules-right": ("Right", ["mpris", "privacy", "group/system", "group/devices", "tray", "idle_inhibitor", "custom/power"]),
    "group/system": ("System group", ["custom/updates", "cpu", "memory", "temperature"]),
    "group/devices": ("Device group", ["niri/language", "bluetooth", "network", "pulseaudio", "backlight", "battery"]),
}


class Invalid(ValueError):
    """A setting that can't be used. The text is shown to the person."""


def load():
    """{"values": {key: text}, "bar": {area: [modules]}, "outputs": {name: {...}}, "binds": [[keys, command]], "startup": [command]}"""
    try:
        data = json.loads(STORE.read_text(encoding="utf-8"))
        assert isinstance(data, dict)
    except (OSError, ValueError, AssertionError):
        data = {}
    out = {"values": {k: str(v) for k, v in dict(data.get("values") or {}).items() if k in DEFAULT},
           "bar": {k: [m for m in v if m in MODULES] for k, v in dict(data.get("bar") or {}).items() if k in AREAS},
           "outputs": dict(data.get("outputs") or {}), "binds": [list(b) for b in data.get("binds") or []],
           "startup": [str(c) for c in data.get("startup") or []]}
    return out


# ---------- writers ----------
def q(text):
    """A quoted string for KDL and rasi."""
    if any(ord(c) < 32 for c in str(text)):
        raise Invalid("Text must fit on one line.")
    return '"' + str(text).replace("\\", "\\\\").replace('"', '\\"') + '"'


class Values(dict):
    """Changed settings, with defaults behind them."""
    def __missing__(self, key):
        return DEFAULT[key]

    def on(self, key):
        return self[key] == "true"

    def number(self, key):
        try:
            return int(self[key])
        except ValueError:
            raise Invalid(f"{key} must be a number.") from None

    def any(self, *keys):
        return any(k in self for k in keys)


def flag(name, on):
    return name if on else f"{name} false"


def niri(data):
    v = Values(data["values"])
    out = ["// Written by Desktop Studio. Your own settings belong in local.kdl, which wins over this file."]
    layout, keyboard, inputs = [], [], []
    if "gaps" in v:
        layout.append(f"gaps {v.number('gaps')}")
    if "column_width" in v:
        layout.append("default-column-width { proportion %s; }" % {"one third": 0.33333, "half": 0.5, "two thirds": 0.66667, "full": 1.0}[v["column_width"]])
    if "center" in v:
        layout.append("center-focused-column " + q({"never": "never", "always": "always"}.get(v["center"], "on-overflow")))
    if "center_single" in v:
        layout.append(flag("always-center-single-column", v.on("center_single")))
    if "ring" in v:
        width = v.number("ring")
        layout.append("focus-ring { %s; }" % (f"on; width {width}" if width else "off"))
    if "shadow" in v:
        layout.append("shadow { %s; }" % ("on" if v.on("shadow") else "off"))
    if layout:
        out += ["layout {", *("    " + row for row in layout), "}"]
    if "no_csd" in v:
        out.append(flag("prefer-no-csd", v.on("no_csd")))

    rules = []
    if "radius" in v:
        rules.append(f"window-rule {{\n    geometry-corner-radius {v.number('radius')}\n}}")
    if "inactive_opacity" in v:
        rules.append(f"window-rule {{\n    match is-focused=false\n    opacity {v.number('inactive_opacity') / 100}\n}}")
    if v.any("bar_radius", "bar_floating"):
        rules.append('layer-rule {\n    match namespace="^waybar$"\n    geometry-corner-radius %d\n}' % (v.number("bar_radius") if v.on("bar_floating") else 0))
    if "rofi_radius" in v:
        rules.append(f'layer-rule {{\n    match namespace="^rofi$"\n    geometry-corner-radius {v.number("rofi_radius")}\n}}')
    out += rules

    if not v.on("blur"):
        out.append("blur { off; }")
    elif "blur_passes" in v:
        out.append(f"blur {{ passes {v.number('blur_passes')}; }}")
    if not v.on("animations"):
        out.append("animations { off; }")
    elif "speed" in v:
        out.append(f"animations {{ slowdown {round(100 / max(1, v.number('speed')), 3)}; }}")
    if "overview_zoom" in v:
        out.append(f"overview {{ zoom {v.number('overview_zoom') / 100}; }}")
    if not v.on("hot_corner"):
        out.append("gestures { hot-corners { off; }; }")

    xkb = [f"{name} {q(v[key].strip())}" for key, name in (("layouts", "layout"), ("variants", "variant"), ("xkb_options", "options")) if v[key].strip()]
    if xkb:
        keyboard.append("xkb { " + "; ".join(xkb) + "; }")
    for key, name in (("repeat_delay", "repeat-delay"), ("repeat_rate", "repeat-rate")):
        if key in v:
            keyboard.append(f"{name} {v.number(key)}")
    if "numlock" in v:
        keyboard.append(flag("numlock", v.on("numlock")))
    if keyboard:
        inputs.append("keyboard { " + "; ".join(keyboard) + "; }")
    # niri replaces these sections as a whole, so they are always written in full.
    if v.any("tap", "tp_natural", "dwt", "tp_speed"):
        parts = [name for key, name in (("tap", "tap"), ("dwt", "dwt"), ("tp_natural", "natural-scroll")) if v.on(key)]
        inputs.append("touchpad { " + "; ".join([*parts, f"accel-speed {v.number('tp_speed') / 100}"]) + "; }")
    if v.any("mouse_flat", "mouse_natural", "mouse_speed"):
        parts = (['accel-profile "flat"'] if v.on("mouse_flat") else []) + (["natural-scroll"] if v.on("mouse_natural") else [])
        inputs.append("mouse { " + "; ".join([*parts, f"accel-speed {v.number('mouse_speed') / 100}"]) + "; }")
    # Always written when on: niri has no "false" form for these two.
    if v.on("focus_mouse"):
        inputs.append('focus-follows-mouse max-scroll-amount="0%"')  # never scrolls the view
    if v.on("warp"):
        inputs.append("warp-mouse-to-focus")
    if inputs:
        out += ["input {", *("    " + row for row in inputs), "}"]
    cursor = []
    if "cursor_theme" in v:
        cursor.append(f"xcursor-theme {q(v['cursor_theme'] or 'Adwaita')}")
    if "cursor_size" in v:
        cursor.append(f"xcursor-size {v.number('cursor_size')}")
    if "cursor_hide" in v:
        cursor.append(flag("hide-when-typing", v.on("cursor_hide")))
    if cursor:
        out.append("cursor { " + "; ".join(cursor) + "; }")

    for name, screen in data["outputs"].items():
        rows = []
        if screen.get("off"):
            rows.append("off")
        if screen.get("mode"):
            rows.append(f"mode {q(screen['mode'])}")
        if screen.get("scale"):
            rows.append(f"scale {float(screen['scale'])}")
        if screen.get("transform") and screen["transform"] != "normal":
            rows.append(f"transform {q(screen['transform'])}")
        if screen.get("position"):
            rows.append("position x=%d y=%d" % tuple(screen["position"]))
        if screen.get("vrr"):
            rows.append("variable-refresh-rate on-demand=true")
        if rows:
            out += [f"output {q(name)} {{", *("    " + row for row in rows), "}"]

    binds, seen = [], set()
    for keys, command in data["binds"]:
        keys, command = keys.strip().replace(" ", ""), command.strip()
        if not keys and not command:
            continue
        if not keys or not command:
            raise Invalid("Every shortcut needs both keys and a command.")
        if not re.fullmatch(r"[A-Za-z0-9_+]+", keys):
            raise Invalid(f"“{keys}” isn't a key combination. Write it like Mod+G or Mod+Shift+F5.")
        if keys.lower() in seen:
            raise Invalid(f"{keys} is used twice.")
        seen.add(keys.lower())
        binds.append(f"    {keys} {{ spawn-sh {q(command)}; }}")
    if binds:
        out += ["binds {", *binds, "}"]
    out += [f"spawn-sh-at-startup {q(c.strip())}" for c in data["startup"] if c.strip()]
    return "\n".join(out) + "\n"


def waybar_json(data):
    v, out = Values(data["values"]), {}
    if v.any("bar_position", "bar_margin", "bar_floating"):
        edge = v.number("bar_margin") if v.on("bar_floating") else 0
        top = v["bar_position"] == "top"
        out |= {"position": v["bar_position"], "margin-top": edge if top else 0, "margin-bottom": 0 if top else edge}
    if v.any("bar_side_margin", "bar_floating"):
        side = v.number("bar_side_margin") if v.on("bar_floating") else 0
        out |= {"margin-left": side, "margin-right": side}
    if "bar_height" in v:
        out["height"] = v.number("bar_height")
    if "clock" in v:
        text = v["clock"]
        if re.search(r"[{}]", text) or re.search(r"%(?![aAbBcCdDeFgGhHIjmMnpPrRSTuUVwWxXyYzZ%])", text) or "%" not in text:
            raise Invalid("The clock format isn't valid. Use codes like %H:%M and %d %b.")
        out["clock"] = {"format": "{:%s}" % text}
    if "title_length" in v:
        out["niri/window"] = {"max-length": v.number("title_length")}
    if v.any("ws_style", "ws_all"):
        out["niri/workspaces"] = {"format": "" if v["ws_style"] == "dots" else "{value}", "all-outputs": v.on("ws_all")}
    for area, modules in data["bar"].items():
        if area.startswith("group/"):
            out[area] = {"modules": modules}
        else:
            out[area] = modules
    return json.dumps(out, indent=4, ensure_ascii=False) + "\n"


def waybar_css(data):
    v = Values(data["values"])
    out = ["/* Written by Desktop Studio. */"]
    if v.any("bar_font", "bar_font_size"):
        out.append(f'* {{\n    font-family: {q(v["bar_font"])}, "JetBrainsMono Nerd Font", sans-serif;\n    font-size: {v.number("bar_font_size")}px;\n}}')
    if "bar_opacity" in v:
        out.append(f"window#waybar {{ background: alpha(@base, {v.number('bar_opacity') / 100}); }}")
    if v.any("bar_radius", "bar_floating"):
        out.append(f"window#waybar {{ border-radius: {v.number('bar_radius') if v.on('bar_floating') else 0}px; }}")
    if v["ws_style"] == "dots":
        out.append("#workspaces { margin: 0 6px; }\n"
                   "#workspaces button { min-width: 8px; min-height: 8px; padding: 0; margin: 14px 4px; border-radius: 4px; background: @overlay; }\n"
                   "#workspaces button.empty { background: @surface; }\n#workspaces button.active { background: @subtext; }\n"
                   "#workspaces button.focused { padding: 0 10px; background: @accent; }\n#workspaces button.urgent { background: @red; }")
    return "\n".join(out) + "\n"


def rofi(data):
    v = Values(data["values"])
    out = ["// Written by Desktop Studio."]
    config = []
    if "rofi_icons" in v:
        config.append(f"show-icons: {v['rofi_icons']};")
    if "rofi_matching" in v:
        config.append(f"matching: {q(v['rofi_matching'])};")
    if config:
        out.append("configuration { " + " ".join(config) + " }")
    window = []
    if v["rofi_position"] == "top":
        window.append("location: north; anchor: north; y-offset: 12%;")
    if "rofi_width" in v:
        window.append(f"width: {v.number('rofi_width')}px;")
    if "rofi_radius" in v:
        window.append(f"border-radius: {v.number('rofi_radius')}px;")
    if window:
        out.append("window { " + " ".join(window) + " }")
    if v.any("rofi_lines", "rofi_columns"):
        out.append(f"listview {{ lines: {v.number('rofi_lines')}; columns: {v.number('rofi_columns')}; }}")
    if v.any("rofi_font", "rofi_font_size"):
        name, size = v["rofi_font"].strip(), v.number("rofi_font_size")
        out.append("* { font: %s; }\nprompt { font: %s; }" % (q(f"{name} {size}"), q(f"{name} Bold {size}")))
    if "rofi_icon_size" in v:
        out.append(f"element-icon {{ size: {v.number('rofi_icon_size')}px; }}")
    if "rofi_placeholder" in v:
        out.append(f"entry {{ placeholder: {q(v['rofi_placeholder'])}; }}")
    if not v.on("rofi_tabs"):
        out.append("mainbox { children: [ inputbar, message, listview ]; }")
    return "\n".join(out) + "\n"


def swayidle(data):
    v = Values(data["values"])
    rows = []
    if v.number("lock_after"):
        rows.append(f"timeout {v.number('lock_after') * 60} 'swaylock -f'")
    if v.number("screen_off_after"):
        rows.append(f"timeout {v.number('screen_off_after') * 60} 'niri msg action power-off-monitors' resume 'niri msg action power-on-monitors'")
    if v.number("sleep_after"):
        rows.append(f"timeout {v.number('sleep_after') * 60} 'systemctl suspend'")
    if v.on("lock_on_sleep"):
        rows.append("before-sleep 'swaylock -f'")
    return "\n".join([*rows, "lock 'swaylock -f'"]) + "\n"


def env(data):
    return f"rofi_alpha={round(Values(data['values']).number('rofi_opacity') * 255 / 100):02x}\n"


def files(data):
    return {CONF / "niri/studio.kdl": niri(data), CONF / "waybar/studio.jsonc": waybar_json(data), CONF / "waybar/studio.css": waybar_css(data),
            CONF / "rofi/studio.rasi": rofi(data), CONF / "swayidle/config": swayidle(data), ROOT / "studio.env": env(data)}


def check_niri(text):
    """Let niri itself judge the result, on a copy of the config."""
    if not shutil.which("niri"):
        return
    with tempfile.TemporaryDirectory(prefix="desktop-studio-") as folder:
        copy = Path(folder) / "niri"
        shutil.copytree(CONF / "niri", copy)
        (copy / "studio.kdl").write_text(text, encoding="utf-8")
        done = subprocess.run(["niri", "validate", "-c", str(copy / "config.kdl")], capture_output=True, text=True)
        if done.returncode:
            text = re.sub(r"\x1b\[[0-9;]*m", "", done.stderr or done.stdout).replace(folder, "~/.config")
            raise Invalid("niri doesn't accept these settings, so nothing was saved.\n\n" + text.strip()[-900:])


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path = path.resolve()  # keep symlinked dotfiles intact
    handle, temp = tempfile.mkstemp(dir=path.parent, prefix=".studio-")
    with os.fdopen(handle, "w", encoding="utf-8") as out:
        out.write(text)
    os.chmod(temp, 0o644)
    os.replace(temp, path)


def quiet(*command):
    try:
        return subprocess.run(command, capture_output=True, text=True).returncode == 0
    except OSError:
        return False


def restart(name, *command):
    """Restart a background program, but only inside a running desktop."""
    if os.environ.get("NIRI_SOCKET") and quiet("pkill", "-x", "-u", str(os.getuid()), name):
        subprocess.Popen(command, start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def apply(data, remember=True):
    """Check, write and reload. Raises Invalid and changes nothing if a setting is wrong."""
    made = files(data)
    check_niri(made[CONF / "niri/studio.kdl"])
    old = {path: path.read_text(encoding="utf-8") if path.is_file() else None for path in made}
    if remember:
        history = undo_history()
        write(UNDO, json.dumps([*history, load()][-20:]))
    write(STORE, json.dumps(data, indent=2, ensure_ascii=False) + "\n")
    changed = {path for path in made if made[path] != old[path]}
    for path in changed:
        write(path, made[path])
    if ROOT / "studio.env" in changed and (STATE / "theme").is_file():
        quiet(str(BIN / "nr-theme"), "reload")
    elif any(path.parent.name == "waybar" for path in changed):
        quiet("pkill", "-USR2", "-x", "-u", str(os.getuid()), "waybar")
    if CONF / "swayidle/config" in changed:
        restart("swayidle", "swayidle", "-w")


def undo_history():
    try:
        return list(json.loads(UNDO.read_text(encoding="utf-8")))
    except (OSError, ValueError):
        return []


def undo():
    history = undo_history()
    if not history:
        raise Invalid("There is nothing to undo.")
    apply(history[-1], remember=False)
    write(UNDO, json.dumps(history[:-1]))


# ---------- facts about this computer ----------
def outputs():
    """Connected monitors, as niri reports them."""
    try:
        done = subprocess.run(["niri", "msg", "--json", "outputs"], capture_output=True, text=True)
        return json.loads(done.stdout) if done.returncode == 0 else {}
    except (OSError, ValueError):
        return {}


def mode_name(mode):
    return f"{mode['width']}x{mode['height']}@{mode['refresh_rate'] / 1000:.3f}"


def cursor_themes():
    folders = (Path("/usr/share/icons"), Path.home() / ".local/share/icons", Path.home() / ".icons")
    return sorted({p.parent.name for f in folders for p in f.glob("*/cursors")} | {"Adwaita"})


def shipped_binds():
    """[(keys, action)] from binds.kdl, for reference."""
    out = []
    try:
        text = (CONF / "niri/binds.kdl").read_text(encoding="utf-8")
    except OSError:
        return out
    for keys, title, action in re.findall(r'^    ([\w+]+)(?:[^{\n]*?hotkey-overlay-title="([^"]*)")?[^{\n]*\{ (.*?); \}$', text, re.M):
        action = re.sub(r'^spawn ', "", action).replace("~/.config/niri-arch/bin/", "").replace('"', "")
        out.append((keys, title or action.replace("-", " ").capitalize()))
    return out


# ---------- palettes ----------
def palettes():
    out = {}
    for path in sorted((ROOT / "palettes").glob("*.conf")):
        rows = [r.partition("=") for r in path.read_text(encoding="utf-8").splitlines() if "=" in r and not r.startswith("#")]
        out[path.stem] = {k: v for k, _, v in rows}
    return out


def current_palette():
    try:
        return (STATE / "theme").read_text().strip()
    except OSError:
        return ""


def save_palette(name, colors):
    slug = re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-")
    if not slug:
        raise Invalid("Give the theme a name with letters or numbers.")
    if not slug.startswith("my-"):
        slug = "my-" + slug  # keeps shipped themes safe, and survives reinstalling
    for key, value in colors.items():
        if key != "name" and not re.fullmatch(r"#[0-9a-fA-F]{6}", value):
            raise Invalid(f"{key} needs a color like #1e1e2e.")
    write(ROOT / f"palettes/{slug}.conf", f"name={name}\n" + "".join(f"{k}={v}\n" for k, v in colors.items() if k != "name"))
    return slug
