//! The less common settings of niri, window rules and named workspaces.
//! Everything here ends up in niri/studio.kdl.
use crate::settings::{decimal, flag, is_color, q, section, Data};
use crate::Res;
use regex_lite::Regex;
use serde::{Deserialize, Serialize};

/// What to do with the windows of an app. Empty fields change nothing.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    pub app: String,
    /// Part of the title
    pub title: String,
    pub open: String,
    pub focus: String,
    pub place: String,
    pub workspace: String,
    pub monitor: String,
    /// Percent of the screen
    pub width: String,
    pub height: String,
    /// Pixels: from, to
    pub min_width: String,
    pub max_width: String,
    pub min_height: String,
    pub max_height: String,
    pub opacity: String,
    pub radius: String,
    pub scroll: String,
    pub blur: String,
    pub shadow: String,
    pub outline: String,
    pub tabs: String,
    pub vrr: String,
    pub hide: String,
    /// Leave out windows whose title contains this
    pub not_title: String,
    /// Only while the window is in this state
    pub only: String,
    /// What a blurred window shows: the wallpaper or everything behind it
    pub through: String,
    pub grain: String,
    pub color: String,
    pub clip: String,
    pub square: String,
    pub sway: String,
}
/// The same for bars, menus, notifications and other panels
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Panel {
    pub name: String,
    pub opacity: String,
    pub radius: String,
    pub blur: String,
    pub through: String,
    pub shadow: String,
    pub backdrop: String,
    pub sway: String,
    pub hide: String,
}
/// An app that gets see-through and blurred
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct BlurApp {
    pub app: String,
    pub name: String,
    pub opacity: i64,
    /// Show other windows behind it, not only the wallpaper
    pub all: bool,
}
impl Default for BlurApp {
    fn default() -> Self {
        BlurApp { app: String::new(), name: String::new(), opacity: 90, all: false }
    }
}
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Space {
    pub name: String,
    pub monitor: String,
}

pub const OPEN: &[(&str, &str)] = &[("", "As usual"), ("tiled", "Tiled"), ("floating", "Floating"), ("maximized", "Maximized column"), ("edges", "Maximized to the edges"), ("fullscreen", "Fullscreen")];
pub const YES_NO: &[(&str, &str)] = &[("", "As usual"), ("yes", "Yes"), ("no", "No")];
pub const PLACES: &[(&str, &str)] = &[("", "As usual"), ("top-left", "Top left"), ("top", "Top"), ("top-right", "Top right"), ("left", "Left"), ("right", "Right"), ("bottom-left", "Bottom left"), ("bottom", "Bottom"), ("bottom-right", "Bottom right")];
pub const THROUGH: &[(&str, &str)] = &[("", "As usual"), ("wallpaper", "The wallpaper (faster)"), ("all", "Everything behind it")];
/// (name, label, how niri asks for it)
pub const ONLY: &[(&str, &str, &str)] = &[
    ("", "Always", ""), ("focused", "While it has the focus", "is-focused=true"), ("unfocused", "While it doesn't have the focus", "is-focused=false"), ("floating", "While it floats", "is-floating=true"),
    ("tiled", "While it is tiled", "is-floating=false"), ("urgent", "While it wants attention", "is-urgent=true"), ("shared", "While it is shared on a call", "is-window-cast-target=true"), ("startup", "In the first minute after login", "at-startup=true"),
];
pub const HIDE: &[(&str, &str)] = &[("", "As usual"), ("screencast", "From screen sharing"), ("screen-capture", "From sharing and screenshots")];

fn within(text: &str, low: i64, high: i64, what: &str) -> Res<Option<i64>> {
    match text.trim() {
        "" => Ok(None),
        t => t.parse().ok().filter(|n| (low..=high).contains(n)).map(Some).ok_or(format!("“{t}” isn't possible for “{what}”. Use a number from {low} to {high}.")),
    }
}
fn percent(n: i64) -> String {
    decimal(n as f64 / 100.0)
}

