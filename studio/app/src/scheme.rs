//! A color theme made from a picture. Colors are picked in OKLCH, where equal steps in
//! lightness look equal, so the text stays readable whatever the picture is.
use crate::settings::{self, write, TempFolder};
use crate::system::{have, root, run_with, Run};
use crate::Res;
use std::path::Path;

/// The theme's file name. The "my-" prefix makes the installer keep it.
pub const SLUG: &str = "my-wallpaper";

fn to_linear(c: f64) -> f64 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}
fn to_srgb(c: f64) -> f64 {
    if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}
/// (lightness 0 to 1, chroma, hue in degrees)
fn oklch(rgb: [u8; 3]) -> (f64, f64, f64) {
    let [r, g, b] = rgb.map(|c| to_linear(c as f64 / 255.0));
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
    let bb = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;
    (0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s, a.hypot(bb), bb.atan2(a).to_degrees().rem_euclid(360.0))
}
/// The nearest color a screen can show: less colorful if needed, never lighter or darker.
fn color(light: f64, mut chroma: f64, hue: f64) -> [u8; 3] {
    loop {
        let (a, b) = (chroma * hue.to_radians().cos(), chroma * hue.to_radians().sin());
        let l = (light + 0.3963377774 * a + 0.2158037573 * b).powi(3);
        let m = (light - 0.1055613458 * a - 0.0638541728 * b).powi(3);
        let s = (light - 0.0894841775 * a - 1.2914855480 * b).powi(3);
        let rgb = [
            4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
            -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
            -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
        ];
        if chroma <= 0.0 || rgb.iter().all(|c| (-0.0005..=1.0005).contains(c)) {
            return rgb.map(|c| (to_srgb(c.clamp(0.0, 1.0)) * 255.0).round() as u8);
        }
        chroma -= 0.004;
    }
}
fn apart(a: f64, b: f64) -> f64 {
    let d = (a - b).abs() % 360.0;
    d.min(360.0 - d)
}

/// The most noticeable hue, and a second one that differs from it
fn hues(pixels: &[[u8; 3]]) -> Option<(f64, f64)> {
    const STEPS: usize = 36;
    let mut weight = [0.0; STEPS];
    for p in pixels {
        let (l, c, h) = oklch(*p);
        // Near black, white and gray the hue is only noise
        if c > 0.025 && (0.12..0.97).contains(&l) {
            weight[(h / 10.0) as usize % STEPS] += c;
        }
    }
    if weight.iter().sum::<f64>() < pixels.len() as f64 * 0.002 {
        return None;
    }
    // Neighbors count too, so a color on the edge of two steps isn't split
    let smooth: Vec<f64> = (0..STEPS).map(|i| weight[i] * 2.0 + weight[(i + 1) % STEPS] + weight[(i + STEPS - 1) % STEPS]).collect();
    let best = |ok: &dyn Fn(f64) -> bool| (0..STEPS).filter(|i| ok(*i as f64 * 10.0 + 5.0)).max_by(|a, b| smooth[*a].total_cmp(&smooth[*b]));
    let first = best(&|_| true)?;
    let hue = first as f64 * 10.0 + 5.0;
    let second = best(&|h| apart(h, hue) >= 35.0).filter(|i| smooth[*i] > smooth[first] * 0.08).map(|i| i as f64 * 10.0 + 5.0);
    Some((hue, second.unwrap_or((hue + 40.0) % 360.0)))
}

