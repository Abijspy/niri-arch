//! Saved settings of Desktop Studio, and the files made from them.
//!
//! Every change is stored in ~/.config/niri-arch/studio.json. From it this module writes
//! small override files next to the shipped configs, which it never edits:
//!   niri/studio.kdl  waybar/studio.jsonc  waybar/studio.css  rofi/studio.rasi
//!   swayidle/config  niri-arch/studio.env  kitty/studio.conf
use crate::system::{self, config_dir, quiet, root, run, start, state_dir, uid};
use crate::Res;
use regex_lite::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Bool,
    Int(i64, i64),
    Text,
    Font,
    Cursor,
    Choice(&'static [&'static str]),
    /// A file in waybar/styles
    Style,
}
use Kind::*;

pub struct Setting {
    pub page: &'static str,
    pub group: &'static str,
    pub key: &'static str,
    pub kind: Kind,
    pub default: &'static str,
    pub label: &'static str,
    pub help: &'static str,
}
const fn s(page: &'static str, group: &'static str, key: &'static str, kind: Kind, default: &'static str, label: &'static str, help: &'static str) -> Setting {
    Setting { page, group, key, kind, default, label, help }
}

pub static SCHEMA: &[Setting] = &[
    s("Windows", "Layout", "gaps", Int(0, 80), "12", "Gap between windows", "In pixels."),
    s("Windows", "Layout", "column_width", Choice(&["one third", "half", "two thirds", "full"]), "half", "Width of new windows", ""),
    s("Windows", "Layout", "center", Choice(&["never", "when it doesn't fit", "always"]), "when it doesn't fit", "Center the focused column", ""),
    s("Windows", "Layout", "center_single", Bool, "true", "Center a window that is alone", ""),
    s("Windows", "Layout", "no_csd", Bool, "true", "Hide title bars", "Apps pick this up when they are reopened."),
    s("Windows", "Look", "radius", Int(0, 40), "14", "Corner radius", ""),
    s("Windows", "Look", "ring", Int(0, 12), "2", "Focus outline width", "0 turns the outline off."),
    s("Windows", "Look", "shadow", Bool, "true", "Shadows", ""),
    s("Windows", "Look", "inactive_opacity", Int(30, 100), "100", "Opacity of unfocused windows (%)", ""),
    s("Effects", "Blur", "blur", Bool, "true", "Blur behind the bar, menus and terminal", "Turn this off if animations stutter."),
    s("Effects", "Blur", "blur_passes", Int(1, 6), "3", "Blur strength", "Higher is smoother and costs more graphics power."),
    s("Effects", "Motion", "animations", Bool, "true", "Animations", ""),
    s("Effects", "Motion", "speed", Int(25, 400), "100", "Animation speed (%)", "200 is twice as fast."),
    s("Effects", "Motion", "overview_zoom", Int(10, 75), "50", "Workspace size in the overview (%)", ""),
    s("Effects", "Motion", "hot_corner", Bool, "true", "Open the overview from the top left corner", ""),
    s("Keyboard", "Layout", "layouts", Text, "", "Layouts", "Codes separated by commas, for example us,in. Empty uses the system layout. Mod+Alt+Space switches."),
    s("Keyboard", "Layout", "variants", Text, "", "Layout variants", "One per layout, separated by commas. For example “,hin-wx”."),
    s("Keyboard", "Layout", "xkb_options", Text, "", "Keyboard options", "For example caps:escape."),
    s("Keyboard", "Typing", "repeat_delay", Int(100, 2000), "300", "Delay before a held key repeats (ms)", ""),
    s("Keyboard", "Typing", "repeat_rate", Int(1, 100), "40", "Repeats per second", ""),
    s("Keyboard", "Typing", "numlock", Bool, "true", "Num Lock on at start", ""),
    s("Mouse and touchpad", "Touchpad", "tap", Bool, "true", "Tap to click", ""),
    s("Mouse and touchpad", "Touchpad", "tp_natural", Bool, "true", "Natural scrolling", ""),
    s("Mouse and touchpad", "Touchpad", "dwt", Bool, "true", "Ignore the touchpad while typing", ""),
    s("Mouse and touchpad", "Touchpad", "tp_speed", Int(-100, 100), "20", "Touchpad speed", "From -100 to 100."),
    s("Mouse and touchpad", "Mouse", "mouse_flat", Bool, "true", "Turn off mouse acceleration", ""),
    s("Mouse and touchpad", "Mouse", "mouse_natural", Bool, "false", "Natural scrolling with the wheel", ""),
    s("Mouse and touchpad", "Mouse", "mouse_speed", Int(-100, 100), "0", "Mouse speed", "From -100 to 100."),
    s("Mouse and touchpad", "Mouse", "focus_mouse", Bool, "true", "Focus the window under the pointer", ""),
    s("Mouse and touchpad", "Mouse", "warp", Bool, "true", "Move the pointer to the focused window", ""),
    s("Mouse and touchpad", "Cursor", "cursor_theme", Cursor, "Adwaita", "Cursor theme", ""),
    s("Mouse and touchpad", "Cursor", "cursor_size", Int(12, 96), "24", "Cursor size", ""),
    s("Mouse and touchpad", "Cursor", "cursor_hide", Bool, "true", "Hide the cursor while typing", ""),
    s("Power", "When you step away", "lock_after", Int(0, 600), "5", "Lock the screen after (minutes)", "0 means never."),
    s("Power", "When you step away", "screen_off_after", Int(0, 600), "6", "Turn the screen off after (minutes)", "0 means never."),
    s("Power", "When you step away", "sleep_after", Int(0, 600), "0", "Sleep after (minutes)", "0 means never."),
    s("Power", "When you step away", "lock_on_sleep", Bool, "true", "Lock the screen before sleeping", ""),
    s("Power", "When you step away", "power_key", Choice(&["sleep", "shut down"]), "sleep", "Power button", ""),
    s("Displays", "Night light", "night_light", Bool, "false", "Warmer colors at night", ""),
    s("Displays", "Night light", "night_temp", Int(1500, 6400), "4000", "Color temperature", "Lower is warmer. Daylight is 6500."),
    s("Displays", "Night light", "night_start", Text, "20:00", "Night light from", ""),
    s("Displays", "Night light", "night_end", Text, "07:00", "Night light until", ""),
    s("Dock", "Dock", "dock", Choice(&["off", "always", "hide until needed"]), "hide until needed", "Show the dock", "Hidden, it comes when you push the pointer to its edge, in the overview and on an empty workspace."),
    s("Dock", "Dock", "dock_edge", Choice(&["bottom", "left", "right"]), "bottom", "Edge of the screen", ""),
    s("Dock", "Dock", "dock_size", Int(24, 80), "40", "Icon size", ""),
    s("Dock", "Dock", "dock_opacity", Int(20, 100), "92", "Dock opacity (%)", ""),
    s("Dock", "Dock", "dock_running", Bool, "true", "Show open apps that aren't pinned", ""),
    s("Dock", "Dock", "dock_apps", Bool, "true", "Show the app launcher button", ""),
    s("Colors", "Wallpaper", "wall_every", Choice(&["never", "5 minutes", "15 minutes", "30 minutes", "1 hour", "3 hours"]), "never", "Change the wallpaper every", "Picks a random one from Pictures/Wallpapers and the included ones."),
    s("Screenshots", "Camera button on the bar", "shot_click", Choice(&["choose an area", "window", "whole screen", "menu"]), "choose an area", "When clicked", "A right-click always opens the menu."),
    s("Screenshots", "Pictures", "shot_folder", Text, "~/Pictures/Screenshots", "Save in", "A folder. ~ is your home folder."),
    s("Screenshots", "Pictures", "shot_pointer", Bool, "false", "Include the mouse pointer", "For the camera button. In the area picker, P switches it."),
    s("Clock and weather", "Calendar and clock", "week_start", Choice(&["monday", "saturday", "sunday"]), "monday", "First day of the week", ""),
    s("Clock and weather", "Calendar and clock", "week_numbers", Bool, "false", "Show week numbers", ""),
    s("Clock and weather", "Calendar and clock", "clock_24", Bool, "true", "24-hour time", "In the calendar, clocks and alarms. The bar has its own format under Waybar."),
    s("Clock and weather", "Calendar and clock", "remind", Int(0, 1440), "10", "Remind me before events (minutes)", "For events without a reminder of their own. 0 means never."),
    s("Clock and weather", "Weather", "weather_units", Choice(&["celsius", "fahrenheit"]), "celsius", "Temperature in", ""),
    s("Notifications", "Look", "noti_position", Choice(&["top right", "top center", "top left", "bottom right", "bottom center", "bottom left"]), "top right", "Position of notifications", ""),
    s("Notifications", "Look", "noti_timeout", Int(0, 120), "6", "Hide after (seconds)", "Urgent ones stay until you dismiss them. 0 keeps all of them."),
    s("Notifications", "Look", "noti_max", Int(1, 20), "5", "Most shown at once", ""),
    s("Notifications", "Look", "noti_width", Int(200, 800), "360", "Notification width", ""),
    s("Notifications", "Look", "noti_font_size", Int(8, 24), "11", "Notification text size", ""),
    s("Notifications", "Look", "noti_radius", Int(0, 40), "14", "Notification corner radius", ""),
    s("Terminal", "kitty", "term_font", Font, "JetBrainsMono Nerd Font", "Terminal font", "Use a monospace font."),
    s("Terminal", "kitty", "term_font_size", Int(6, 40), "12", "Terminal text size", ""),
    s("Terminal", "kitty", "term_opacity", Int(10, 100), "82", "Terminal opacity (%)", "New windows only."),
    s("Terminal", "kitty", "term_padding", Int(0, 60), "12", "Space around the text", ""),
    s("Terminal", "kitty", "term_cursor", Choice(&["beam", "block", "underline"]), "beam", "Cursor shape", ""),
    s("Terminal", "kitty", "term_scrollback", Int(0, 1_000_000), "10000", "Lines of history", ""),
    s("Privacy", "Clipboard and screen sharing", "clip_history", Bool, "true", "Remember what you copy", "Mod+Y opens the history."),
    s("Privacy", "Clipboard and screen sharing", "private_apps", Text, "", "Hide these apps from screen sharing", "App IDs separated by commas, for example org.telegram.desktop. Run niri msg windows to see them."),
    s("Waybar", "Shape", "bar_style", Style, "bar", "Bar style", "Mod+Ctrl+T switches it too. The settings below still count."),
    s("Waybar", "Shape", "bar_show", Choice(&["always", "only in the overview"]), "always", "Show the bar", "The overview opens with Mod+O or the top left corner. Mod+Ctrl+B hides the bar for now."),
    s("Waybar", "Shape", "bar_fold", Bool, "false", "Fold the system group", "Shows one icon. Pointing at it opens the rest."),
    s("Waybar", "Shape", "bar_position", Choice(&["top", "bottom"]), "top", "Bar position", ""),
    s("Waybar", "Shape", "bar_floating", Bool, "true", "Floating bar", "Off attaches it to the edge of the screen."),
    s("Waybar", "Shape", "bar_height", Int(24, 72), "38", "Bar height", ""),
    s("Waybar", "Shape", "bar_margin", Int(0, 60), "8", "Distance from the screen edge", "Only when floating."),
    s("Waybar", "Shape", "bar_side_margin", Int(0, 800), "12", "Distance from the sides", "Only when floating."),
    s("Waybar", "Shape", "bar_radius", Int(0, 40), "14", "Bar corner radius", "Only when floating."),
    s("Waybar", "Shape", "bar_opacity", Int(0, 100), "72", "Bar opacity (%)", ""),
    s("Waybar", "Text", "bar_font", Font, "Inter", "Bar font", ""),
    s("Waybar", "Text", "bar_font_size", Int(9, 24), "13", "Bar text size", ""),
    s("Waybar", "Text", "clock", Text, "%a %d %b   %H:%M", "Clock format", "%H:%M gives 21:05, %I:%M %p gives 09:05 PM, %a %d %b gives Fri 25 Dec."),
    s("Waybar", "Text", "title_length", Int(5, 200), "42", "Longest window title", "In characters."),
    s("Waybar", "Workspaces", "ws_style", Choice(&["numbers", "dots"]), "numbers", "Workspace style", ""),
    s("Waybar", "Workspaces", "ws_all", Bool, "false", "Show the workspaces of every monitor", ""),
    s("Rofi", "Shape", "rofi_position", Choice(&["center", "top"]), "center", "Launcher position", ""),
    s("Rofi", "Shape", "rofi_width", Int(300, 1800), "640", "Launcher width", ""),
    s("Rofi", "Shape", "rofi_lines", Int(1, 20), "7", "Rows", ""),
    s("Rofi", "Shape", "rofi_columns", Int(1, 6), "1", "Columns", ""),
    s("Rofi", "Shape", "rofi_radius", Int(0, 40), "18", "Launcher corner radius", ""),
    s("Rofi", "Shape", "rofi_opacity", Int(20, 100), "85", "Launcher opacity (%)", ""),
    s("Rofi", "Content", "rofi_font", Font, "Inter", "Launcher font", ""),
    s("Rofi", "Content", "rofi_font_size", Int(8, 28), "12", "Launcher text size", ""),
    s("Rofi", "Content", "rofi_icons", Bool, "true", "Show app icons", ""),
    s("Rofi", "Content", "rofi_icon_size", Int(12, 96), "28", "Icon size", ""),
    s("Rofi", "Content", "rofi_placeholder", Text, "Search", "Text in the empty search box", ""),
    s("Rofi", "Content", "rofi_tabs", Bool, "true", "Show the tabs at the bottom", "Apps, Run, Windows and Files. Ctrl+Tab switches either way."),
    s("Rofi", "Content", "rofi_matching", Choice(&["fuzzy", "normal", "prefix"]), "fuzzy", "Search method", "“fuzzy” finds Firefox when you type ffx."),
];