fn rule(r: &Rule) -> Res<Vec<String>> {
    let mut find = vec![];
    if !r.app.trim().is_empty() {
        find.push(format!("app-id={}", q(&format!("^{}$", regex_lite::escape(r.app.trim())))?));
    }
    if !r.title.trim().is_empty() {
        find.push(format!("title={}", q(&regex_lite::escape(r.title.trim()))?));
    }
    if let Some(only) = ONLY[1..].iter().find(|o| o.0 == r.only) {
        find.push(only.2.into());
    }
    if find.is_empty() {
        return Err("Every window rule needs an app, a title or a state. Otherwise it would change all windows.".into());
    }
    let mut out = vec![format!("match {}", find.join(" "))];
    if !r.not_title.trim().is_empty() {
        out.push(format!("exclude title={}", q(&regex_lite::escape(r.not_title.trim()))?));
    }
    let mut row = |text: String| out.push(text);
    match r.open.as_str() {
        "tiled" => row("open-floating false".into()),
        "floating" => row("open-floating true".into()),
        "maximized" => row("open-maximized true".into()),
        "edges" => row("open-maximized-to-edges true".into()),
        "fullscreen" => row("open-fullscreen true".into()),
        _ => {}
    }
    if PLACES[1..].iter().any(|p| p.0 == r.place) {
        row(format!("default-floating-position x=16 y=16 relative-to=\"{}\"", r.place));
    }
    for (text, name) in [(&r.workspace, "open-on-workspace"), (&r.monitor, "open-on-output")] {
        if !text.trim().is_empty() {
            row(format!("{name} {}", q(text.trim())?));
        }
    }
    for (text, name, what) in [(&r.width, "default-column-width", "Width"), (&r.height, "default-window-height", "Height")] {
        if let Some(n) = within(text, 5, 100, what)? {
            row(format!("{name} {{ proportion {}; }}", percent(n)));
        }
    }
    for (text, name) in [(&r.min_width, "min-width"), (&r.max_width, "max-width"), (&r.min_height, "min-height"), (&r.max_height, "max-height")] {
        if let Some(n) = within(text, 1, 65535, &name.replace('-', " "))? {
            row(format!("{name} {n}"));
        }
    }
    if let Some(n) = within(&r.opacity, 5, 100, "Opacity")? {
        row(format!("opacity {}", percent(n)));
    }
    if let Some(n) = within(&r.radius, 0, 100, "Corner radius")? {
        row(format!("geometry-corner-radius {n}"));
    }
    if let Some(n) = within(&r.scroll, 5, 1000, "Scroll speed")? {
        row(format!("scroll-factor {}", percent(n)));
    }
    for (text, name) in [(&r.focus, "open-focused"), (&r.vrr, "variable-refresh-rate")] {
        if !text.is_empty() {
            row(format!("{name} {}", text == "yes"));
        }
    }
    let effect = effect(&r.blur, &r.through, &r.grain, &r.color)?;
    if !effect.is_empty() {
        row(effect);
    }
    for (text, name) in [(&r.clip, "clip-to-geometry"), (&r.square, "tiled-state"), (&r.sway, "baba-is-float")] {
        if !text.is_empty() {
            row(format!("{name} {}", text == "yes"));
        }
    }
    for (text, name) in [(&r.shadow, "shadow"), (&r.outline, "focus-ring")] {
        if !text.is_empty() {
            row(format!("{name} {{ {}; }}", if text == "yes" { "on" } else { "off" }));
        }
    }
    if !r.tabs.is_empty() {
        row(format!("default-column-display \"{}\"", if r.tabs == "yes" { "tabbed" } else { "normal" }));
    }
    if HIDE[1..].iter().any(|h| h.0 == r.hide) {
        row(format!("block-out-from \"{}\"", r.hide));
    }
    Ok(out)
}

