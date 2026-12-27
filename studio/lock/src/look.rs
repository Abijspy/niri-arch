//! What the lock screen looks like: the settings of the login theme, so that both match.
use gtk::{gdk, gdk_pixbuf::Pixbuf, glib};
use std::path::{Path, PathBuf};
use studio::sddm::{look_get, parse_look, Look, Theme, THEMES};
use studio::settings::Data;
use studio::system::{home, state_dir};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Side {
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug)]
pub struct Style {
    pub base: gdk::RGBA,
    pub surface: gdk::RGBA,
    pub ink: gdk::RGBA,
    pub dim_ink: gdk::RGBA,
    /// For the clock, which stands on the picture
    pub sky: gdk::RGBA,
    pub accent: gdk::RGBA,
    pub bad: gdk::RGBA,
    pub picture: Option<PathBuf>,
    pub side: Side,
    pub clock_first: bool,
    pub blur: f64,
    pub dim: f64,
    pub panel: f64,
    pub radius: f64,
    pub clock: String,
    pub date: String,
    pub greeting: String,
    pub font: String,
    pub scale: f64,
    pub avatar: bool,
    pub power: bool,
    pub layout: bool,
}

/// The theme's own defaults, for when it isn't installed
const DEFAULTS: &str = include_str!("../../../sddm-theme/theme.conf");

impl Style {
    pub fn load(settings: &Data) -> Style {
        let theme = Theme::read(&Path::new(THEMES).join("ridgeline"));
        let own = theme.is_none() || settings.get("lock_look") == "desktop";
        let (defaults, user) = theme.as_ref().map(|t| (t.defaults(&t.config), t.user(&t.config))).unwrap_or_default();
        let shipped = parse_look(DEFAULTS);
        let mut style = Style::from(&[&user, &defaults, &shipped]);
        let find = |look: &Look| look_get(look, "background").and_then(|b| theme.as_ref()?.resolve(b));
        style.picture = find(&user).or_else(|| find(&defaults));
        let wall = std::fs::canonicalize(state_dir().join("niri-arch/wallpaper")).ok();
        if own {
            style.wear(&studio::settings::active_palette());
            style.picture = wall;
        } else if style.picture.is_none() {
            style.picture = wall;
        }
        style
    }

    /// The first one that has a value wins.
    fn from(looks: &[&Look]) -> Style {
        let text = |key: &str, fallback: &str| looks.iter().find_map(|l| look_get(l, key).filter(|v| !v.is_empty())).unwrap_or(fallback).to_owned();
        let number = |key: &str, fallback: f64, low: f64, high: f64| text(key, "").trim().parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(fallback).clamp(low, high);
        let flag = |key: &str| text(key, "true").eq_ignore_ascii_case("true");
        let color = |key: &str, fallback: &str| gdk::RGBA::parse(text(key, fallback)).or_else(|_| gdk::RGBA::parse(fallback)).unwrap_or(gdk::RGBA::BLACK);
        Style {
            base: color("baseColor", "#1e1e2e"),
            surface: color("surfaceColor", "#313244"),
            ink: color("textColor", "#cdd6f4"),
            dim_ink: color("subtextColor", "#a6adc8"),
            sky: color("textColor", "#cdd6f4"),
            accent: color("accentColor", "#cba6f7"),
            bad: color("errorColor", "#f38ba8"),
            picture: None,
            side: match text("panelPosition", "left").as_str() {
                "center" => Side::Center,
                "right" => Side::Right,
                _ => Side::Left,
            },
            clock_first: flag("clockFirst"),
            blur: number("blurRadius", 40.0, 0.0, 64.0),
            dim: number("dim", 25.0, 0.0, 100.0) / 100.0,
            panel: number("panelOpacity", 78.0, 0.0, 100.0) / 100.0,
            radius: number("cornerRadius", 22.0, 0.0, 60.0),
            clock: text("clockFormat", "HH:mm"),
            date: text("dateFormat", "dddd, d MMMM"),
            // An empty greeting is a choice too
            greeting: looks.iter().find_map(|l| look_get(l, "greeting")).unwrap_or("").to_owned(),
            font: text("fontFamily", "Inter"),
            scale: number("uiScale", 100.0, 60.0, 200.0) / 100.0,
            avatar: flag("showAvatar"),
            power: flag("showPowerButtons"),
            layout: flag("showKeyboardLayout"),
        }
    }