pub fn setting(key: &str) -> &'static Setting {
    SCHEMA.iter().find(|s| s.key == key).unwrap_or_else(|| panic!("unknown setting {key}"))
}

/// Waybar modules people can arrange, and what to call them
pub static MODULES: &[(&str, &str)] = &[
    ("custom/launcher", "App launcher"), ("niri/workspaces", "Workspaces"), ("niri/window", "Window title"), ("clock", "Clock"),
    ("custom/dnd", "Do not disturb"), ("mpris", "Now playing"), ("privacy", "Screen share and mic"), ("group/system", "System group"),
    ("group/devices", "Device group"), ("tray", "Tray icons"), ("idle_inhibitor", "Stay awake"), ("custom/power", "Power menu"),
    ("custom/updates", "Updates"), ("cpu", "Processor"), ("memory", "Memory"), ("temperature", "Heat warning"),
    ("niri/language", "Keyboard layout"), ("bluetooth", "Bluetooth"), ("network", "Network"), ("pulseaudio", "Volume"),
    ("backlight", "Brightness"), ("battery", "Battery"), ("custom/weather", "Weather"),
    ("custom/next", "Timer and next event"), ("custom/screenshot", "Screenshot"),
    ("group/tools", "Tools group"), ("group/links", "Pinned apps"), ("wlr/taskbar", "Open windows"), ("custom/clipboard", "Clipboard"),
    ("custom/wallpaper", "Wallpaper"), ("custom/style", "Bar style"), ("custom/mode", "Light or dark"), ("custom/keys", "Shortcuts"), ("custom/night", "Night light"),
    ("power-profiles-daemon", "Power mode"), ("custom/settings", "Settings"), ("disk", "Disk space"),
];
pub static AREAS: &[(&str, &str, &[&str])] = &[
    ("modules-left", "Left", &["custom/launcher", "niri/workspaces", "niri/window"]),
    ("modules-center", "Center", &["clock", "custom/weather", "custom/next", "custom/dnd"]),
    ("modules-right", "Right", &["mpris", "privacy", "group/tools", "group/system", "group/devices", "custom/screenshot", "tray", "idle_inhibitor", "custom/power"]),
    ("group/system", "System group", &["custom/updates", "cpu", "memory", "temperature"]),
    ("group/devices", "Device group", &["niri/language", "bluetooth", "network", "pulseaudio", "backlight", "battery"]),
    ("group/tools", "Tools group", &["custom/clipboard", "custom/wallpaper", "custom/style", "custom/mode", "custom/night", "power-profiles-daemon", "custom/keys", "custom/settings"]),
];
type Layout = (&'static str, &'static [(&'static str, &'static [&'static str])]);
/// Ready-made places for the modules
pub static LAYOUTS: &[Layout] = &[
    ("Standard", &[]),
    ("Workspaces in the middle", &[
        ("modules-left", &["custom/launcher", "clock", "custom/weather", "custom/next", "custom/dnd"]),
        ("modules-center", &["niri/workspaces"]),
    ]),
    ("Taskbar", &[
        ("modules-left", &["custom/launcher", "group/links", "wlr/taskbar"]),
        ("modules-center", &["niri/workspaces"]),
        ("modules-right", &["privacy", "group/tools", "group/system", "group/devices", "tray", "custom/screenshot", "custom/weather", "custom/next", "clock", "custom/dnd", "custom/power"]),
    ]),
    ("Minimal", &[
        ("modules-left", &["niri/workspaces"]),
        ("modules-center", &["clock"]),
        ("modules-right", &["privacy", "custom/next", "group/devices", "custom/power"]),
    ]),
];
/// Shipped bar styles: file, name, and whether the bar is drawn as separate pieces
pub static STYLES: &[(&str, &str, bool)] = &[
    ("bar", "One bar", false), ("islands", "Islands", true), ("bubbles", "Bubbles", true), ("outline", "Outline", true),
    ("blocks", "Color blocks", true), ("glass", "Glass", false), ("underline", "Underline", false), ("clear", "Clear", true),
];
/// The styles above, then your own: waybar/styles/my-*.css
pub fn styles() -> Vec<(String, String)> {
    let mut own: Vec<_> = fs::read_dir(config_dir().join("waybar/styles")).into_iter().flatten().flatten()
        .filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".css")?.to_owned()))
        .filter(|n| is_own_style(n))
        .map(|n| (n.clone(), n[3..4].to_uppercase() + &n[4..].replace(['-', '_'], " ")))
        .collect();
    own.sort();
    STYLES.iter().map(|s| (s.0.to_owned(), s.1.to_owned())).chain(own).collect()
}
fn is_own_style(name: &str) -> bool {
    name.len() > 3 && name.starts_with("my-") && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
}
/// The chosen style, if it still exists, and whether it has separate pieces
fn style(d: &Data) -> (String, bool) {
    let name = d.get("bar_style");
    if let Some(s) = STYLES.iter().find(|s| s.0 == name) {
        return (s.0.into(), s.2);
    }
    match fs::read_to_string(config_dir().join(format!("waybar/styles/{name}.css"))) {
        Ok(text) if is_own_style(name) => (name.into(), text.contains("nr:pieces")),
        _ => ("bar".into(), false),
    }
}
/// An app on the bar
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Link {
    pub name: String,
    /// Desktop file
    pub app: String,
    /// Picture file
    pub icon: String,
}
pub fn module_name(id: &str) -> &'static str {
    MODULES.iter().find(|m| m.0 == id).map(|m| m.1).unwrap_or("?")
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Screen {
    pub mode: String,
    pub scale: String,
    pub transform: String,
    pub position: Option<(i32, i32)>,
    pub vrr: bool,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Data {
    pub values: BTreeMap<String, String>,
    pub bar: BTreeMap<String, Vec<String>>,
    pub outputs: BTreeMap<String, Screen>,
    /// (keys, command)
    pub binds: Vec<(String, String)>,
    pub startup: Vec<String>,
    /// Apps pinned to the bar
    pub links: Vec<Link>,
    /// Apps pinned to the dock. None: the usual ones, until someone changes them
    pub dock: Option<Vec<Link>>,
}

impl Data {
    /// Is the module on the bar, directly or in a group that is?
    pub fn shows(&self, module: &str) -> bool {
        let top = |m: &str| AREAS[..3].iter().any(|a| self.area(a.0).iter().any(|x| x == m));
        top(module) || AREAS[3..].iter().any(|a| top(a.0) && self.area(a.0).iter().any(|x| x == module))
    }
    pub fn use_layout(&mut self, layout: &Layout) {
        for (area, _, _) in &AREAS[..3] {
            self.bar.remove(*area);
        }
        for (area, modules) in layout.1 {
            self.set_area(area, modules.iter().map(|m| m.to_string()).collect());
        }
    }
    pub fn get(&self, key: &str) -> &str {
        self.values.get(key).map(String::as_str).unwrap_or(setting(key).default)
    }
    pub fn set(&mut self, key: &str, value: &str) {
        if value == setting(key).default {
            self.values.remove(key);
        } else {
            self.values.insert(key.into(), value.into());
        }
    }
    pub fn area(&self, area: &str) -> Vec<String> {
        let default = AREAS.iter().find(|a| a.0 == area).map(|a| a.2).unwrap_or(&[]);
        self.bar.get(area).cloned().unwrap_or_else(|| default.iter().map(|m| m.to_string()).collect())
    }
    pub fn set_area(&mut self, area: &str, modules: Vec<String>) {
        if AREAS.iter().any(|a| a.0 == area && modules == a.2) {
            self.bar.remove(area);
        } else {
            self.bar.insert(area.into(), modules);
        }
    }
    fn on(&self, key: &str) -> bool {
        self.get(key) == "true"
    }
    fn number(&self, key: &str) -> Res<i64> {
        self.get(key).parse().map_err(|_| format!("“{}” must be a number.", setting(key).label))
    }
    fn percent(&self, key: &str) -> Res<String> {
        Ok(decimal(self.number(key)? as f64 / 100.0))
    }
    fn any(&self, keys: &[&str]) -> bool {
        keys.iter().any(|k| self.values.contains_key(*k))
    }
    /// Drop anything this version doesn't know.
    fn clean(mut self) -> Self {
        self.values.retain(|k, _| SCHEMA.iter().any(|s| s.key == k));
        self.bar.retain(|k, _| AREAS.iter().any(|a| a.0 == k));
        for list in self.bar.values_mut() {
            list.retain(|m| MODULES.iter().any(|x| x.0 == m));
        }
        self
    }
}

// ---------- writers ----------
/// Always with a decimal point, as niri's config wants.
fn decimal(n: f64) -> String {
    format!("{:?}", (n * 1000.0).round() / 1000.0)
}
/// A quoted string for KDL, CSS and rasi.
fn q(text: &str) -> Res<String> {
    if text.chars().any(char::is_control) {
        return Err("Text must fit on one line.".into());
    }
    Ok(format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"")))
}
fn flag(name: &str, on: bool) -> String {
    if on { name.into() } else { format!("{name} false") }
}
fn section(out: &mut Vec<String>, name: &str, rows: Vec<String>) {
    if !rows.is_empty() {
        out.push(format!("{name} {{"));
        out.extend(rows.into_iter().map(|r| format!("    {r}")));
        out.push("}".into());
    }
}