type Rows = Vec<(String, String)>;
/// (dark colors, light colors)
pub fn palette(pixels: &[[u8; 3]]) -> (Rows, Rows) {
    // A gray picture gets a gray theme with a little blue
    let (hue, second, strength) = hues(pixels).map(|(a, b)| (a, b, 1.0)).unwrap_or((255.0, 295.0, 0.35));
    (dark(hue, second, strength), light(hue, second, strength))
}
fn finish(rows: &[(&str, f64, f64, f64)], fixed: &[(&str, f64, f64, f64)], strength: f64) -> Rows {
    let hex = |c: [u8; 3]| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
    let mut out: Rows = rows.iter().map(|(k, l, c, h)| (k.to_string(), hex(color(*l, c * strength, *h)))).collect();
    out.extend(fixed.iter().map(|(k, l, c, h)| (k.to_string(), hex(color(*l, *c, *h)))));
    out
}
fn light(hue: f64, second: f64, strength: f64) -> Rows {
    let rows = [
        ("base", 0.965, 0.010, hue), ("mantle", 0.935, 0.014, hue), ("surface", 0.875, 0.024, hue), ("overlay", 0.61, 0.035, hue),
        ("text", 0.32, 0.035, hue), ("subtext", 0.44, 0.040, hue), ("accent", 0.49, 0.135, hue), ("accent2", 0.50, 0.125, second),
    ];
    let fixed = [("red", 0.52, 0.19, 25.0), ("orange", 0.54, 0.13, 50.0), ("yellow", 0.54, 0.11, 85.0), ("green", 0.50, 0.13, 145.0), ("cyan", 0.50, 0.09, 205.0), ("blue", 0.50, 0.16, 255.0)];
    finish(&rows, &fixed, strength)
}
/// The light side of a theme that has only a dark one, from its two accents
pub fn light_of(palette: &settings::Palette) -> Res<Rows> {
    let get = |key: &str| {
        let text = palette.get(key).filter(|c| settings::is_color(c)).ok_or(format!("The theme has no color “{key}”."))?;
        let n = u32::from_str_radix(&text[1..], 16).map_err(|e| e.to_string())?;
        Ok::<_, String>(oklch([(n >> 16) as u8, (n >> 8) as u8, n as u8]))
    };
    let (a, b) = (get("accent")?, get("accent2")?);
    Ok(light(a.2, b.2, (a.1 / 0.08).clamp(0.2, 1.0)))
}
fn dark(hue: f64, second: f64, strength: f64) -> Rows {
    let rows = [
        ("base", 0.215, 0.022, hue), ("mantle", 0.185, 0.020, hue), ("surface", 0.315, 0.030, hue), ("overlay", 0.60, 0.035, hue),
        ("text", 0.925, 0.018, hue), ("subtext", 0.82, 0.028, hue), ("accent", 0.80, 0.115, hue), ("accent2", 0.77, 0.105, second),
    ];
    // These keep their meaning: red is always red
    let fixed = [("red", 0.74, 0.13, 18.0), ("orange", 0.80, 0.11, 55.0), ("yellow", 0.88, 0.10, 92.0), ("green", 0.83, 0.12, 145.0), ("cyan", 0.83, 0.09, 200.0), ("blue", 0.76, 0.11, 255.0)];
    finish(&rows, &fixed, strength)
}

fn save(file: &str, note: &str, name: &str, colors: &Rows) -> Res<()> {
    let rows: String = colors.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
    write(&root().join("palettes").join(file), &format!("# {note}\nname={name}\n{rows}"))
}
/// Write palettes/light/NAME.conf for a theme without a light side of its own.
pub fn make_light(slug: &str) -> Res<()> {
    let all = settings::palettes();
    let dark = all.get(slug).ok_or(format!("There is no theme “{slug}”."))?;
    let name = format!("{} Light", dark.get("name").map(String::as_str).unwrap_or(slug));
    save(&format!("light/{slug}.conf"), "Made from the dark side. Written again on every switch.", &name, &light_of(dark)?)
}