    /// The colors of the desktop
    fn wear(&mut self, palette: &std::collections::BTreeMap<String, String>) {
        for (key, slot) in [("base", &mut self.base), ("surface", &mut self.surface), ("text", &mut self.ink), ("subtext", &mut self.dim_ink), ("accent", &mut self.accent), ("red", &mut self.bad)] {
            if let Some(color) = palette.get(key).and_then(|c| gdk::RGBA::parse(c.as_str()).ok()) {
                *slot = color;
            }
        }
        // In light mode the text is dark, but the picture is darkened
        let light = |c: &gdk::RGBA| c.red() + c.green() + c.blue();
        self.sky = if light(&self.ink) >= light(&self.base) { self.ink } else { self.base };
    }

    /// Everything that has a color or a size. `name` is the window's, as every monitor has its own size.
    pub fn css(&self, name: &str, u: f64) -> String {
        let px = |v: f64| format!("{:.1}px", v * u);
        let with = |c: &gdk::RGBA, a: f64| c.with_alpha(a as f32).to_str();
        let (ink, dim, base, surface, accent) = (self.ink, self.dim_ink, self.base, self.surface, self.accent);
        let panel = with(&base, self.panel);
        let family = self.font.replace(['"', '\\', '\n', ';', '{', '}'], "");
        let rules = [
            ("", format!("background: {base}; color: {ink}; font-family: \"{family}\", sans-serif; font-size: {};", px(16.0))),
            (".blur", "opacity: 0; transition: opacity 350ms ease-out;".into()),
            (".open .blur", "opacity: 1;".into()),
            (".dim", format!("background: black; opacity: {:.3}; transition: opacity 350ms ease-out;", self.dim * 0.6)),
            (".open .dim", format!("opacity: {:.3};", self.dim)),
            (".clock", format!("color: {};", self.sky)),
            (".date", format!("color: {}; opacity: 0.85;", self.sky)),
            (".hint", format!("color: {}; font-size: {}; opacity: 0.75; transition: opacity 200ms;", self.sky, px(17.0))),
            (".open .hint", "opacity: 0;".into()),
            (".panel", format!("background: {panel}; border: 1px solid {}; border-radius: {}; padding: {};", with(&ink, 0.10), px(self.radius), px(39.0))),
            (".face", format!("background: {surface}; color: {dim}; border-radius: 50%; min-width: {0}; min-height: {0};", px(104.0))),
            (".greeting", format!("color: {dim}; font-size: {};", px(15.0))),
            (".name", format!("font-weight: 600; font-size: {};", px(29.0))),
            ("entry", format!("background: {surface}; color: {ink}; caret-color: {ink}; font-size: {}; min-height: {}; padding: 0 {} 0 {}; border: 2px solid transparent; border-radius: {}; box-shadow: none; outline: none; transition: border-color 120ms;", px(16.0), px(48.0), px(98.0), px(16.0), px(14.0))),
            ("entry:focus-within", format!("border-color: {accent};")),
            ("entry placeholder", format!("color: {dim}; opacity: 1;")),
            ("entry selection", format!("background: {accent}; color: {base};")),
            (".message", format!("font-size: {}; min-height: {}; color: {};", px(14.0), px(20.0), self.bad)),
            (".message.plain", format!("color: {dim};")),
            ("button", format!("background: none; border: none; box-shadow: none; outline: none; padding: 0; margin: 0; color: {ink}; font-weight: normal; font-size: {}; text-shadow: none; -gtk-icon-shadow: none; min-width: {1}; min-height: {1}; border-radius: {2}; transition: background 120ms;", px(14.0), px(42.0), px(21.0))),
            ("button.worded", format!("padding: 0 {};", px(14.0))),
            ("button:hover, NAME button:active", format!("background: {surface};")),
            ("button:focus-visible", format!("box-shadow: inset 0 0 0 2px {ink};")),
            ("button.peek", format!("color: {dim}; min-width: {0}; min-height: {0}; margin-right: {1};", px(38.0), px(54.0))),
            ("button.peek:hover", format!("background: {base};")),
            ("button.go", format!("background: {accent}; color: {base}; min-width: {}; min-height: {}; border-radius: {}; margin-right: {};", px(46.0), px(40.0), px(10.0), px(6.0))),
            ("button.go:hover", format!("background: shade({accent}, 1.08);")),
            ("button.go:disabled", "opacity: 0.5;".into()),
            (".controls", format!("background: {panel}; border-radius: {}; padding: {} {};", px(25.0), px(4.0), px(6.0))),
        ];
        rules.iter().map(|(what, how)| format!("#{name} {} {{ {how} }}\n", what.replace("NAME", &format!("#{name}")))).collect::<String>().replacen(&format!("#{name}  {{"), &format!("#{name} {{"), 1).replace(&format!("#{name} .open "), &format!("#{name}.open "))
    }
}