pub fn niri(d: &Data) -> Res<String> {
    let mut out = vec!["// Written by Desktop Studio. Your own settings belong in local.kdl, which wins over this file.".to_owned()];
    let set = |k: &str| d.values.contains_key(k);

    let mut rows = vec![];
    if set("gaps") {
        rows.push(format!("gaps {}", d.number("gaps")?));
    }
    if set("column_width") {
        let part = match d.get("column_width") { "one third" => "0.33333", "two thirds" => "0.66667", "full" => "1.0", _ => "0.5" };
        rows.push(format!("default-column-width {{ proportion {part}; }}"));
    }
    if set("center") {
        rows.push(format!("center-focused-column \"{}\"", match d.get("center") { "never" => "never", "always" => "always", _ => "on-overflow" }));
    }
    if set("center_single") {
        rows.push(flag("always-center-single-column", d.on("center_single")));
    }
    if set("ring") {
        let width = d.number("ring")?;
        rows.push(if width > 0 { format!("focus-ring {{ on; width {width}; }}") } else { "focus-ring { off; }".into() });
    }
    if set("shadow") {
        rows.push(format!("shadow {{ {}; }}", if d.on("shadow") { "on" } else { "off" }));
    }
    section(&mut out, "layout", rows);
    if set("no_csd") {
        out.push(flag("prefer-no-csd", d.on("no_csd")));
    }

    if set("shot_folder") {
        out.push(format!("screenshot-path {}", q(&format!("{}/%Y-%m-%d_%H-%M-%S.png", shot_folder(d)?.replace('%', "%%")))?));
    }
    // The calendar popup hangs from the clock, so it follows the bar
    if d.get("bar_position") == "bottom" {
        section(&mut out, "window-rule", vec!["match app-id=r#\"^io\\.github\\.abijspy\\.DesktopPanel$\"#".into(), "default-floating-position x=0 y=8 relative-to=\"bottom\"".into()]);
    }
    if set("radius") {
        section(&mut out, "window-rule", vec![format!("geometry-corner-radius {}", d.number("radius")?)]);
    }
    if set("inactive_opacity") {
        section(&mut out, "window-rule", vec!["match is-focused=false".into(), format!("opacity {}", d.percent("inactive_opacity")?)]);
    }
    if style(d).1 || d.get("bar_show") != "always" {
        // The blur would fill the gaps between the pieces, and stay behind when the bar hides
        section(&mut out, "layer-rule", vec!["match namespace=\"^waybar$\"".into(), "geometry-corner-radius 0".into(), "background-effect { blur false; }".into()]);
    } else if d.any(&["bar_radius", "bar_floating"]) {
        let radius = if d.on("bar_floating") { d.number("bar_radius")? } else { 0 };
        section(&mut out, "layer-rule", vec!["match namespace=\"^waybar$\"".into(), format!("geometry-corner-radius {radius}")]);
    }
    if set("rofi_radius") {
        section(&mut out, "layer-rule", vec!["match namespace=\"^rofi$\"".into(), format!("geometry-corner-radius {}", d.number("rofi_radius")?)]);
    }
    let private: Vec<String> = d.get("private_apps").split(',').map(str::trim).filter(|a| !a.is_empty()).map(regex_lite::escape).collect();
    if !private.is_empty() {
        section(&mut out, "window-rule", vec![format!("match app-id={}", q(&format!("^({})$", private.join("|")))?), "block-out-from \"screen-capture\"".into()]);
    }

    if !d.on("blur") {
        out.push("blur { off; }".into());
    } else if set("blur_passes") {
        out.push(format!("blur {{ passes {}; }}", d.number("blur_passes")?));
    }
    if !d.on("animations") {
        out.push("animations { off; }".into());
    } else if set("speed") {
        out.push(format!("animations {{ slowdown {}; }}", decimal(100.0 / d.number("speed")?.max(1) as f64)));
    }
    if set("overview_zoom") {
        out.push(format!("overview {{ zoom {}; }}", d.percent("overview_zoom")?));
    }
    if !d.on("hot_corner") {
        out.push("gestures { hot-corners { off; }; }".into());
    }

    let mut input = vec![];
    let mut keyboard = vec![];
    let mut xkb = vec![];
    for (key, name) in [("layouts", "layout"), ("variants", "variant"), ("xkb_options", "options")] {
        if !d.get(key).trim().is_empty() {
            xkb.push(format!("{name} {}", q(d.get(key).trim())?));
        }
    }
    if !xkb.is_empty() {
        keyboard.push(format!("xkb {{ {}; }}", xkb.join("; ")));
    }
    for (key, name) in [("repeat_delay", "repeat-delay"), ("repeat_rate", "repeat-rate")] {
        if set(key) {
            keyboard.push(format!("{name} {}", d.number(key)?));
        }
    }
    if set("numlock") {
        keyboard.push(flag("numlock", d.on("numlock")));
    }
    if !keyboard.is_empty() {
        input.push(format!("keyboard {{ {}; }}", keyboard.join("; ")));
    }
    // niri replaces these two sections as a whole, so they are always written in full.
    if d.any(&["tap", "tp_natural", "dwt", "tp_speed"]) {
        let mut parts: Vec<String> = [("tap", "tap"), ("dwt", "dwt"), ("tp_natural", "natural-scroll")].iter().filter(|p| d.on(p.0)).map(|p| p.1.into()).collect();
        parts.push(format!("accel-speed {}", d.percent("tp_speed")?));
        input.push(format!("touchpad {{ {}; }}", parts.join("; ")));
    }
    if d.any(&["mouse_flat", "mouse_natural", "mouse_speed"]) {
        let mut parts: Vec<String> = [("mouse_flat", "accel-profile \"flat\""), ("mouse_natural", "natural-scroll")].iter().filter(|p| d.on(p.0)).map(|p| p.1.into()).collect();
        parts.push(format!("accel-speed {}", d.percent("mouse_speed")?));
        input.push(format!("mouse {{ {}; }}", parts.join("; ")));
    }
    // Always written when on: niri has no "false" form for these two.
    if d.on("focus_mouse") {
        input.push("focus-follows-mouse max-scroll-amount=\"0%\"".into()); // never scrolls the view
    }
    if d.on("warp") {
        input.push("warp-mouse-to-focus".into());
    }
    if d.get("power_key") == "shut down" {
        input.push("disable-power-key-handling".into());
    }
    section(&mut out, "input", input);

    let mut cursor = vec![];
    if set("cursor_theme") {
        cursor.push(format!("xcursor-theme {}", q(d.get("cursor_theme"))?));
    }
    if set("cursor_size") {
        cursor.push(format!("xcursor-size {}", d.number("cursor_size")?));
    }
    if set("cursor_hide") {
        cursor.push(flag("hide-when-typing", d.on("cursor_hide")));
    }
    section(&mut out, "cursor", cursor);

    for (name, screen) in &d.outputs {
        let mut rows = vec![];
        if !screen.mode.is_empty() {
            rows.push(format!("mode {}", q(&screen.mode)?));
        }
        if !screen.scale.is_empty() {
            rows.push(format!("scale {}", decimal(screen.scale.parse().map_err(|_| "The scale must be a number.")?)));
        }
        if !screen.transform.is_empty() && screen.transform != "normal" {
            rows.push(format!("transform {}", q(&screen.transform)?));
        }
        if let Some((x, y)) = screen.position {
            rows.push(format!("position x={x} y={y}"));
        }
        if screen.vrr {
            rows.push("variable-refresh-rate on-demand=true".into());
        }
        section(&mut out, &format!("output {}", q(name)?), rows);
    }

    let keys_ok = Regex::new(r"^[A-Za-z0-9_+]+$").unwrap();
    let (mut binds, mut seen) = (vec![], BTreeSet::new());
    for (keys, command) in &d.binds {
        let (keys, command) = (keys.replace(' ', ""), command.trim());
        if keys.is_empty() && command.is_empty() {
            continue;
        }
        if keys.is_empty() || command.is_empty() {
            return Err("Every shortcut needs both keys and a command.".into());
        }
        if !keys_ok.is_match(&keys) {
            return Err(format!("“{keys}” isn't a key combination. Write it like Mod+G or Mod+Shift+F5."));
        }
        if !seen.insert(keys.to_lowercase()) {
            return Err(format!("{keys} is used twice."));
        }
        binds.push(format!("{keys} {{ spawn-sh {}; }}", q(command)?));
    }
    section(&mut out, "binds", binds);
    for command in d.startup.iter().map(|c| c.trim()).filter(|c| !c.is_empty()) {
        out.push(format!("spawn-sh-at-startup {}", q(command)?));
    }
    Ok(out.join("\n") + "\n")
}