/// Read a picture and save its theme.
pub fn from_picture(picture: &Path) -> Res<()> {
    let picture = picture.canonicalize().map_err(|_| "There is no wallpaper yet.")?;
    let tool = ["magick", "convert"].into_iter().find(|t| have(t)).ok_or("ImageMagick is not installed.")?;
    let temp = TempFolder::new()?;
    let small = temp.0.join("small.ppm");
    // [0] is the first frame of an animation
    let from = format!("{}[0]", picture.display());
    run_with(&[tool, &from, "-resize", "96x96!", "-colorspace", "sRGB", "-depth", "8", "-type", "TrueColor", &small.to_string_lossy()], Run { seconds: 30, ..Run::default() })?;
    let bytes = std::fs::read(&small).map_err(|e| e.to_string())?;
    let size = 96 * 96 * 3;
    let start = bytes.len().checked_sub(size).ok_or("The picture couldn't be read.")?;
    let pixels: Vec<[u8; 3]> = bytes[start..].chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
    let (dark, light) = palette(&pixels);
    let note = "Made from the wallpaper. Written again whenever it changes.";
    save(&format!("{SLUG}.conf"), note, "From wallpaper", &dark)?;
    save(&format!("light/{SLUG}.conf"), note, "From wallpaper Light", &light)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(hex: &str) -> [u8; 3] {
        [1, 3, 5].map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
    }
    fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
        let light = |c: [u8; 3]| { let [r, g, b] = c.map(|x| to_linear(x as f64 / 255.0)); 0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05 };
        let (a, b) = (light(a), light(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn there_and_back() {
        for c in [[255, 0, 0], [12, 200, 90], [30, 30, 46], [255, 255, 255], [0, 0, 0]] {
            let (l, ch, h) = oklch(c);
            let back = color(l, ch, h);
            assert!((0..3).all(|i| (back[i] as i32 - c[i] as i32).abs() <= 1), "{c:?} {back:?}");
        }
        let (l, c, h) = oklch([255, 0, 0]); // known values for sRGB red
        assert!((l - 0.628).abs() < 0.001 && (c - 0.2577).abs() < 0.001 && (h - 29.23).abs() < 0.1);
    }

    #[test]
    fn always_readable() {
        for hue in (0..360).step_by(5) {
            let pixels = [color(0.6, 0.15, hue as f64)];
            let (dark, light) = palette(&pixels);
            let light: std::collections::BTreeMap<_, _> = light.into_iter().collect();
            for (front, back, least) in [("text", "base", 9.0), ("text", "surface", 6.0), ("subtext", "surface", 4.5), ("base", "accent", 5.0), ("base", "accent2", 4.5), ("base", "red", 4.5), ("yellow", "base", 4.0), ("overlay", "base", 3.0)] {
                let c = contrast(rgb(&light[front]), rgb(&light[back]));
                assert!(c >= least, "light, hue {hue}: {front} on {back} is {c:.1}");
            }
            let all: std::collections::BTreeMap<_, _> = dark.into_iter().collect();
            let get = |k: &str| rgb(&all[k]);
            assert!(apart(oklch(get("accent")).2, hue as f64) < 12.0, "{hue}: {}", all["accent"]);
            for (front, back, least) in [("text", "base", 11.0), ("text", "surface", 7.0), ("subtext", "surface", 5.0), ("base", "accent", 7.0), ("base", "accent2", 6.0), ("base", "red", 5.0), ("accent", "base", 7.0), ("overlay", "base", 4.0)] {
                let c = contrast(get(front), get(back));
                assert!(c >= least, "hue {hue}: {front} on {back} is {c:.1}");
            }
        }
    }

    #[test]
    fn shipped_themes_have_two_sides() {
        let folder = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../config/niri-arch/palettes"));
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten().filter(|e| e.path().is_file()) {
            let (dark, light) = (settings::read_palette(&entry.path()), settings::read_palette(&folder.join("light").join(entry.file_name())));
            assert!(dark.keys().eq(light.keys()) && dark.len() == 15, "{:?}", entry.path());
            for (front, back, least) in [("text", "base", 5.0), ("subtext", "base", 4.5), ("accent", "base", 4.0), ("accent2", "base", 4.0), ("red", "base", 4.0)] {
                let c = contrast(rgb(&light[front]), rgb(&light[back]));
                assert!(c >= least, "{:?}: {front} on {back} is {c:.1}", entry.path());
            }
            assert!(light_of(&dark).unwrap().len() == 14);
        }
        assert!(light_of(&Default::default()).is_err());
    }

    #[test]
    fn hue_choice() {
        // Mostly dark gray, with some orange and a little blue
        let mut pixels = vec![[40, 40, 42]; 800];
        pixels.extend(vec![[230, 130, 40]; 150]);
        pixels.extend(vec![[60, 110, 220]; 60]);
        let (a, b) = hues(&pixels).unwrap();
        assert!(apart(a, 60.0) < 15.0 && apart(b, 262.0) < 15.0, "{a} {b}");
        assert!(hues(&[[128, 128, 128]; 50]).is_none() && palette(&[]).0.len() == 14);
    }
}
