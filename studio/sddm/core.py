"""Reading and describing SDDM settings. No Qt and no writes in here.

All writes go through the small root helper (see HELPER), via pkexec.
"""
import base64
import configparser
import hashlib
import json
import os
import pwd
import re
import subprocess
from pathlib import Path

SYSTEM_DIR = Path("/usr/lib/sddm/sddm.conf.d")
CONF_DIR = Path("/etc/sddm.conf.d")
MAIN_CONF = Path("/etc/sddm.conf")
OWN_CONF = CONF_DIR / "zz-sddm-studio.conf"
THEMES = Path("/usr/share/sddm/themes")
HELPER = Path("/usr/lib/sddm-studio/helper")
IMAGE_TYPES = (".png", ".jpg", ".jpeg", ".webp")

# page, section, key, kind, default, label, help
# kinds: bool, int, text, list, choice:a|b, theme, cursor, font, user, session, path
SCHEMA = [
    ("Login", "Users", "RememberLastUser", "bool", "true", "Remember the last user", "Preselects whoever logged in last."),
    ("Login", "Users", "RememberLastSession", "bool", "true", "Remember the last session", "Preselects the desktop used last time."),
    ("Login", "General", "Numlock", "choice:none|on|off", "none", "Num Lock at start", "“none” leaves it alone. Has no effect with automatic login."),
    ("Login", "General", "InputMethod", "text", "qtvirtualkeyboard", "Input method", "“qtvirtualkeyboard” enables the on-screen keyboard. Empty turns it off."),
    ("Login", "Autologin", "User", "user", "", "Automatic login", "Anyone who starts this computer gets into this account without a password."),
    ("Login", "Autologin", "Session", "session", "", "Automatic login session", "Which desktop to start. Empty means the last one used."),
    ("Login", "Autologin", "Relogin", "bool", "false", "Log in again after logout", "With automatic login on, logging out starts a new session at once."),
    ("Users", "Users", "HideUsers", "list", "", "Hidden users", "User names separated by commas."),
    ("Users", "Users", "HideShells", "list", "", "Hidden shells", "Accounts with these login shells are not listed."),
    ("Users", "Users", "MinimumUid", "int", "1000", "Lowest user ID shown", "Personal accounts normally start at 1000."),
    ("Users", "Users", "MaximumUid", "int", "60513", "Highest user ID shown", ""),
    ("Users", "Theme", "EnableAvatars", "bool", "true", "Show user pictures", ""),
    ("Users", "Theme", "DisableAvatarsThreshold", "int", "7", "Picture limit", "With more users than this, pictures are not loaded."),
    ("Users", "Users", "ReuseSession", "bool", "true", "Return to a running session", "Logging in twice reopens the first session instead of starting another."),
    ("Display", "General", "DisplayServer", "choice:x11|x11-user|wayland", "x11", "Display server", "What the login screen itself runs on. Your desktop session is not affected. SDDM calls wayland experimental, and it needs a compositor such as weston."),
    ("Display", "Wayland", "CompositorCommand", "text", "weston --shell=kiosk", "Wayland compositor", "Used only when the display server is wayland."),
    ("Display", "Theme", "CursorTheme", "cursor", "", "Cursor theme", ""),
    ("Display", "Theme", "CursorSize", "int", "", "Cursor size", "Usually 24. Empty uses the default."),
    ("Display", "Theme", "Font", "font", "", "Font", "Default font. Themes may choose their own."),
    ("Display", "X11", "EnableHiDPI", "bool", "true", "Scale on high-density screens (X11)", ""),
    ("Display", "Wayland", "EnableHiDPI", "bool", "true", "Scale on high-density screens (Wayland)", ""),
    ("Display", "General", "GreeterEnvironment", "list", "", "Environment variables", "For example QT_SCREEN_SCALE_FACTORS=1.5. Separate several with commas."),
    ("Display", "X11", "DisplayCommand", "text", "/usr/share/sddm/scripts/Xsetup", "X11 setup script", "Runs as root when the login screen starts, for example to arrange monitors with xrandr."),
    ("Advanced", "Theme", "FacesDir", "text", "/usr/share/sddm/faces", "User picture folder", ""),
    ("Advanced", "Users", "DefaultPath", "text", "/usr/local/sbin:/usr/local/bin:/usr/bin", "Default PATH", "Search path for new sessions."),
    ("Advanced", "X11", "ServerArguments", "text", "-nolisten tcp", "X server arguments", ""),
    ("Advanced", "X11", "SessionDir", "list", "/usr/local/share/xsessions,/usr/share/xsessions", "X11 session folders", ""),
    ("Advanced", "Wayland", "SessionDir", "list", "/usr/local/share/wayland-sessions,/usr/share/wayland-sessions", "Wayland session folders", ""),
    ("Advanced", "General", "HaltCommand", "text", "/usr/bin/systemctl poweroff", "Shut down command", "Runs as root."),
    ("Advanced", "General", "RebootCommand", "text", "/usr/bin/systemctl reboot", "Restart command", "Runs as root."),
]
KNOWN = {(s, k): (kind, default) for _, s, k, kind, default, _, _ in SCHEMA}
KNOWN[("Theme", "Current")] = ("theme", "")