fn effect(blur: &str, through: &str, grain: &str, color: &str) -> Res<String> {
    let mut parts = vec![];
    if !blur.is_empty() {
        parts.push(format!("blur {};", blur == "yes"));
    }
    if !through.is_empty() {
        parts.push(format!("xray {};", through == "wallpaper"));
    }
    for (text, name, high, what) in [(grain, "noise", 100, "Grain"), (color, "saturation", 1000, "Color strength")] {
        if let Some(n) = within(text, 0, high, what)? {
            parts.push(format!("{name} {};", percent(n)));
        }
    }
    Ok(if parts.is_empty() { String::new() } else { format!("background-effect {{ {} }}", parts.join(" ")) })
}
fn panel(r: &Panel) -> Res<Vec<String>> {
    if r.name.trim().is_empty() {
        return Err("Every panel rule needs the name of a panel.".into());
    }
    let mut out = vec![format!("match namespace={}", q(&format!("^{}$", regex_lite::escape(r.name.trim())))?)];
    if let Some(n) = within(&r.opacity, 5, 100, "Opacity")? {
        out.push(format!("opacity {}", percent(n)));
    }
    if let Some(n) = within(&r.radius, 0, 100, "Corner radius")? {
        out.push(format!("geometry-corner-radius {n}"));
    }
    out.extend(Some(effect(&r.blur, &r.through, "", "")?).filter(|e| !e.is_empty()));
    if !r.shadow.is_empty() {
        out.push(format!("shadow {{ {}; }}", if r.shadow == "yes" { "on" } else { "off" }));
    }
    for (text, name) in [(&r.backdrop, "place-within-backdrop"), (&r.sway, "baba-is-float")] {
        if !text.is_empty() {
            out.push(format!("{name} {}", text == "yes"));
        }
    }
    if HIDE[1..].iter().any(|h| h.0 == r.hide) {
        out.push(format!("block-out-from \"{}\"", r.hide));
    }
    Ok(out)
}
/// Numbers for the monitor from cvt or gtf, with or without the "Modeline" in front
pub fn modeline(text: &str) -> Res<String> {
    let text = text.trim();
    let text = Regex::new(r#"^(?i:modeline)\s+"[^"]*"\s+"#).unwrap().replace(text, "").into_owned();
    let words: Vec<&str> = text.split_whitespace().map(|w| w.trim_matches('"')).collect();
    let sync = |w: &str, name: &str| w.len() == name.len() + 1 && w.starts_with(['+', '-']) && w[1..].eq_ignore_ascii_case(name);
    let fine = words.len() == 11 && words[0].parse::<f64>().is_ok_and(|n| n > 0.0) && words[1..9].iter().all(|n| n.parse::<u16>().is_ok()) && sync(words[9], "hsync") && sync(words[10], "vsync");
    if !fine {
        return Err("The modeline must look like the output of cvt: a clock, eight numbers, then -hsync +vsync.".into());
    }
    Ok(format!("modeline {} \"{}\" \"{}\"", words[..9].join(" "), words[9].to_lowercase(), words[10].to_lowercase()))
}
/// Resolution and rate that the monitor doesn't offer by itself
pub fn custom_mode(text: &str) -> Res<String> {
    let text = text.trim().replace(' ', "");
    if !Regex::new(r"^\d{2,5}x\d{2,5}@\d{1,3}(\.\d{1,3})?$").unwrap().is_match(&text) {
        return Err(format!("“{text}” isn't a resolution with a refresh rate. Write it like 1920x1080@75."));
    }
    Ok(format!("mode custom=true \"{text}\""))
}

/// The settings of one kind of pointer, always complete, because niri replaces the whole section.
fn pointer(d: &Data, prefix: &str) -> Res<String> {
    let key = |name: &str| format!("{prefix}_{name}");
    let has = |name: &str| crate::settings::SCHEMA.iter().any(|s| s.key == key(name));
    let mut parts: Vec<String> = vec![];
    for (name, word) in [
        ("off", "off"), ("tap", "tap"), ("dwt", "dwt"), ("dwtp", "dwtp"), ("natural", "natural-scroll"), ("draglock", "drag-lock"), ("left", "left-handed"),
        ("middle", "middle-emulation"), ("external", "disabled-on-external-mouse"), ("lock", "scroll-button-lock"),
    ] {
        if has(name) && d.on(&key(name)) {
            parts.push(word.into());
        }
    }
    if has("drag") && !d.on(&key("drag")) {
        parts.push("drag false".into());
    }
    parts.push(format!("accel-speed {}", d.percent(&key("speed"))?));
    if d.on(&key("flat")) {
        parts.push("accel-profile \"flat\"".into());
    }
    if has("click") {
        match d.get(&key("click")) { "by finger count" => parts.push("click-method \"clickfinger\"".into()), "by area" => parts.push("click-method \"button-areas\"".into()), _ => {} }
    }
    if has("tapmap") && d.get(&key("tapmap")) == "middle, right" {
        parts.push("tap-button-map \"left-middle-right\"".into());
    }
    let method = match d.get(&key("scroll")) { "two fingers" => "two-finger", "edge" => "edge", "holding a button" => "on-button-down", "off" => "no-scroll", _ => "" };
    if !method.is_empty() {
        parts.push(format!("scroll-method \"{method}\""));
    }
    if method == "on-button-down" {
        // Numbers from linux/input-event-codes.h
        let button = match d.get(&key("button")) { "right" => 273, "back" => 278, "forward" => 277, "side" => 275, "extra" => 276, _ => 274 };
        parts.push(format!("scroll-button {button}"));
    }
    if has("factor") && (d.number(&key("factor"))?, d.number(&key("sideways"))?) != (100, 100) {
        parts.push(format!("scroll-factor vertical={} horizontal={}", d.percent(&key("factor"))?, d.percent(&key("sideways"))?));
    }
    Ok(parts.join("; "))
}

/// Changed settings whose names begin like this
fn touched(d: &Data, prefix: &str) -> bool {
    d.values.keys().any(|k| k.starts_with(prefix) && k[prefix.len()..].starts_with('_'))
}

pub fn input(d: &Data, input: &mut Vec<String>, keyboard: &mut Vec<String>, xkb: &mut Vec<String>) -> Res<()> {
    if !d.get("kb_model").trim().is_empty() {
        xkb.push(format!("model {}", q(d.get("kb_model").trim())?));
    }
    if !d.get("kb_file").trim().is_empty() {
        xkb.push(format!("file {}", q(d.get("kb_file").trim())?));
    }
    if d.any(&["kb_track"]) {
        keyboard.push(format!("track-layout \"{}\"", if d.get("kb_track") == "each window" { "window" } else { "global" }));
    }
    for (prefix, name) in [("tp", "touchpad"), ("mouse", "mouse"), ("point", "trackpoint"), ("ball", "trackball")] {
        if touched(d, prefix) {
            input.push(format!("{name} {{ {}; }}", pointer(d, prefix)?));
        }
    }
    for (prefix, name) in [("pen", "tablet"), ("touch", "touch")] {
        if touched(d, prefix) {
            let mut parts = vec![];
            if d.on(&format!("{prefix}_off")) {
                parts.push("off".to_owned());
            }
            if prefix == "pen" && d.on("pen_left") {
                parts.push("left-handed".into());
            }
            let matrix = d.get(&format!("{prefix}_matrix")).trim();
            if !matrix.is_empty() {
                let numbers: Vec<f64> = matrix.split([' ', ',']).filter(|w| !w.is_empty()).map(|w| w.parse()).collect::<Result<_, _>>().map_err(|_| "The calibration takes six numbers.")?;
                if numbers.len() != 6 {
                    return Err("The calibration takes six numbers.".into());
                }
                parts.push(format!("calibration-matrix {}", numbers.iter().map(|n| decimal(*n)).collect::<Vec<_>>().join(" ")));
            }
            match d.get(&format!("{prefix}_map")).trim() {
                "" => {}
                "focused" if prefix == "pen" => parts.push("map-to-focused-output".into()),
                monitor => parts.push(format!("map-to-output {}", q(monitor)?)),
            }
            if !parts.is_empty() {
                input.push(format!("{name} {{ {}; }}", parts.join("; ")));
            }
        }
    }
    // Always written when on: niri has no "false" form for these two.
    if d.on("focus_mouse") {
        input.push(format!("focus-follows-mouse max-scroll-amount=\"{}%\"", d.number("focus_scroll")?));
    }
    if d.on("warp") {
        input.push(match d.get("warp_mode") { "to its middle" => "warp-mouse-to-focus mode=\"center-xy\"", "always to its middle" => "warp-mouse-to-focus mode=\"center-xy-always\"", _ => "warp-mouse-to-focus" }.into());
    }
    if d.any(&["ws_back"]) {
        input.push(flag("workspace-auto-back-and-forth", d.on("ws_back")));
    }
    if d.any(&["mod_key"]) {
        input.push(format!("mod-key \"{}\"", d.get("mod_key")));
    }
    Ok(())
}

fn sizes(text: &str, what: &str) -> Res<String> {
    let mut out = vec![];
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let n: f64 = part.trim_end_matches('%').trim().parse().map_err(|_| format!("“{part}” isn't a percentage for “{what}”."))?;
        if !(1.0..=100.0).contains(&n) {
            return Err(format!("“{what}” takes percentages from 1 to 100."));
        }
        out.push(format!("proportion {:?};", (n * 1000.0).round() / 100_000.0));
    }
    if out.is_empty() { Err(format!("“{what}” needs at least one size.")) } else { Ok(out.join(" ")) }
}
/// A color setting. Empty means the theme's.
fn color<'a>(d: &'a Data, key: &str) -> Res<Option<&'a str>> {
    match d.get(key).trim() {
        "" => Ok(None),
        c if is_color(c) => Ok(Some(c)),
        c => Err(format!("“{c}” isn't a color. Write it like #cba6f7.")),
    }
}