pub fn waybar_json(d: &Data) -> Res<String> {
    let mut out = Map::new();
    let floating = d.on("bar_floating");
    if d.any(&["bar_position", "bar_margin", "bar_floating"]) {
        let edge = if floating { d.number("bar_margin")? } else { 0 };
        let top = d.get("bar_position") == "top";
        out.insert("position".into(), json!(d.get("bar_position")));
        out.insert("margin-top".into(), json!(if top { edge } else { 0 }));
        out.insert("margin-bottom".into(), json!(if top { 0 } else { edge }));
    }
    if d.any(&["bar_side_margin", "bar_floating"]) {
        let side = if floating { d.number("bar_side_margin")? } else { 0 };
        out.insert("margin-left".into(), json!(side));
        out.insert("margin-right".into(), json!(side));
    }
    if d.any(&["bar_height"]) {
        out.insert("height".into(), json!(d.number("bar_height")?));
    }
    if d.any(&["clock"]) {
        let text = d.get("clock");
        // Every % must start a code that the clock library knows, or Waybar would not start.
        let mut chars = text.chars();
        let mut valid = text.contains('%') && !text.contains(['{', '}']);
        while let Some(c) = chars.next() {
            if c == '%' {
                valid &= chars.next().is_some_and(|n| "aAbBcCdDeFgGhHIjmMnpPrRSTuUVwWxXyYzZ%".contains(n));
            }
        }
        if !valid {
            return Err("The clock format isn't valid. Use codes like %H:%M and %d %b.".into());
        }
        out.insert("clock".into(), json!({ "format": format!("{{:{text}}}") }));
    }
    if d.any(&["title_length"]) {
        out.insert("niri/window".into(), json!({ "max-length": d.number("title_length")? }));
    }
    if d.any(&["ws_style", "ws_all"]) {
        out.insert("niri/workspaces".into(), json!({ "format": if d.get("ws_style") == "dots" { "" } else { "{value}" }, "all-outputs": d.on("ws_all") }));
    }
    if d.get("bar_show") != "always" {
        // nr-bar shows it while the overview is open. It then floats above the windows.
        out.insert("start_hidden".into(), json!(true));
        out.insert("exclusive".into(), json!(false));
    }
    if d.on("bar_fold") {
        let mut inside = d.area("group/system");
        inside.insert(0, "custom/system".into());
        out.insert("group/system".into(), json!({ "modules": inside, "drawer": { "transition-duration": 250, "transition-left-to-right": false } }));
    }
    if d.links.len() > 12 {
        return Err("The bar has room for 12 pinned apps.".into());
    }
    let mut pinned = vec![];
    for (i, link) in d.links.iter().enumerate() {
        q(&link.name)?;
        let click = format!("gtk-launch '{}'", link.app.replace('\'', "'\\''"));
        let id = if link.icon.is_empty() { format!("custom/link{i}") } else { format!("image#link{i}") };
        let text = link.name.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('{', "{{").replace('}', "}}");
        out.insert(id.clone(), if link.icon.is_empty() {
            json!({ "format": text, "tooltip": false, "on-click": click })
        } else {
            json!({ "path": link.icon, "size": 18, "tooltip": false, "on-click": click })
        });
        pinned.push(id);
    }
    if !pinned.is_empty() {
        out.insert("group/links".into(), json!({ "modules": pinned }));
    }
    for (area, modules) in &d.bar {
        if area.starts_with("group/") {
            if modules.iter().any(|m| m.starts_with("group/")) {
                return Err("A group can't be inside another group.".into());
            }
            if !(area == "group/system" && d.on("bar_fold")) {
                out.insert(area.clone(), json!({ "modules": if area == "group/tools" { [vec!["custom/tools".to_owned()], modules.clone()].concat() } else { modules.clone() } }));
            }
        } else {
            out.insert(area.clone(), json!(modules));
        }
    }
    Ok(serde_json::to_string_pretty(&Value::Object(out)).unwrap() + "\n")
}