# ---------- sddm.conf ----------
def parse_conf(path):
    """Parse like SDDM does: '#' starts a comment anywhere on the line."""
    out, section = {}, "General"
    try:
        text = Path(path).read_text(encoding="utf-8", errors="replace")
    except OSError:
        return out
    for line in text.splitlines():
        line = line.split("#", 1)[0].strip()
        if line.startswith("[") and line.endswith("]"):
            section = line[1:-1]
        elif "=" in line:
            key, value = line.split("=", 1)
            out[(section, key.strip())] = value.strip()
    return out


def conf_files():
    """Every file SDDM reads, in its order. Later files win."""
    files = []
    for folder in (SYSTEM_DIR, CONF_DIR):
        try:
            files += sorted((f for f in folder.iterdir() if f.is_file() and not f.name.startswith(".")),
                            key=lambda f: f.name.casefold())
        except OSError:
            pass
    return files + ([MAIN_CONF] if MAIN_CONF.is_file() else [])


def effective():
    """{(section, key): (value, file that set it)}"""
    out = {}
    for path in conf_files():
        for item, value in parse_conf(path).items():
            out[item] = (value, path)
    return out


def overriders(items):
    """Settings from `items` that a later file than ours also sets."""
    files, found = conf_files(), []
    start = files.index(OWN_CONF) + 1 if OWN_CONF in files else None
    for path in files if start is None else files[start:]:
        if start is None and path != MAIN_CONF and path.name.casefold() < OWN_CONF.name.casefold():
            continue
        if path.parent == SYSTEM_DIR:
            continue
        found += [(path, s, k) for (s, k) in parse_conf(path) if (s, k) in items]
    return found


# ---------- theme configuration (Qt's INI dialect) ----------
def _unquote(value):
    value = value.strip()
    if len(value) >= 2 and value[0] == value[-1] == '"':
        return re.sub(r'\\(["\\])', r"\1", value[1:-1])
    return value


def parse_theme_conf(path):
    """{"key" or "Section/key": value}. General keys carry no prefix, as in Qt."""
    out, section = {}, "General"
    try:
        text = Path(path).read_text(encoding="utf-8", errors="replace")
    except OSError:
        return out
    for line in text.splitlines():
        line = line.strip()
        if not line or line[0] in ";#":
            continue
        if line.startswith("[") and line.endswith("]"):
            section = line[1:-1]
        elif "=" in line:
            key, value = line.split("=", 1)
            value = value.strip()
            if not value.startswith('"'):
                value = value.split(" ;", 1)[0]
            elif (end := re.match(r'"(?:[^"\\]|\\.)*"', value)):
                value = end.group()
            key = key.strip()
            out[key if section == "General" else f"{section}/{key}"] = _unquote(value)
    return out