pub fn layout(d: &Data, rows: &mut Vec<String>) -> Res<()> {
    if d.any(&["preset_widths"]) {
        rows.push(format!("preset-column-widths {{ {} }}", sizes(d.get("preset_widths"), "Widths to cycle through")?));
    }
    if d.any(&["preset_heights"]) {
        rows.push(format!("preset-window-heights {{ {} }}", sizes(d.get("preset_heights"), "Heights to cycle through")?));
    }
    if d.any(&["new_tabbed"]) {
        rows.push(format!("default-column-display \"{}\"", if d.on("new_tabbed") { "tabbed" } else { "normal" }));
    }
    if d.any(&["ws_empty_top"]) {
        rows.push(flag("empty-workspace-above-first", d.on("ws_empty_top")));
    }
    if touched(d, "strut") {
        let side = |s: &str| d.number(&format!("strut_{s}")).map(|n| format!("{s} {n};"));
        rows.push(format!("struts {{ {} {} {} {} }}", side("left")?, side("right")?, side("top")?, side("bottom")?));
    }
    // Colors: a plain one replaces the gradient of the theme
    let (ring, idle) = (color(d, "ring_color")?, color(d, "ring_idle")?);
    let mut parts = vec![];
    if d.any(&["ring"]) {
        parts.push(match d.number("ring")? { 0 => "off;".to_owned(), n => format!("on; width {n};") });
    }
    // One color is plain, two make a gradient
    let paint = |name: &str, one: Option<&str>, two: Option<&str>| -> Res<Option<String>> {
        match (one, two) {
            (None, None) => Ok(None),
            (None, Some(_)) => Err("A gradient needs its first color too. Choose it in Windows > Look.".into()),
            (Some(a), None) => Ok(Some(format!("{name}-color \"{a}\";"))),
            (Some(a), Some(b)) => Ok(Some(format!(
                "{name}-gradient from=\"{a}\" to=\"{b}\" angle={} relative-to=\"{}\" in=\"{}\";", d.number("ring_angle")?,
                if d.get("ring_span") == "each window" { "window" } else { "workspace-view" }, d.get("ring_blend")
            ))),
        }
    };
    let colors: Vec<String> = [paint("active", ring, color(d, "ring2_color")?)?, paint("inactive", idle, color(d, "idle2_color")?)?].into_iter().flatten().collect();
    parts.extend(colors.iter().cloned());
    if !parts.is_empty() {
        rows.push(format!("focus-ring {{ {} }}", parts.join(" ")));
    }
    if d.any(&["border"]) {
        rows.push(match d.number("border")? {
            0 => "border { off; }".into(),
            n => format!("border {{ on; width {n}; {}{}{} }}", if ring.is_none() { "active-color \"#808080\"; " } else { "" }, if idle.is_none() { "inactive-color \"#50505080\"; " } else { "" }, colors.join(" ")),
        });
    }
    if !d.on("shadow") {
        rows.push("shadow { off; }".into());
    } else if d.any(&["shadow_soft", "shadow_spread", "shadow_x", "shadow_y", "shadow_dark", "shadow_behind"]) {
        rows.push(format!(
            "shadow {{ softness {}; spread {}; offset x={} y={}; color \"#000000{:02x}\"; draw-behind-window {}; }}",
            d.number("shadow_soft")?, d.number("shadow_spread")?, d.number("shadow_x")?, d.number("shadow_y")?, (d.number("shadow_dark")? as f64 * 2.55).round() as u8, d.on("shadow_behind")
        ));
    }
    if touched(d, "tabs") {
        rows.push(if !d.on("tabs_on") {
            "tab-indicator { off; }".into()
        } else {
            format!(
                "tab-indicator {{ on; {}; {}; gap {}; width {}; length total-proportion={}; position \"{}\"; gaps-between-tabs {}; corner-radius {}; {}}}",
                flag("hide-when-single-tab", d.on("tabs_single")), flag("place-within-column", d.on("tabs_inside")), d.number("tabs_gap")?, d.number("tabs_width")?, d.percent("tabs_length")?, d.get("tabs_side"), d.number("tabs_between")?, d.number("tabs_radius")?,
                [("tabs_color", "active-color"), ("tabs_idle_color", "inactive-color")].iter().map(|(k, n)| Ok(color(d, k)?.map(|c| format!("{n} \"{c}\"; ")).unwrap_or_default())).collect::<Res<String>>()?
            )
        });
    }
    let hint = color(d, "hint_color")?.map(|c| format!(" color \"{c}80\";")).unwrap_or_default();
    if d.any(&["insert_hint"]) || !hint.is_empty() {
        rows.push(format!("insert-hint {{ {};{hint} }}", if d.on("insert_hint") { "on" } else { "off" }));
    }
    Ok(())
}