pub fn waybar_css(d: &Data) -> Res<String> {
    let mut out = vec!["/* Written by Desktop Studio. */".to_owned()];
    let (name, pieces) = style(d);
    if name != "bar" {
        out.push(format!("@import \"styles/{name}.css\";"));
    }
    if d.any(&["bar_font", "bar_font_size"]) {
        out.push(format!("* {{\n    font-family: {}, \"JetBrainsMono Nerd Font\", sans-serif;\n    font-size: {}px;\n}}", q(d.get("bar_font"))?, d.number("bar_font_size")?));
    }
    if d.any(&["bar_opacity"]) {
        out.push(format!("@define-color bar_fill alpha(@base, {});", d.percent("bar_opacity")?));
    }
    if d.any(&["bar_radius", "bar_floating"]) {
        let what = if pieces { "window#waybar .modules-left, window#waybar .modules-center, window#waybar .modules-right" } else { "window#waybar" };
        out.push(format!("{what} {{ border-radius: {}px; }}", if d.on("bar_floating") { d.number("bar_radius")? } else { 0 }));
    }
    if d.get("ws_style") == "dots" {
        out.push(
            "#workspaces { margin: 0 6px; }\n\
             #workspaces button { min-width: 8px; min-height: 8px; padding: 0; margin: 14px 4px; border-radius: 4px; background: @overlay; }\n\
             #workspaces button.empty { background: @surface; }\n#workspaces button.active { background: @subtext; }\n\
             #workspaces button.focused { padding: 0 10px; background: @accent; }\n#workspaces button.urgent { background: @red; }"
                .into(),
        );
    }
    Ok(out.join("\n") + "\n")
}

pub fn rofi(d: &Data) -> Res<String> {
    let mut out = vec!["// Written by Desktop Studio.".to_owned()];
    let mut config = vec![];
    if d.any(&["rofi_icons"]) {
        config.push(format!("show-icons: {};", d.on("rofi_icons")));
    }
    if d.any(&["rofi_matching"]) {
        config.push(format!("matching: {};", q(d.get("rofi_matching"))?));
    }
    if !config.is_empty() {
        out.push(format!("configuration {{ {} }}", config.join(" ")));
    }
    let mut window = vec![];
    if d.get("rofi_position") == "top" {
        window.push("location: north; anchor: north; y-offset: 12%;".to_owned());
    }
    if d.any(&["rofi_width"]) {
        window.push(format!("width: {}px;", d.number("rofi_width")?));
    }
    if d.any(&["rofi_radius"]) {
        window.push(format!("border-radius: {}px;", d.number("rofi_radius")?));
    }
    if !window.is_empty() {
        out.push(format!("window {{ {} }}", window.join(" ")));
    }
    if d.any(&["rofi_lines", "rofi_columns"]) {
        out.push(format!("listview {{ lines: {}; columns: {}; }}", d.number("rofi_lines")?, d.number("rofi_columns")?));
    }
    if d.any(&["rofi_font", "rofi_font_size"]) {
        let (name, size) = (d.get("rofi_font").trim(), d.number("rofi_font_size")?);
        out.push(format!("* {{ font: {}; }}\nprompt {{ font: {}; }}", q(&format!("{name} {size}"))?, q(&format!("{name} Bold {size}"))?));
    }
    if d.any(&["rofi_icon_size"]) {
        out.push(format!("element-icon {{ size: {}px; }}", d.number("rofi_icon_size")?));
    }
    if d.any(&["rofi_placeholder"]) {
        out.push(format!("entry {{ placeholder: {}; }}", q(d.get("rofi_placeholder"))?));
    }
    if !d.on("rofi_tabs") {
        out.push("mainbox { children: [ inputbar, message, listview ]; }".into());
    }
    Ok(out.join("\n") + "\n")
}