/// The picture for a monitor of this size, and its blurred twin
pub fn pictures(style: &Style, width: i32, height: i32) -> (Option<gdk::Texture>, Option<gdk::Texture>) {
    let Some(path) = &style.picture else { return (None, None) };
    let Some(sharp) = cover(path, width, height) else { return (None, None) };
    let twin = if style.blur > 0.0 {
        // Small is enough for something without details, and much quicker
        let (w, h) = ((width / 4).max(1), (height / 4).max(1));
        sharp.scale_simple(w, h, gtk::gdk_pixbuf::InterpType::Bilinear).map(|small| {
            let (channels, row) = (small.n_channels() as usize, small.rowstride() as usize);
            let mut data = small.read_pixel_bytes().to_vec();
            let radius = (style.blur * height as f64 / 1080.0 / 4.0 / 2.0).round().max(1.0) as usize;
            blur(&mut data, w as usize, h as usize, row, channels, radius);
            let blurred = Pixbuf::from_bytes(&glib::Bytes::from_owned(data), small.colorspace(), small.has_alpha(), 8, w, h, small.rowstride());
            gdk::Texture::for_pixbuf(&blurred)
        })
    } else {
        None
    };
    (Some(gdk::Texture::for_pixbuf(&sharp)), twin)
}

/// Fill the whole area, cutting off what is too much
fn cover(path: &Path, width: i32, height: i32) -> Option<Pixbuf> {
    let full = Pixbuf::from_file(path).ok()?;
    let full = full.apply_embedded_orientation().unwrap_or(full);
    let factor = (width as f64 / full.width() as f64).max(height as f64 / full.height() as f64);
    let (w, h) = (((full.width() as f64 * factor).ceil() as i32).max(width), ((full.height() as f64 * factor).ceil() as i32).max(height));
    let scaled = if (w, h) == (full.width(), full.height()) { full } else { full.scale_simple(w, h, gtk::gdk_pixbuf::InterpType::Bilinear)? };
    scaled.new_subpixbuf((w - width) / 2, (h - height) / 2, width, height).copy()
}

/// Three rounds of averaging look like a Gaussian blur.
fn blur(data: &mut [u8], width: usize, height: usize, row: usize, channels: usize, radius: usize) {
    let mut line = vec![0u8; width.max(height)];
    let mut pass = |start: usize, step: usize, count: usize| {
        for _ in 0..3 {
            let at = |i: usize| start + i * step;
            for (i, v) in line[..count].iter_mut().enumerate() {
                *v = data[at(i)];
            }
            let get = |i: isize| line[i.clamp(0, count as isize - 1) as usize] as u32;
            let r = radius as isize;
            let mut sum: u32 = (-r..=r).map(get).sum();
            for i in 0..count {
                data[at(i)] = (sum / (2 * radius as u32 + 1)) as u8;
                sum = sum + get(i as isize + r + 1) - get(i as isize - r);
            }
        }
    };
    for c in 0..channels {
        for y in 0..height {
            pass(y * row + c, channels, width);
        }
        for x in 0..width {
            pass(x * channels + c, row, height);
        }
    }
}

/// The user's picture, from the places where SDDM looks
pub fn face(user: &str) -> Option<gdk::Texture> {
    [home().join(".face.icon"), home().join(".face"), PathBuf::from("/var/lib/AccountsService/icons").join(user), PathBuf::from("/usr/share/sddm/faces").join(format!("{user}.face.icon"))]
        .iter().find_map(|p| Some(gdk::Texture::for_pixbuf(&cover(p, 256, 256)?)))
}