/// (setting, niri's name, usual spring as damping and stiffness)
const ANIMATIONS: &[(&str, &str, Option<(f64, i64)>)] = &[
    ("anim_workspace", "workspace-switch", Some((0.9, 800))), ("anim_open", "window-open", None), ("anim_close", "window-close", None),
    ("anim_scroll", "horizontal-view-movement", Some((0.9, 750))), ("anim_move", "window-movement", Some((0.9, 750))), ("anim_resize", "window-resize", Some((1.0, 800))),
    ("anim_overview", "overview-open-close", Some((0.95, 700))), ("anim_shot", "screenshot-ui-open", None), ("anim_switcher", "recent-windows-close", None),
    ("anim_notice", "config-notification-open-close", None),
];

/// Own drawings for windows that open, close and change size. They get the progress from 0 to 1.
const LOOKS: &[(&str, &str, &str)] = &[
    ("open", "rise", "vec4 open_color(vec3 c, vec3 size) {
    float p = niri_clamped_progress;
    c.y -= (1.0 - p) * 0.12;
    if (c.x < 0.0 || c.x > 1.0 || c.y < 0.0 || c.y > 1.0) return vec4(0.0);
    return texture2D(niri_tex, (niri_geo_to_tex * c).st) * p;
}"),
    ("open", "dissolve", "float grain(vec2 v) { return fract(sin(dot(v, vec2(12.9898, 78.233)) + niri_random_seed) * 43758.5453); }
vec4 open_color(vec3 c, vec3 size) {
    float p = niri_clamped_progress;
    if (c.x < 0.0 || c.x > 1.0 || c.y < 0.0 || c.y > 1.0) return vec4(0.0);
    vec4 color = texture2D(niri_tex, (niri_geo_to_tex * c).st);
    float n = grain(floor(c.xy * size.xy / 10.0));
    return color * smoothstep(n - 0.15, n + 0.05, p * 1.2 - 0.05);
}"),
    ("open", "unroll", "vec4 open_color(vec3 c, vec3 size) {
    float p = niri_clamped_progress;
    if (c.x < 0.0 || c.x > 1.0 || c.y < 0.0 || c.y > p) return vec4(0.0);
    float edge = smoothstep(0.0, 0.08, p - c.y + (p >= 1.0 ? 1.0 : 0.0));
    return texture2D(niri_tex, (niri_geo_to_tex * c).st) * edge;
}"),
    ("close", "fall", "vec4 close_color(vec3 c, vec3 size) {
    float p = niri_clamped_progress;
    c.y -= p * p * 0.35;
    if (c.x < 0.0 || c.x > 1.0 || c.y < 0.0 || c.y > 1.0) return vec4(0.0);
    return texture2D(niri_tex, (niri_geo_to_tex * c).st) * (1.0 - p);
}"),
    ("close", "dissolve", "float grain(vec2 v) { return fract(sin(dot(v, vec2(12.9898, 78.233)) + niri_random_seed) * 43758.5453); }
vec4 close_color(vec3 c, vec3 size) {
    float p = niri_clamped_progress;
    if (c.x < 0.0 || c.x > 1.0 || c.y < 0.0 || c.y > 1.0) return vec4(0.0);
    vec4 color = texture2D(niri_tex, (niri_geo_to_tex * c).st);
    float n = grain(floor(c.xy * size.xy / 10.0));
    return color * (1.0 - smoothstep(n - 0.15, n + 0.05, p * 1.2 - 0.05));
}"),
    ("close", "roll up", "vec4 close_color(vec3 c, vec3 size) {
    float left = 1.0 - niri_clamped_progress;
    if (c.x < 0.0 || c.x > 1.0 || c.y < 0.0 || c.y > left) return vec4(0.0);
    return texture2D(niri_tex, (niri_geo_to_tex * c).st) * smoothstep(0.0, 0.08, left - c.y);
}"),
];
/// Text for KDL that may contain anything
fn raw(text: &str) -> String {
    let mut marks = "#".to_owned();
    while text.contains(&format!("\"{marks}")) {
        marks.push('#');
    }
    format!("r{marks}\"{text}\"{marks}")
}
fn look(d: &Data, what: &str) -> Res<String> {
    let key = |k: &str| format!("anim_{what}_{k}");
    let chosen = d.get(&key("look"));
    let code = match chosen {
        "own file" => {
            let file = d.get(&key("file")).trim();
            let path = match file.strip_prefix("~/") { Some(rest) => crate::system::home().join(rest), None => file.into() };
            let text = std::fs::read_to_string(&path).map_err(|e| format!("The shader “{file}” can't be read: {e}"))?;
            if !text.contains(&format!("{what}_color")) || text.len() > 200_000 {
                return Err(format!("“{file}” isn't a niri shader for this. It must contain a function called {what}_color."));
            }
            Some(text)
        }
        name => LOOKS.iter().find(|l| l.0 == what && l.1 == name).map(|l| l.2.to_owned()),
    };
    let mut parts = vec![];
    if what != "resize" && (code.is_some() || d.any(&[&key("ms"), &key("curve")])) {
        parts.push(format!("duration-ms {}; curve \"{}\";", d.number(&key("ms"))?, d.get(&key("curve"))));
    }
    if what == "resize" && code.is_some() {
        parts.push("spring damping-ratio=1.0 stiffness=800 epsilon=0.0001;".into());
    }
    parts.extend(code.map(|c| format!("custom-shader {};", raw(&c))));
    Ok(parts.join(" "))
}

/// Switches of niri's debug section
const DEBUG: &[&str] = &[
    "keep-laptop-panel-on-when-lid-is-closed", "honor-xdg-activation-with-invalid-serial", "strict-new-window-focus-policy", "deactivate-unfocused-windows", "disable-cursor-plane", "disable-direct-scanout",
    "enable-overlay-planes", "restrict-primary-scanout-to-matching-format", "keep-max-bpc-unchanged", "wait-for-frame-completion-before-queueing", "emulate-zero-presentation-time", "skip-cursor-only-updates-during-vrr",
    "disable-resize-throttling", "disable-transactions", "disable-monitor-names", "force-disable-connectors-on-resume", "force-pipewire-invalid-modifier", "dbus-interfaces-in-non-session-instances",
];

pub fn rest(d: &Data, out: &mut Vec<String>) -> Res<()> {
    if d.on("animations") {
        let mut rows = vec![];
        if d.any(&["speed"]) {
            rows.push(format!("slowdown {}", decimal(100.0 / d.number("speed")?.max(1) as f64)));
        }
        for (key, name, spring) in ANIMATIONS {
            let look = match *name { "window-open" => look(d, "open")?, "window-close" => look(d, "close")?, "window-resize" => look(d, "resize")?, _ => String::new() };
            if !d.on(key) {
                rows.push(format!("{name} {{ off; }}"));
            } else if !look.is_empty() {
                rows.push(format!("{name} {{ {look} }}"));
            } else if let (Some((damping, stiff)), true) = (spring, d.any(&["anim_feel"])) {
                let (damping, stiff) = match d.get("anim_feel") { "bouncy" => (0.6, *stiff), "crisp" => (1.0, stiff * 2), "calm" => (1.0, stiff / 2), _ => (*damping, *stiff) };
                rows.push(format!("{name} {{ spring damping-ratio={damping:?} stiffness={stiff} epsilon=0.0001; }}"));
            }
        }
        section(out, "animations", rows);
    } else {
        out.push("animations { off; }".into());
    }

    if !d.on("blur") {
        out.push("blur { off; }".into());
    } else {
        let mut rows = vec![];
        if d.any(&["blur_passes"]) {
            rows.push(format!("passes {}", d.number("blur_passes")?));
        }
        if d.any(&["blur_offset"]) {
            rows.push(format!("offset {}", decimal(d.number("blur_offset")? as f64 / 10.0)));
        }
        for (key, name) in [("blur_noise", "noise"), ("blur_color", "saturation")] {
            if d.any(&[key]) {
                rows.push(format!("{name} {}", d.percent(key)?));
            }
        }
        section(out, "blur", rows);
    }

    let mut rows = vec![];
    if d.any(&["overview_zoom"]) {
        rows.push(format!("zoom {}", d.percent("overview_zoom")?));
    }
    if let Some(c) = color(d, "ov_color")? {
        rows.push(format!("backdrop-color \"{c}\""));
    }
    if d.any(&["ov_shadow"]) {
        rows.push(if d.on("ov_shadow") { "workspace-shadow { on; softness 40; spread 10; offset x=0 y=10; color \"#00000070\"; }".into() } else { "workspace-shadow { off; }".into() });
    }
    section(out, "overview", rows);
    if d.get("ov_wall") == "one color" {
        // Without the wallpaper behind the workspaces, niri's own color shows
        section(out, "layer-rule", vec!["match namespace=\"^wallpaper$\"".into(), "opacity 0.0".into()]);
    }

    let mut rows = vec![];
    if d.any(&["hot_corner", "hot_tr", "hot_bl", "hot_br"]) {
        let on: Vec<&str> = [("hot_corner", "top-left"), ("hot_tr", "top-right"), ("hot_bl", "bottom-left"), ("hot_br", "bottom-right")].iter().filter(|c| d.on(c.0)).map(|c| c.1).collect();
        rows.push(format!("hot-corners {{ {}; }}", if on.is_empty() { "off".into() } else { on.join("; ") }));
    }
    if touched(d, "drag") {
        rows.push(format!("dnd-edge-view-scroll {{ trigger-width {}; delay-ms {}; max-speed {}; }}", d.number("drag_edge")?, d.number("drag_delay")?, d.number("drag_speed")?));
        rows.push(format!("dnd-edge-workspace-switch {{ trigger-height {}; delay-ms {}; max-speed {}; }}", d.number("drag_edge")?, d.number("drag_delay")?, d.number("drag_speed")?));
    }
    section(out, "gestures", rows);

    if touched(d, "alt") {
        section(out, "recent-windows", if d.on("alt_on") {
            vec![
                "on".into(), format!("open-delay-ms {}", d.number("alt_delay")?), format!("highlight {{ padding {}; corner-radius {}; }}", d.number("alt_padding")?, d.number("alt_radius")?),
                format!("previews {{ max-height {}; max-scale {}; }}", d.number("alt_height")?, d.percent("alt_scale")?),
            ]
        } else {
            vec!["off".into()]
        });
    }

    if d.any(&["mid_paste"]) {
        out.push(format!("clipboard {{ {}; }}", flag("disable-primary", !d.on("mid_paste"))));
    }
    let mut rows = vec![];
    if d.any(&["keys_at_login"]) {
        rows.push(flag("skip-at-startup", !d.on("keys_at_login")));
    }
    if d.any(&["keys_unbound"]) {
        rows.push(flag("hide-not-bound", !d.on("keys_unbound")));
    }
    section(out, "hotkey-overlay", rows);
    if d.any(&["config_notice"]) {
        out.push(format!("config-notification {{ {}; }}", flag("disable-failed", !d.on("config_notice"))));
    }
    let path = d.get("x11_path").trim();
    if d.any(&["x11"]) || !path.is_empty() {
        let path = if path.is_empty() { String::new() } else { format!(" path {};", q(path)?) };
        out.push(format!("xwayland-satellite {{ {};{path} }}", if d.on("x11") { "on" } else { "off" }));
    }
    let mut rows: Vec<String> = DEBUG.iter().filter(|name| d.on(&name.replace('-', "_"))).map(|n| n.to_string()).collect();
    if d.get("preview_render") != "off" {
        rows.push(format!("preview-render \"{}\"", d.get("preview_render").replace("as in screen sharing", "screencast").replace("as in screenshots", "screen-capture")));
    }
    if !d.get("render_device").trim().is_empty() {
        rows.push(format!("render-drm-device {}", q(d.get("render_device").trim())?));
    }
    for device in d.get("ignored_devices").split(',').map(str::trim).filter(|p| !p.is_empty()) {
        rows.push(format!("ignore-drm-device {}", q(device)?));
    }
    section(out, "debug", rows);
    let mut rows = vec![];
    for (key, name) in [("lid_close", "lid-close"), ("lid_open", "lid-open"), ("tablet_on", "tablet-mode-on"), ("tablet_off", "tablet-mode-off")] {
        if !d.get(key).trim().is_empty() {
            rows.push(format!("{name} {{ spawn \"sh\" \"-c\" {}; }}", q(d.get(key).trim())?));
        }
    }
    section(out, "switch-events", rows);

    let name_ok = Regex::new(r"^[A-Za-z_][A-Za-z0-9_]*$").unwrap();
    let mut rows = vec![];
    for (name, value) in d.env.iter().filter(|e| !(e.0.trim().is_empty() && e.1.trim().is_empty())) {
        if !name_ok.is_match(name.trim()) {
            return Err(format!("“{name}” isn't a name for an environment variable. Use letters, digits and _."));
        }
        rows.push(format!("{} {}", name.trim(), if value.is_empty() { "null".into() } else { q(value)? }));
    }
    section(out, "environment", rows);

    let mut seen = vec![];
    for s in d.spaces.iter().filter(|s| !s.name.trim().is_empty()) {
        let name = s.name.trim().to_lowercase();
        if seen.contains(&name) {
            return Err(format!("There are two workspaces called “{}”.", s.name.trim()));
        }
        seen.push(name);
        let monitor = if s.monitor.trim().is_empty() { String::new() } else { format!(" {{ open-on-output {}; }}", q(s.monitor.trim())?) };
        out.push(format!("workspace {}{monitor}", q(s.name.trim())?));
    }
    if !d.on("blur_terminals") {
        section(out, "window-rule", vec!["match app-id=r#\"^(kitty|Alacritty|foot|com\\.mitchellh\\.ghostty)$\"#".into(), "background-effect { blur false; }".into()]);
    }
    for b in d.blur_apps.iter().filter(|b| !b.app.trim().is_empty()) {
        // Apps don't agree on capital letters in their own names
        let mut rows = vec![format!("match app-id={}", q(&format!("(?i)^{}$", regex_lite::escape(b.app.trim())))?)];
        rows.push(format!("opacity {}", percent(b.opacity.clamp(5, 100))));
        rows.push(format!("background-effect {{ blur true; xray {}; }}", !b.all));
        rows.push("draw-border-with-background false".into());
        section(out, "window-rule", rows);
    }
    for r in d.panels.iter().filter(|r| **r != Panel::default()) {
        section(out, "layer-rule", panel(r)?);
    }
    for r in d.rules.iter().filter(|r| **r != Rule::default()) {
        section(out, "window-rule", rule(r)?);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitor_numbers() {
        let cvt = r#"Modeline "1920x1080_60.00"  173.00  1920 2048 2248 2576  1080 1083 1088 1120 -hsync +vsync"#;
        assert_eq!(modeline(cvt).unwrap(), r#"modeline 173.00 1920 2048 2248 2576 1080 1083 1088 1120 "-hsync" "+vsync""#);
        for bad in ["", "173 1920", "173.00 1920 2048 2248 2576 1080 1083 1088 1120 hsync vsync", "x 1 2 3 4 5 6 7 8 -hsync +vsync", "173.00 1920 2048 2248 99999 1080 1083 1088 1120 -hsync +vsync"] {
            assert!(modeline(bad).is_err(), "{bad}");
        }
        assert_eq!(custom_mode(" 1920x1080 @ 75.5 ").unwrap(), r#"mode custom=true "1920x1080@75.5""#);
        assert!(custom_mode("1920x1080").is_err() && custom_mode("1x1@60\"; x").is_err());
    }

    #[test]
    fn raw_text() {
        assert_eq!(raw("a\"b"), "r#\"a\"b\"#");
        assert_eq!(raw("a\"#b"), "r##\"a\"#b\"##");
    }
}
