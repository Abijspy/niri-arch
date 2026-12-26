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
    if find.is_empty() {
        return Err("Every window rule needs an app or a title. Otherwise it would change all windows.".into());
    }
    let mut out = vec![format!("match {}", find.join(" "))];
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
    if !r.blur.is_empty() {
        row(format!("background-effect {{ blur {}; }}", r.blur == "yes"));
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
    if has("factor") && d.number(&key("factor"))? != 100 {
        parts.push(format!("scroll-factor {}", d.percent(&key("factor"))?));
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
    parts.extend(ring.map(|c| format!("active-color \"{c}\";")));
    parts.extend(idle.map(|c| format!("inactive-color \"{c}\";")));
    if !parts.is_empty() {
        rows.push(format!("focus-ring {{ {} }}", parts.join(" ")));
    }
    if d.any(&["border"]) {
        rows.push(match d.number("border")? {
            0 => "border { off; }".into(),
            n => format!("border {{ on; width {n}; active-color \"{}\"; inactive-color \"{}\"; }}", ring.unwrap_or("#808080"), idle.unwrap_or("#50505080")),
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
                "tab-indicator {{ on; {}; {}; gap {}; width {}; length total-proportion={}; position \"{}\"; gaps-between-tabs {}; corner-radius {}; }}",
                flag("hide-when-single-tab", d.on("tabs_single")), flag("place-within-column", d.on("tabs_inside")), d.number("tabs_gap")?, d.number("tabs_width")?, d.percent("tabs_length")?, d.get("tabs_side"), d.number("tabs_between")?, d.number("tabs_radius")?
            )
        });
    }
    if d.any(&["insert_hint"]) {
        rows.push(format!("insert-hint {{ {}; }}", if d.on("insert_hint") { "on" } else { "off" }));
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

pub fn rest(d: &Data, out: &mut Vec<String>) -> Res<()> {
    if d.on("animations") {
        let mut rows = vec![];
        if d.any(&["speed"]) {
            rows.push(format!("slowdown {}", decimal(100.0 / d.number("speed")?.max(1) as f64)));
        }
        for (key, name, spring) in ANIMATIONS {
            if !d.on(key) {
                rows.push(format!("{name} {{ off; }}"));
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
    if d.any(&["x11"]) {
        out.push(format!("xwayland-satellite {{ {}; }}", if d.on("x11") { "on" } else { "off" }));
    }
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
    for r in d.rules.iter().filter(|r| **r != Rule::default()) {
        section(out, "window-rule", rule(r)?);
    }
    Ok(())
}
