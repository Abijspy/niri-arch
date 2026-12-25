//! Reading and describing SDDM settings. Nothing in here writes system files:
//! all changes go through the small root helper, by way of pkexec.
use crate::settings::is_color;
use crate::system::{run_with, uid, Run};
use crate::Res;
use gtk::glib;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const OWN_CONF: &str = "/etc/sddm.conf.d/zz-sddm-studio.conf";
pub const MAIN_CONF: &str = "/etc/sddm.conf";
pub const THEMES: &str = "/usr/share/sddm/themes";
const HELPER: &str = "/usr/lib/sddm-studio/helper";

pub type Key = (String, String);
pub fn key(section: &str, name: &str) -> Key {
    (section.into(), name.into())
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Bool,
    Int,
    Text,
    Choice(&'static [&'static str]),
    Cursor,
    Font,
    User,
    Session,
}
use Kind::*;

pub struct Setting {
    pub page: &'static str,
    pub section: &'static str,
    pub key: &'static str,
    pub kind: Kind,
    pub default: &'static str,
    pub label: &'static str,
    pub help: &'static str,
}
const fn s(page: &'static str, section: &'static str, key: &'static str, kind: Kind, default: &'static str, label: &'static str, help: &'static str) -> Setting {
    Setting { page, section, key, kind, default, label, help }
}
pub static SCHEMA: &[Setting] = &[
    s("Login", "Users", "RememberLastUser", Bool, "true", "Remember the last user", "Preselects whoever logged in last."),
    s("Login", "Users", "RememberLastSession", Bool, "true", "Remember the last session", "Preselects the desktop used last time."),
    s("Login", "General", "Numlock", Choice(&["none", "on", "off"]), "none", "Num Lock at start", "“none” leaves it alone. Has no effect with automatic login."),
    s("Login", "General", "InputMethod", Text, "qtvirtualkeyboard", "Input method", "“qtvirtualkeyboard” enables the on-screen keyboard."),
    s("Login", "Autologin", "User", User, "", "Automatic login", "Anyone who starts this computer gets into this account without a password."),
    s("Login", "Autologin", "Session", Session, "", "Automatic login session", "Which desktop to start."),
    s("Login", "Autologin", "Relogin", Bool, "false", "Log in again after logout", "With automatic login on, logging out starts a new session at once."),
    s("Users", "Users", "HideUsers", Text, "", "Hidden users", "User names separated by commas."),
    s("Users", "Users", "HideShells", Text, "", "Hidden shells", "Accounts with these login shells are not listed."),
    s("Users", "Users", "MinimumUid", Int, "1000", "Lowest user ID shown", "Personal accounts normally start at 1000."),
    s("Users", "Users", "MaximumUid", Int, "60513", "Highest user ID shown", ""),
    s("Users", "Theme", "EnableAvatars", Bool, "true", "Show user pictures", ""),
    s("Users", "Theme", "DisableAvatarsThreshold", Int, "7", "Picture limit", "With more users than this, pictures are not loaded."),
    s("Users", "Users", "ReuseSession", Bool, "true", "Return to a running session", "Logging in twice reopens the first session instead of starting another."),
    s("Display", "General", "DisplayServer", Choice(&["x11", "x11-user", "wayland"]), "x11", "Display server", "What the login screen itself runs on. Your desktop session is not affected. SDDM calls wayland experimental, and it needs a compositor such as weston."),
    s("Display", "Wayland", "CompositorCommand", Text, "weston --shell=kiosk", "Wayland compositor", "Used only when the display server is wayland."),
    s("Display", "Theme", "CursorTheme", Cursor, "", "Cursor theme", ""),
    s("Display", "Theme", "CursorSize", Text, "", "Cursor size", "Usually 24. Empty uses the default."),
    s("Display", "Theme", "Font", Font, "", "Font", "Default font. Themes may choose their own."),
    s("Display", "X11", "EnableHiDPI", Bool, "true", "Scale on high-density screens (X11)", ""),
    s("Display", "Wayland", "EnableHiDPI", Bool, "true", "Scale on high-density screens (Wayland)", ""),
    s("Display", "General", "GreeterEnvironment", Text, "", "Environment variables", "For example QT_SCREEN_SCALE_FACTORS=1.5. Separate several with commas."),
    s("Display", "X11", "DisplayCommand", Text, "/usr/share/sddm/scripts/Xsetup", "X11 setup script", "Runs as root when the login screen starts, for example to arrange monitors with xrandr."),
    s("Advanced", "Theme", "FacesDir", Text, "/usr/share/sddm/faces", "User picture folder", ""),
    s("Advanced", "Users", "DefaultPath", Text, "/usr/local/sbin:/usr/local/bin:/usr/bin", "Default PATH", "Search path for new sessions."),
    s("Advanced", "X11", "ServerArguments", Text, "-nolisten tcp", "X server arguments", ""),
    s("Advanced", "X11", "SessionDir", Text, "/usr/local/share/xsessions,/usr/share/xsessions", "X11 session folders", ""),
    s("Advanced", "Wayland", "SessionDir", Text, "/usr/local/share/wayland-sessions,/usr/share/wayland-sessions", "Wayland session folders", ""),
    s("Advanced", "General", "HaltCommand", Text, "/usr/bin/systemctl poweroff", "Shut down command", "Runs as root."),
    s("Advanced", "General", "RebootCommand", Text, "/usr/bin/systemctl reboot", "Restart command", "Runs as root."),
];
/// None for a setting this app doesn't know.
pub fn default_of(k: &Key) -> Option<&'static str> {
    if *k == key("Theme", "Current") {
        return Some("");
    }
    SCHEMA.iter().find(|s| s.section == k.0 && s.key == k.1).map(|s| s.default)
}