pub fn swayidle(d: &Data) -> Res<String> {
    let mut rows = vec![];
    for (key, action) in [
        ("lock_after", "'swaylock -f'"),
        ("screen_off_after", "'niri msg action power-off-monitors' resume 'niri msg action power-on-monitors'"),
        ("sleep_after", "'systemctl suspend'"),
    ] {
        let minutes = d.number(key)?;
        if minutes > 0 {
            rows.push(format!("timeout {} {action}", minutes * 60));
        }
    }
    if d.on("lock_on_sleep") {
        rows.push("before-sleep 'swaylock -f'".into());
    }
    rows.push("lock 'swaylock -f'".into());
    Ok(rows.join("\n") + "\n")
}

fn clock_time(text: &str) -> Res<String> {
    let parsed = text.trim().split_once(':').and_then(|(h, m)| Some((h.parse::<u32>().ok()?, m.parse::<u32>().ok().filter(|_| m.len() == 2)?)));
    match parsed {
        Some((h, m)) if h < 24 && m < 60 => Ok(format!("{h:02}:{m:02}")),
        _ => Err(format!("“{text}” isn't a time. Write it like 20:00.")),
    }
}

/// Without a slash at the end
fn shot_folder(d: &Data) -> Res<String> {
    let folder = d.get("shot_folder").trim().trim_end_matches('/');
    if !folder.starts_with("~/") && !folder.starts_with('/') || folder.chars().any(char::is_control) {
        return Err("The folder for screenshots must start with ~/ or /.".into());
    }
    Ok(folder.into())
}

pub fn rofi_alpha(d: &Data) -> Res<String> {
    Ok(format!("{:02x}", (d.number("rofi_opacity")? as f64 * 2.55).round() as u8))
}

/// Values for nr-theme's templates and for nr-session.
pub fn env(d: &Data) -> Res<String> {
    let rows = [
        ("rofi_alpha", rofi_alpha(d)?),
        ("noti_anchor", d.get("noti_position").replace(' ', "-")),
        ("noti_timeout", (d.number("noti_timeout")? * 1000).to_string()),
        ("noti_max", d.number("noti_max")?.to_string()),
        ("noti_width", d.number("noti_width")?.to_string()),
        ("noti_font_size", d.number("noti_font_size")?.to_string()),
        ("noti_radius", d.number("noti_radius")?.to_string()),
        ("night_light", d.get("night_light").into()),
        ("night_temp", d.number("night_temp")?.to_string()),
        ("night_start", clock_time(d.get("night_start"))?),
        ("night_end", clock_time(d.get("night_end"))?),
        ("clip_history", d.get("clip_history").into()),
        ("shot_click", d.get("shot_click").replace(' ', "-")),
        ("shot_pointer", d.get("shot_pointer").into()),
        ("shot_folder", shot_folder(d)?),
        ("dock", match d.get("dock") { "off" => "off", "always" => "always", _ => "hide" }.into()),
        ("bar_show", if d.get("bar_show") == "always" { "always" } else { "overview" }.into()),
        ("wall_every", match d.get("wall_every").split_once(' ') { Some((n, "minutes")) => n.parse::<i64>().unwrap_or(0), Some((n, _)) => n.parse::<i64>().unwrap_or(0) * 60, None => 0 }.to_string()),
    ];
    Ok(rows.iter().map(|(k, v)| format!("{k}={v}\n")).collect())
}

pub fn kitty(d: &Data) -> Res<String> {
    q(d.get("term_font"))?; // one line only
    Ok(format!(
        "# Written by Desktop Studio. Put your own settings in local.conf.\nfont_family {}\nfont_size {}\nbackground_opacity {}\nwindow_padding_width {}\ncursor_shape {}\nscrollback_lines {}\n",
        d.get("term_font"), d.number("term_font_size")?, d.percent("term_opacity")?, d.number("term_padding")?, d.get("term_cursor"), d.number("term_scrollback")?
    ))
}

pub fn files(d: &Data) -> Res<Vec<(&'static str, String)>> {
    Ok(vec![
        ("niri/studio.kdl", niri(d)?),
        ("waybar/studio.jsonc", waybar_json(d)?),
        ("waybar/studio.css", waybar_css(d)?),
        ("rofi/studio.rasi", rofi(d)?),
        ("swayidle/config", swayidle(d)?),
        ("niri-arch/studio.env", env(d)?),
        ("kitty/studio.conf", kitty(d)?),
    ])
}