class Theme:
    def __init__(self, folder):
        self.folder = Path(folder)
        self.id = self.folder.name
        meta = configparser.ConfigParser(interpolation=None, strict=False, delimiters=("=",), comment_prefixes=(";", "#"))
        meta.optionxform = str
        try:
            meta.read(self.folder / "metadata.desktop", encoding="utf-8")
            info = dict(meta["SddmGreeterTheme"])
        except (configparser.Error, KeyError, UnicodeDecodeError):
            info = {}
        self.name = _unquote(info.get("Name", self.id))
        self.description = _unquote(info.get("Description", ""))
        self.qt6 = _unquote(info.get("QtVersion", "5")) == "6"
        self.config_file = _unquote(info.get("ConfigFile", "theme.conf")) or "theme.conf"
        shot = info.get("Screenshot") or info.get("Preview") or ""
        self.screenshot = self.folder / _unquote(shot) if shot else None

    @property
    def conf(self):
        return self.folder / self.config_file

    def defaults(self):
        return parse_theme_conf(self.conf)

    def user(self):
        return parse_theme_conf(str(self.conf) + ".user")

    def variants(self):
        """Other config files next to the active one, as shipped by several popular themes."""
        found = sorted(p.relative_to(self.folder).as_posix() for p in self.conf.parent.glob("*.conf"))
        return found if len(found) > 1 else []

    def presets(self):
        return {p.stem: parse_theme_conf(p) for p in sorted(self.folder.glob("presets/*.conf"))}

    def resolve(self, value):
        """Find the image a theme value points to; themes differ in what paths are relative to."""
        if not value:
            return None
        value = value.removeprefix("file://")
        for base in (self.folder, self.folder / "backgrounds", self.folder / "Backgrounds"):
            if (base / value).is_file():
                return base / value
        return None

    def image_target(self, default):
        """(folder inside the theme, prefix the value needs) for a new image."""
        found = self.resolve(default)
        if found and found.is_relative_to(self.folder):
            folder = found.parent.relative_to(self.folder).as_posix()
            return folder, "" if "/" not in default else default.rsplit("/", 1)[0] + "/"
        return "backgrounds" if (self.folder / "backgrounds").is_dir() else ".", \
            "backgrounds/" if (self.folder / "backgrounds").is_dir() else ""


def themes():
    try:
        return [Theme(d) for d in sorted(THEMES.iterdir(), key=lambda d: d.name.casefold())
                if (d / "metadata.desktop").is_file()]
    except OSError:
        return []


def field_kind(key, default):
    """Guess how to edit a theme setting from its default value."""
    name = key.rsplit("/", 1)[-1].lower()
    if default.lower() in ("true", "false"):
        return "bool"
    if re.fullmatch(r"#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})", default):
        return "color"
    if default.lower().endswith(IMAGE_TYPES) or name in ("background", "wallpaper"):
        return "image"
    if re.fullmatch(r"-?\d{1,6}", default):
        return "int"
    if "font" in name and "size" not in name and "weight" not in name:
        return "font"
    return "text"


# ---------- lists for menus ----------
def users():
    return [u.pw_name for u in pwd.getpwall() if 1000 <= u.pw_uid < 60000
            and not u.pw_shell.endswith(("nologin", "false"))]


def sessions():
    found = set()
    for kind in ("wayland-sessions", "xsessions"):
        for base in ("/usr/share", "/usr/local/share"):
            found |= {p.name for p in Path(base, kind).glob("*.desktop")}
    return sorted(found)


def cursor_themes():
    return sorted({p.parent.name for p in Path("/usr/share/icons").glob("*/cursors")})


# ---------- requests to the root helper ----------
def check_value(value):
    if any(ord(c) < 32 for c in value):
        raise ValueError("Values must fit on one line.")
    if "#" in value:
        raise ValueError("SDDM treats “#” as the start of a comment, so settings can't contain it.")


def image_request(theme, default, source):
    """(helper request, value to store) for copying a picture into a theme.

    SDDM runs as its own user and usually cannot read your home folder.
    """
    source = Path(source)
    data = source.read_bytes()
    if len(data) > 40 * 1024 * 1024:
        raise ValueError("That picture is over 40 MB. Choose a smaller one.")
    folder, prefix = theme.image_target(default)
    name = f"studio-{hashlib.sha256(data).hexdigest()[:10]}{source.suffix.lower()}"
    return ({"op": "theme_image", "theme": theme.id, "folder": folder, "name": name,
             "data": base64.b64encode(data).decode()}, prefix + name)


def call_helper(requests):
    """Run the helper as root. Returns its message, raises RuntimeError on failure."""
    command = [str(HELPER)] if os.geteuid() == 0 else ["pkexec", str(HELPER)]
    try:
        done = subprocess.run(command, input=json.dumps(requests), text=True, capture_output=True)
    except FileNotFoundError as error:
        raise RuntimeError(f"{error.filename} is missing. Run the installer again.") from error
    if done.returncode in (126, 127) and command[0] == "pkexec":
        detail = done.stderr.strip()
        raise RuntimeError("Nothing was saved: administrator access was not granted." + (f"\n\n{detail}" if detail else ""))
    if done.returncode:
        raise RuntimeError(done.stderr.strip() or "The helper failed.")
    return done.stdout.strip()