// ---------- sddm.conf ----------
/// Parse like SDDM does: '#' starts a comment anywhere on the line.
pub fn parse_conf(text: &str) -> Vec<(Key, String)> {
    let mut section = "General".to_owned();
    let mut out: Vec<(Key, String)> = vec![];
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.to_owned();
        } else if let Some((k, v)) = line.split_once('=') {
            let k = (section.clone(), k.trim().to_owned());
            out.retain(|x| x.0 != k);
            out.push((k, v.trim().to_owned()));
        }
    }
    out
}
pub fn read_conf(path: &Path) -> Vec<(Key, String)> {
    parse_conf(&String::from_utf8_lossy(&fs::read(path).unwrap_or_default()))
}
/// Every file SDDM reads, in its order. Later files win.
pub fn conf_files() -> Vec<PathBuf> {
    let mut out = vec![];
    for folder in ["/usr/lib/sddm/sddm.conf.d", "/etc/sddm.conf.d"] {
        let mut inside: Vec<PathBuf> = fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).collect();
        inside.retain(|p| p.is_file() && !p.file_name().unwrap().to_string_lossy().starts_with('.'));
        inside.sort_by_key(|p| p.file_name().unwrap().to_string_lossy().to_lowercase());
        out.extend(inside);
    }
    if Path::new(MAIN_CONF).is_file() {
        out.push(MAIN_CONF.into());
    }
    out
}
/// The value in use, and the file that sets it.
pub fn effective() -> BTreeMap<Key, (String, PathBuf)> {
    let mut out = BTreeMap::new();
    for path in conf_files() {
        for (k, v) in read_conf(&path) {
            out.insert(k, (v, path.clone()));
        }
    }
    out
}
/// Settings that a file read after ours also sets.
pub fn overriders(items: &[Key]) -> Vec<(PathBuf, Key, String)> {
    let own = Path::new(OWN_CONF);
    let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let later = |p: &PathBuf| p == Path::new(MAIN_CONF) || (p.parent() == own.parent() && name(p) > name(own));
    let mut out = vec![];
    for path in conf_files().into_iter().filter(later) {
        out.extend(read_conf(&path).into_iter().filter(|(k, _)| items.contains(k)).map(|(k, v)| (path.clone(), k, v)));
    }
    out
}

// ---------- theme settings, in Qt's INI dialect ----------
fn unquote(value: &str) -> String {
    let value = value.trim();
    let Some(inner) = value.strip_prefix('"') else { return value.split(" ;").next().unwrap_or("").trim().to_owned() };
    let (mut out, mut escaped) = (String::new(), false);
    for c in inner.chars() {
        match c {
            _ if escaped => {
                if c != '"' && c != '\\' {
                    out.push('\\');
                }
                out.push(c);
                escaped = false;
            }
            '\\' => escaped = true,
            '"' => return out,
            _ => out.push(c),
        }
    }
    out
}
pub type Look = Vec<(String, String)>;
pub fn look_get<'a>(look: &'a Look, key: &str) -> Option<&'a str> {
    look.iter().find(|x| x.0 == key).map(|x| x.1.as_str())
}
pub fn look_set(look: &mut Look, key: &str, value: Option<&str>) {
    match (look.iter_mut().find(|x| x.0 == key), value) {
        (Some(old), Some(v)) => old.1 = v.into(),
        (None, Some(v)) => look.push((key.into(), v.into())),
        (_, None) => look.retain(|x| x.0 != key),
    }
}
/// "key", or "Section/key" outside [General], as Qt names them.
pub fn parse_look(text: &str) -> Look {
    let mut section = "General".to_owned();
    let mut out = vec![];
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with([';', '#']) {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.to_owned();
        } else if let Some((k, v)) = line.split_once('=') {
            let k = k.trim();
            look_set(&mut out, &if section == "General" { k.to_owned() } else { format!("{section}/{k}") }, Some(&unquote(v)));
        }
    }
    out
}
pub fn read_look(path: &Path) -> Look {
    parse_look(&String::from_utf8_lossy(&fs::read(path).unwrap_or_default()))
}
fn with_user(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".user");
    name.into()
}