/// Dates and times are written in Qt's way in the theme's settings: "dddd, d MMMM"
pub fn when(format: &str, now: &glib::DateTime) -> String {
    let twelve = format.split('\'').step_by(2).any(|part| part.contains(['a', 'A']));
    let word = |f: &str| now.format(f).map(String::from).unwrap_or_default();
    let hour = |h: i32| if twelve { (h + 11) % 12 + 1 } else { h };
    let mut out = String::new();
    let mut left = format;
    while let Some(first) = left.chars().next() {
        if first == '\'' {
            let inside = &left[1..];
            let end = inside.find('\'').unwrap_or(inside.len());
            out += if end == 0 { "'" } else { &inside[..end] };
            left = inside.get(end + 1..).unwrap_or("");
            continue;
        }
        let same = left.chars().take_while(|c| *c == first).count();
        let (used, text) = match (first, same) {
            ('d', 4..) => (4, word("%A")),
            ('d', 3) => (3, word("%a")),
            ('d', 2) => (2, format!("{:02}", now.day_of_month())),
            ('d', _) => (1, now.day_of_month().to_string()),
            // The name on its own and in a date differ in some languages
            ('M', 4..) => (4, word("%B")),
            ('M', 3) => (3, word("%b")),
            ('M', 2) => (2, format!("{:02}", now.month())),
            ('M', _) => (1, now.month().to_string()),
            ('y', 4..) => (4, format!("{:04}", now.year())),
            ('y', 2 | 3) => (2, format!("{:02}", now.year() % 100)),
            ('H', 2..) => (2, format!("{:02}", now.hour())),
            ('H', _) => (1, now.hour().to_string()),
            ('h', 2..) => (2, format!("{:02}", hour(now.hour()))),
            ('h', _) => (1, hour(now.hour()).to_string()),
            ('m', 2..) => (2, format!("{:02}", now.minute())),
            ('m', _) => (1, now.minute().to_string()),
            ('s', 2..) => (2, format!("{:02}", now.second())),
            ('s', _) => (1, now.second().to_string()),
            ('A' | 'a', _) => {
                let text = if now.hour() < 12 { "AM" } else { "PM" };
                (if left[1..].starts_with(['p', 'P']) { 2 } else { 1 }, if first == 'a' { text.to_lowercase() } else { text.into() })
            }
            _ => (1, first.to_string()),
        };
        out += &text;
        left = &left[if first.is_ascii() { used } else { first.len_utf8() }..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qt_dates() {
        let t = glib::DateTime::from_utc(2026, 12, 7, 15, 4, 9.0).unwrap();
        for (format, want) in [("HH:mm", "15:04"), ("h:mm AP", "3:04 PM"), ("hh:mm ap", "03:04 pm"), ("H.m.ss", "15.4.09"), ("dddd, d MMMM", "Monday, 7 December"), ("ddd dd MMM yyyy", "Mon 07 Dec 2026"), ("d/M/yy", "7/12/26"), ("d 'de' MMMM", "7 de December"), ("HH 'o''clock'", "15 oclock"), ("yyyy年M月d日", "2026年12月7日")] {
            assert_eq!(when(format, &t), want, "{format}");
        }
        let midnight = glib::DateTime::from_utc(2026, 1, 1, 0, 5, 0.0).unwrap();
        assert_eq!(when("h:mm A", &midnight), "12:05 AM");
    }

    #[test]
    fn settings_of_the_theme() {
        let mut user = parse_look("[General]\npanelPosition=right\nblurRadius=900\ndim=abc\naccentColor=\"#88c0d0\"\ngreeting=\nclockFirst=false\n");
        let s = Style::from(&[&user, &parse_look(DEFAULTS)]);
        assert_eq!((s.side, s.blur, s.dim, s.clock_first, s.greeting.as_str()), (Side::Right, 64.0, 0.25, false, ""));
        assert_eq!(s.accent, gdk::RGBA::parse("#88c0d0").unwrap());
        assert_eq!((s.date.as_str(), s.font.as_str(), s.panel), ("dddd, d MMMM", "Inter", 0.78));
        user.clear();
        assert_eq!(Style::from(&[&user, &parse_look(DEFAULTS)]).greeting, "Welcome back");
    }

    #[test]
    fn blur_keeps_even_areas_and_the_size() {
        let mut even = vec![120u8; 8 * 6 * 3];
        blur(&mut even, 8, 6, 24, 3, 3);
        assert!(even.iter().all(|v| *v == 120));
        let mut dot = vec![0u8; 9 * 9];
        dot[40] = 255;
        blur(&mut dot, 9, 9, 9, 1, 1);
        assert!(dot[40] < 60 && dot[41] > 0 && dot[0] == 0);
    }
}