// ---------- loading, saving and undo ----------
fn store() -> PathBuf {
    root().join("studio.json")
}
fn history_file() -> PathBuf {
    state_dir().join("niri-arch/studio-undo.json")
}
pub fn load() -> Data {
    fs::read_to_string(store()).ok().and_then(|t| serde_json::from_str::<Data>(&t).ok()).unwrap_or_default().clean()
}
fn history() -> Vec<Data> {
    fs::read_to_string(history_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}
pub fn can_undo() -> bool {
    !history().is_empty()
}

/// Replace a file in one step, so nothing ever reads half of it.
pub fn write(path: &Path, text: &str) -> Res<()> {
    let problem = |e: std::io::Error| format!("{} couldn't be written: {e}", path.display());
    let path = fs::canonicalize(path).unwrap_or(path.to_owned()); // keeps symlinked dotfiles intact
    let folder = path.parent().ok_or("No folder")?;
    fs::create_dir_all(folder).map_err(problem)?;
    let temp = folder.join(format!(".studio-{}", std::process::id()));
    fs::write(&temp, text).and_then(|_| fs::rename(&temp, &path)).map_err(|e| {
        let _ = fs::remove_file(&temp);
        problem(e)
    })
}

/// A private folder that is deleted again when it goes out of scope.
pub struct TempFolder(pub PathBuf);
impl TempFolder {
    pub fn new() -> Res<Self> {
        use std::os::unix::fs::DirBuilderExt;
        let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|d| d.is_dir()).unwrap_or(std::env::temp_dir());
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let path = base.join(format!("studio-{}-{stamp}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&path).map_err(|e| e.to_string())?;
        Ok(TempFolder(path))
    }
}
impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
pub fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else if entry.path().is_file() {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Let niri itself judge the result, on a copy of the config.
pub fn check_niri(text: &str) -> Res<()> {
    let from = config_dir().join("niri");
    if !system::have("niri") || !from.join("config.kdl").is_file() {
        return Ok(());
    }
    let temp = TempFolder::new()?;
    let copy = temp.0.join("niri");
    copy_folder(&from, &copy).and_then(|_| fs::write(copy.join("studio.kdl"), text)).map_err(|e| e.to_string())?;
    run(&["niri", "validate", "-c", &copy.join("config.kdl").to_string_lossy()]).map(|_| ()).map_err(|error| {
        let clean = Regex::new(r"\x1b\[[0-9;]*m").unwrap().replace_all(&error, "").replace(&*temp.0.to_string_lossy(), "~/.config");
        format!("niri doesn't accept these settings, so nothing was saved.\n\n{}", clean.trim())
    })
}

/// Check, write and reload. Changes nothing if a setting is wrong.
pub fn apply(data: &Data, remember: bool) -> Res<()> {
    let made = files(data)?;
    check_niri(&made[0].1)?;
    if remember {
        let mut old = history();
        old.push(load());
        let skip = old.len().saturating_sub(20);
        write(&history_file(), &serde_json::to_string(&old[skip..]).unwrap())?;
    }
    write(&store(), &(serde_json::to_string_pretty(data).unwrap() + "\n"))?;
    let mut changed = BTreeSet::new();
    for (name, text) in &made {
        let path = config_dir().join(name);
        if fs::read_to_string(&path).ok().as_ref() != Some(text) {
            write(&path, text)?;
            changed.insert(*name);
        }
    }

    // Reload what runs. niri watches its own files.
    let user = uid().to_string();
    let signal = |sig: &str, name: &str| drop(quiet(&["pkill", sig, "-x", "-u", &user, name]));
    let tool = |name: &str| root().join("bin").join(name).to_string_lossy().into_owned();
    let inside = std::env::var_os("NIRI_SOCKET").is_some();
    if changed.contains("niri-arch/studio.env") {
        if state_dir().join("niri-arch/theme").is_file() {
            quiet(&[tool("nr-theme").as_str(), "reload"]); // reloads Waybar and kitty too
        }
        if inside {
            quiet(&[tool("nr-session")]);
        }
    } else {
        if changed.iter().any(|n| n.starts_with("waybar/")) {
            start(&[tool("nr-bar").as_str(), "refresh"])?;
        }
        if changed.contains("kitty/studio.conf") {
            signal("-USR1", "kitty");
        }
    }
    if changed.contains("swayidle/config") && inside {
        signal("-TERM", "swayidle");
        start(&["swayidle", "-w"])?;
    }
    if data.any(&["cursor_theme", "cursor_size"]) {
        quiet(&["gsettings", "set", system::FACE, "cursor-theme", data.get("cursor_theme")]);
        quiet(&["gsettings", "set", system::FACE, "cursor-size", data.get("cursor_size")]);
    }
    Ok(())
}

/// Change one setting and apply it, for scripts and shortcuts.
pub fn set_one(key: &str, value: &str) -> Res<()> {
    let s = SCHEMA.iter().find(|s| s.key == key).ok_or(format!("There is no setting “{key}”."))?;
    let fine = match s.kind {
        Bool => ["true", "false"].contains(&value),
        Int(low, high) => value.parse::<i64>().is_ok_and(|n| (low..=high).contains(&n)),
        Choice(all) => all.contains(&value),
        Style => styles().iter().any(|x| x.0 == value),
        Text | Font | Cursor => true,
    };
    if !fine {
        return Err(format!("“{value}” isn't possible for “{}”.", s.label));
    }
    let mut data = load();
    data.set(key, value);
    apply(&data, true)
}

pub fn undo() -> Res<()> {
    let mut old = history();
    let last = old.pop().ok_or("There is nothing to undo.")?;
    apply(&last.clean(), false)?;
    write(&history_file(), &serde_json::to_string(&old).unwrap())
}

// ---------- facts about the desktop ----------
#[derive(Clone, PartialEq, Debug)]
pub struct Monitor {
    pub name: String,
    pub title: String,
    pub modes: Vec<String>,
    /// x, y, scale
    pub now: Option<(i64, i64, f64)>,
    pub vrr: bool,
}
pub fn monitors() -> Vec<Monitor> {
    let all: Value = serde_json::from_str(&quiet(&["niri", "msg", "--json", "outputs"])).unwrap_or_default();
    let mut out = vec![];
    for (name, o) in all.as_object().into_iter().flatten() {
        let title: Vec<&str> = ["make", "model"].iter().filter_map(|k| o[k].as_str()).filter(|t| *t != "Unknown").collect();
        let mut modes: Vec<String> = vec![];
        for m in o["modes"].as_array().into_iter().flatten() {
            let text = format!("{}x{}@{:.3}", m["width"], m["height"], m["refresh_rate"].as_f64().unwrap_or(0.0) / 1000.0);
            if !modes.contains(&text) {
                modes.push(text);
            }
        }
        let l = &o["logical"];
        let now = l["x"].as_i64().map(|x| (x, l["y"].as_i64().unwrap_or(0), l["scale"].as_f64().unwrap_or(1.0)));
        out.push(Monitor { name: name.clone(), title: title.join(" "), modes, now, vrr: o["vrr_supported"] == true });
    }
    out
}

pub fn focus_window(app_id: &str) {
    let all: Value = serde_json::from_str(&quiet(&["niri", "msg", "--json", "windows"])).unwrap_or_default();
    if let Some(w) = all.as_array().into_iter().flatten().find(|w| w["app_id"] == app_id) {
        quiet(&["niri", "msg", "action", "focus-window", "--id", &w["id"].to_string()]);
    }
}

pub fn cursor_themes() -> Vec<String> {
    let mut out = BTreeSet::from(["Adwaita".to_owned()]);
    for base in [PathBuf::from("/usr/share/icons"), system::data_home().join("icons"), system::home().join(".icons")] {
        for entry in fs::read_dir(base).into_iter().flatten().flatten() {
            if entry.path().join("cursors").is_dir() {
                out.insert(entry.file_name().to_string_lossy().into_owned());
            }
        }
    }
    out.into_iter().collect()
}

/// (action, keys) from binds.kdl, for reference
pub fn shipped_binds() -> Vec<(String, String)> {
    let text = fs::read_to_string(config_dir().join("niri/binds.kdl")).unwrap_or_default();
    let title = Regex::new(r#"hotkey-overlay-title="([^"]*)""#).unwrap();
    text.lines()
        .filter(|l| l.starts_with("    ") && !l.trim_start().starts_with("//"))
        .filter_map(|l| {
            let (keys, rest) = l.trim().split_once(' ')?;
            let action = rest.split_once('{')?.1.trim().trim_end_matches(['}', ' ', ';']);
            let name = title.captures(rest).map(|c| c[1].to_owned()).unwrap_or_else(|| {
                let plain = action.trim_start_matches("spawn ").replace("~/.config/niri-arch/bin/", "").replace("~/.local/bin/", "").replace('"', "").replace('-', " ");
                let mut chars = plain.chars();
                chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
            });
            Some((name, keys.to_owned()))
        })
        .collect()
}

// ---------- palettes ----------
pub type Palette = BTreeMap<String, String>;

pub fn read_palette(path: &Path) -> Palette {
    let text = fs::read_to_string(path).unwrap_or_default();
    text.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('=')).map(|(k, v)| (k.to_owned(), v.to_owned())).collect()
}
pub fn palettes() -> BTreeMap<String, Palette> {
    let folder = fs::read_dir(root().join("palettes")).into_iter().flatten().flatten().map(|e| e.path());
    folder.filter(|p| p.extension().is_some_and(|e| e == "conf")).filter_map(|p| Some((p.file_stem()?.to_string_lossy().into_owned(), read_palette(&p)))).collect()
}
pub fn current_palette() -> String {
    fs::read_to_string(state_dir().join("niri-arch/theme")).unwrap_or_default().trim().to_owned()
}
/// Is the desktop in light mode?
pub fn light() -> bool {
    fs::read_to_string(state_dir().join("niri-arch/mode")).is_ok_and(|t| t.trim() == "light")
}
/// The colors in use right now
pub fn active_palette() -> Palette {
    let folder = root().join("palettes");
    let file = format!("{}.conf", current_palette());
    let side = folder.join("light").join(&file);
    read_palette(&if light() && side.is_file() { side } else { folder.join(file) })
}
pub fn is_color(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text[1..].chars().all(|c| c.is_ascii_hexdigit())
}
/// Returns the short name the theme was saved under.
pub fn save_palette(name: &str, colors: &[(String, String)]) -> Res<String> {
    let words = Regex::new(r"[^a-z0-9]+").unwrap().replace_all(&name.to_lowercase(), "-").trim_matches('-').to_owned();
    if words.is_empty() || name.chars().any(char::is_control) {
        return Err("Give the theme a name with letters or numbers.".into());
    }
    // The prefix keeps shipped themes safe, and lets the installer keep these.
    let slug = if words.starts_with("my-") { words } else { format!("my-{words}") };
    let mut text = format!("name={name}\n");
    for (key, value) in colors {
        if !is_color(value) {
            return Err(format!("“{value}” isn't a color. Write it like #1e1e2e."));
        }
        text += &format!("{key}={value}\n");
    }
    write(&root().join(format!("palettes/{slug}.conf")), &text)?;
    Ok(slug)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(values: &[(&str, &str)]) -> Data {
        Data { values: values.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), ..Default::default() }
    }

    /// Other than the default, for every kind of setting.
    fn others(s: &Setting) -> Vec<String> {
        match s.kind {
            Bool => vec![if s.default == "true" { "false" } else { "true" }.into()],
            Int(low, high) => vec![low.to_string(), high.to_string()],
            Choice(all) => all.iter().map(|c| c.to_string()).collect(),
            Font => vec!["We\"ird \\ Font".into()],
            Cursor => vec!["Bibata".into()],
            Style => STYLES.iter().map(|s| s.0.into()).collect(),
            Text => vec![match s.key { "clock" => "%H:%M", "night_start" | "night_end" => "9:30", "shot_folder" => "~/My \"100%\" shots/", "layouts" => "us,in", _ => "a.b, c" }.into()],
        }
    }

    #[test]
    fn niri_accepts_every_setting() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../config/niri");
        if !system::have("niri") || !Path::new(folder).is_dir() {
            eprintln!("skipped: niri or the config folder is missing");
            return;
        }
        let check = |d: &Data, what: &str| {
            let made = files(d).unwrap();
            let temp = TempFolder::new().unwrap();
            copy_folder(Path::new(folder), &temp.0).unwrap();
            fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/../testdata/colors.kdl"), temp.0.join("colors.kdl")).unwrap();
            fs::write(temp.0.join("studio.kdl"), &made[0].1).unwrap();
            if let Err(e) = run(&["niri", "validate", "-c", &temp.0.join("config.kdl").to_string_lossy()]) {
                panic!("{what}: {e}\n{}", made[0].1);
            }
            serde_json::from_str::<Value>(&made[1].1).unwrap();
        };
        let mut all = Data::default();
        for s in SCHEMA {
            for value in others(s) {
                check(&with(&[(s.key, &value)]), &format!("{}={value}", s.key));
                all.values.insert(s.key.into(), value);
            }
        }
        all.outputs.insert("eDP-1".into(), Screen { mode: "1920x1080@60.000".into(), scale: "1.25".into(), transform: "90".into(), position: Some((-100, 0)), vrr: true });
        all.binds = vec![("Mod+T".into(), "notify-send \"hi \\ there\"".into()), ("Mod+Shift+F5".into(), "x".into())];
        all.startup = vec!["a 'b'".into()];
        check(&all, "everything at once");
    }

    #[test]
    fn bad_input_is_refused() {
        for (keys, command) in [("bad key!", "x"), ("Mod+G", ""), ("", "x")] {
            assert!(niri(&Data { binds: vec![(keys.into(), command.into())], ..Default::default() }).is_err());
        }
        let twice = vec![("Mod+G".to_owned(), "a".to_owned()), ("mod+g".into(), "b".into())];
        assert!(niri(&Data { binds: twice, ..Default::default() }).is_err());
        assert!(niri(&Data { startup: vec!["a\nbinds {}".into()], ..Default::default() }).is_err());
        for clock in ["%Q", "%", "{}", "plain", "%H {x}"] {
            assert!(waybar_json(&with(&[("clock", clock)])).is_err(), "{clock}");
        }
        for time in ["25:00", "7", "20:5", "20:00\nx=1", ""] {
            assert!(env(&with(&[("night_start", time)])).is_err(), "{time}");
        }
        for folder in ["", "x", "../x", "/a\nb"] {
            assert!(env(&with(&[("shot_folder", folder)])).is_err(), "{folder:?}");
        }
        assert!(kitty(&with(&[("term_font", "a\nallow_remote_control yes")])).is_err());
    }

    #[test]
    fn defaults_match_the_shipped_files() {
        let folder = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../config"));
        if folder.is_dir() {
            for (name, text) in files(&Data::default()).unwrap() {
                if !name.starts_with("waybar") && !name.starts_with("rofi") {
                    assert_eq!(fs::read_to_string(folder.join(name)).unwrap(), text, "{name}");
                }
            }
        }
    }

    #[test]
    fn the_bar() {
        let folder = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../config/waybar"));
        if folder.is_dir() {
            for s in &STYLES[1..] {
                assert!(folder.join(format!("styles/{}.css", s.0)).is_file(), "{}", s.0);
            }
            // Every module and default must exist in the shipped file
            let text: String = fs::read_to_string(folder.join("bar.jsonc")).unwrap().lines().filter(|l| !l.trim_start().starts_with("//")).map(|l| format!("{l}\n")).collect();
            let shipped: Value = serde_json::from_str(&text).unwrap();
            for (name, _) in MODULES {
                assert!(shipped.get(name).is_some(), "{name}");
            }
            for (area, _, modules) in AREAS {
                let mut list = if area.starts_with("group/") { shipped[area]["modules"].clone() } else { shipped[area].clone() };
                if *area == "group/tools" {
                    list.as_array_mut().unwrap().remove(0); // the handle
                }
                assert_eq!(list, json!(modules), "{area}");
            }
        }
        for (name, areas) in LAYOUTS {
            let known = areas.iter().all(|(a, list)| AREAS[..3].iter().any(|x| x.0 == *a) && list.iter().all(|m| MODULES.iter().any(|x| x.0 == *m)));
            let mut d = Data::default();
            d.use_layout(&(name, areas));
            let mut all: Vec<String> = AREAS[..3].iter().flat_map(|a| d.area(a.0)).collect();
            let count = all.len();
            all.sort();
            all.dedup();
            assert!(known && all.len() == count, "{name}: a module is unknown or there twice");
        }
        let link = |name: &str, icon: &str| Link { name: name.into(), app: "it's.desktop".into(), icon: icon.into() };
        let d = Data { links: vec![link("A&B {x}", ""), link("C", "/c.svg")], ..Default::default() };
        let v: Value = serde_json::from_str(&waybar_json(&d).unwrap()).unwrap();
        assert_eq!((v["custom/link0"]["format"].as_str(), v["image#link1"]["on-click"].as_str()), (Some("A&amp;B {{x}}"), Some("gtk-launch 'it'\\''s.desktop'")));
        assert_eq!(v["group/links"]["modules"], json!(["custom/link0", "image#link1"]));
        let mut d = with(&[("bar_fold", "true"), ("bar_style", "../../x"), ("wall_every", "3 hours")]);
        d.set_area("group/system", vec!["cpu".into()]);
        let v: Value = serde_json::from_str(&waybar_json(&d).unwrap()).unwrap();
        assert_eq!(v["group/system"]["modules"], json!(["custom/system", "cpu"]));
        assert!(!waybar_css(&d).unwrap().contains("import") && env(&d).unwrap().contains("wall_every=180\n"));
        assert!(Data::default().shows("battery") && !Data::default().shows("wlr/taskbar") && set_one("bar_style", "nope").is_err() && set_one("gaps", "900").is_err());
    }

    #[test]
    fn old_saves_still_load() {
        let text = r#"{"values":{"gaps":"18","gone":"1"},"bar":{"modules-left":["clock","nope"]},"outputs":{"eDP-1":{"mode":"1x1@60.000","position":[-1,2],"vrr":true}},"binds":[["Mod+G","gimp"]],"startup":["x"]}"#;
        let data = serde_json::from_str::<Data>(text).unwrap().clean();
        assert_eq!((data.get("gaps"), data.values.len()), ("18", 1));
        assert_eq!(data.bar["modules-left"], ["clock"]);
        assert_eq!(data.outputs["eDP-1"].position, Some((-1, 2)));
        assert_eq!(data.binds[0].1, "gimp");
    }
}