#[derive(Clone, PartialEq, Debug)]
pub struct Theme {
    pub id: String,
    pub folder: PathBuf,
    pub name: String,
    pub about: String,
    pub qt6: bool,
    /// Path inside the theme's folder
    pub config: String,
    pub shot: Option<PathBuf>,
}
impl Theme {
    pub fn read(folder: &Path) -> Option<Theme> {
        let text = fs::read(folder.join("metadata.desktop")).ok()?;
        let info = parse_look(&String::from_utf8_lossy(&text));
        let get = |k: &str| look_get(&info, &format!("SddmGreeterTheme/{k}")).filter(|v| !v.is_empty()).map(str::to_owned);
        let id = folder.file_name()?.to_string_lossy().into_owned();
        Some(Theme {
            name: get("Name").unwrap_or(id.clone()),
            about: get("Description").unwrap_or_default(),
            qt6: get("QtVersion").as_deref() == Some("6"),
            config: get("ConfigFile").unwrap_or("theme.conf".into()),
            shot: get("Screenshot").or(get("Preview")).map(|s| folder.join(s)).filter(|p| p.is_file()),
            folder: folder.to_owned(),
            id,
        })
    }
    pub fn defaults(&self, config: &str) -> Look {
        read_look(&self.folder.join(config))
    }
    pub fn user(&self, config: &str) -> Look {
        read_look(&with_user(&self.folder.join(config)))
    }
    fn confs(&self, folder: &Path) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "conf")).collect();
        out.sort();
        out
    }
    /// Other config files next to the active one, as several popular themes ship.
    pub fn variants(&self) -> Vec<String> {
        let folder = self.folder.join(&self.config);
        let all = self.confs(folder.parent().unwrap_or(&self.folder));
        let names: Vec<String> = all.iter().filter_map(|p| Some(p.strip_prefix(&self.folder).ok()?.to_string_lossy().into_owned())).collect();
        if names.len() > 1 { names } else { vec![] }
    }
    pub fn presets(&self) -> Vec<(String, Look)> {
        self.confs(&self.folder.join("presets")).iter().map(|p| (p.file_stem().unwrap().to_string_lossy().into_owned(), read_look(p))).collect()
    }
    /// Labels, help and limits from the theme's studio.json, if it has one.
    pub fn notes(&self) -> Value {
        fs::read_to_string(self.folder.join("studio.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    /// Find the image a value points to; themes differ in what paths are relative to.
    pub fn resolve(&self, value: &str) -> Option<PathBuf> {
        let value = value.strip_prefix("file://").unwrap_or(value);
        if value.is_empty() {
            return None;
        }
        [self.folder.clone(), self.folder.join("backgrounds"), self.folder.join("Backgrounds")].into_iter().map(|b| b.join(value)).find(|p| p.is_file())
    }
    /// (folder inside the theme, prefix the value needs) for a new image
    fn image_place(&self, default: &str) -> (String, String) {
        if let Some(inside) = self.resolve(default).and_then(|p| Some(p.parent()?.strip_prefix(&self.folder).ok()?.to_string_lossy().into_owned())) {
            let prefix = default.rsplit_once('/').map(|p| format!("{}/", p.0)).unwrap_or_default();
            return (if inside.is_empty() { ".".into() } else { inside }, prefix);
        }
        if self.folder.join("backgrounds").is_dir() { ("backgrounds".into(), "backgrounds/".into()) } else { (".".into(), String::new()) }
    }
    /// (request for the helper, value to store, path inside the theme) for copying a picture
    /// into the theme. SDDM runs as its own user and usually can't read your home folder.
    pub fn image(&self, default: &str, source: &Path) -> Res<(Value, String, String)> {
        let (data, ending) = read_picture(source)?;
        let (folder, prefix) = self.image_place(default);
        let sum = glib::compute_checksum_for_data(glib::ChecksumType::Sha256, &data).unwrap_or_default();
        let name = format!("studio-{}.{ending}", &sum[..10]);
        let request = json!({ "op": "theme_image", "theme": self.id, "folder": folder, "name": name, "data": glib::base64_encode(&data).as_str() });
        Ok((request, format!("{prefix}{name}"), format!("{folder}/{name}")))
    }
}
fn read_picture(source: &Path) -> Res<(Vec<u8>, String)> {
    let ending = source.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let data = fs::read(source).map_err(|e| e.to_string())?;
    if data.len() > 40 * 1024 * 1024 {
        return Err("That picture is over 40 MB. Choose a smaller one.".into());
    }
    Ok((data, ending))
}
pub fn themes() -> Vec<Theme> {
    let mut out: Vec<Theme> = fs::read_dir(THEMES).into_iter().flatten().flatten().filter_map(|e| Theme::read(&e.path())).collect();
    out.sort_by_key(|t| t.name.to_lowercase());
    out
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Field {
    Bool,
    Color,
    Image,
    Int,
    Font,
    Text,
}
/// Guess how to edit a theme setting from its default value.
pub fn field(key: &str, default: &str) -> Field {
    let name = key.rsplit('/').next().unwrap_or(key).to_lowercase();
    let low = default.to_lowercase();
    if low == "true" || low == "false" {
        Field::Bool
    } else if is_color(default) || (default.len() == 9 && default.starts_with('#') && is_color(&default[..7])) {
        Field::Color
    } else if [".png", ".jpg", ".jpeg", ".webp"].iter().any(|e| low.ends_with(e)) || name == "background" || name == "wallpaper" {
        Field::Image
    } else if default.parse::<i64>().is_ok_and(|n| n.abs() < 1_000_000) {
        Field::Int
    } else if name.contains("font") && !name.contains("size") && !name.contains("weight") {
        Field::Font
    } else {
        Field::Text
    }
}

// ---------- the root helper ----------
pub fn check_value(value: &str) -> Res<()> {
    if value.chars().any(char::is_control) {
        return Err("Values must fit on one line.".into());
    }
    if value.contains('#') {
        return Err("SDDM treats “#” as the start of a comment, so settings can't contain it.".into());
    }
    Ok(())
}
pub fn config_request(values: &[(Key, String)]) -> Value {
    json!({ "op": "config", "values": values.iter().map(|((s, k), v)| json!([s, k, v])).collect::<Vec<_>>() })
}
pub fn look_request(theme: &str, look: &Look) -> Value {
    json!({ "op": "theme_config", "theme": theme, "values": look.iter().map(|(k, v)| (k.clone(), json!(v))).collect::<serde_json::Map<_, _>>() })
}
pub fn face_request(user: &str, picture: &Path) -> Res<Value> {
    let (data, ending) = read_picture(picture)?;
    Ok(json!({ "op": "face", "user": user, "name": format!("face.{ending}"), "data": glib::base64_encode(&data).as_str() }))
}
pub fn helper_installed() -> bool {
    Path::new(HELPER).is_file()
}
/// Run the helper as root and return its message.
pub fn call_helper(requests: &[Value]) -> Res<String> {
    if !helper_installed() {
        return Err("SDDM Studio's helper is missing. Run the installer again.".into());
    }
    let command: &[&str] = if uid() == 0 { &[HELPER] } else { &["pkexec", HELPER] };
    let text = serde_json::to_string(requests).unwrap();
    run_with(command, Run { input: Some(&text), seconds: 300, ..Run::default() }).map(|t| t.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_config() {
        let all = parse_conf("Numlock=on # why\n[Theme]\nCurrent = a\n#Font=x\nCurrent=b\n[Users]\nHideUsers=a, b\n");
        assert_eq!(all, [(key("General", "Numlock"), "on".into()), (key("Theme", "Current"), "b".into()), (key("Users", "HideUsers"), "a, b".into())]);
    }

    #[test]
    fn theme_config() {
        let look = parse_look("; x\n[General]\ndate=\"dddd, d \\\"MMMM\\\"\"\ncolor=\"#1e1e2e\"\nplain=a b ; note\n[Lock.Clock]\nformat = hh:mm\n");
        assert_eq!(look_get(&look, "date"), Some("dddd, d \"MMMM\""));
        assert_eq!(look_get(&look, "color"), Some("#1e1e2e"));
        assert_eq!(look_get(&look, "plain"), Some("a b"));
        assert_eq!(look_get(&look, "Lock.Clock/format"), Some("hh:mm"));
    }

    #[test]
    fn fields() {
        let all = [("a", "True", Field::Bool), ("c", "#fff000", Field::Color), ("c", "#80fff000", Field::Color), ("LockScreen/background", "x", Field::Image), ("n", "-15", Field::Int), ("font-family", "Inter", Field::Font), ("font-size", "x", Field::Text)];
        for (k, v, f) in all {
            assert_eq!(field(k, v), f, "{k}={v}");
        }
    }
}
