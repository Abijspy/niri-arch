//! Root side of SDDM Studio. Reads a JSON list of requests on stdin.
//!
//! Everything is checked before anything is written. It can only write
//!   /etc/sddm.conf.d/zz-sddm-studio.conf,
//!   <theme>/<its config>.user, the ConfigFile line in <theme>/metadata.desktop,
//!   and pictures inside a theme or /usr/share/sddm/faces,
//! and can only comment out single lines in other SDDM config files.
//! Each run is backed up, so {"op": "undo"} can revert it.
use base64::Engine;
use serde_json::{json, Value};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const CONF_DIR: &str = "/etc/sddm.conf.d";
const MAIN_CONF: &str = "/etc/sddm.conf";
const OWN_CONF: &str = "/etc/sddm.conf.d/zz-sddm-studio.conf";
const THEMES: &str = "/usr/share/sddm/themes";
const FACES: &str = "/usr/share/sddm/faces";
const BACKUPS: &str = "/var/lib/sddm-studio/backups"; // not in sddm.conf.d: SDDM reads every file there
const KEEP: usize = 20;
const LARGEST: usize = 40 * 1024 * 1024;

type Res<T> = Result<T, String>;
/// A file and its new content. None deletes it.
type Change = (PathBuf, Option<Vec<u8>>);

fn io(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{}: {e}", path.display())
}
fn text<'a>(v: &'a Value, name: &str) -> Res<&'a str> {
    v[name].as_str().ok_or(format!("The request has no {name}"))
}
/// A plain name: no slashes, spaces or leading dot.
fn word<'a>(value: &'a str, what: &str) -> Res<&'a str> {
    let ok = !value.is_empty() && value.len() < 200 && !value.starts_with('.') && value.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
    if ok { Ok(value) } else { Err(format!("Invalid {what}: {value:?}")) }
}
fn line<'a>(value: &'a str, what: &str) -> Res<&'a str> {
    if value.chars().any(char::is_control) || value.len() > 4096 { Err(format!("Invalid value for {what}")) } else { Ok(value) }
}
/// The real path, refused if it leaves root, also by way of symlinks. The last part may be missing.
fn inside(path: &Path, root: &Path) -> Res<PathBuf> {
    let outside = || format!("{} is outside {}", path.display(), root.display());
    let base = fs::canonicalize(root).map_err(io(root))?;
    let real = match fs::canonicalize(path) {
        Ok(real) => real,
        Err(_) if !path.is_symlink() => {
            let name = path.file_name().ok_or_else(outside)?;
            fs::canonicalize(path.parent().ok_or_else(outside)?).map_err(|_| outside())?.join(name)
        }
        Err(_) => return Err(outside()),
    };
    if real.starts_with(&base) { Ok(real) } else { Err(outside()) }
}
fn theme_dir(name: &str) -> Res<PathBuf> {
    let folder = Path::new(THEMES).join(word(name, "theme name")?);
    if !folder.join("metadata.desktop").is_file() {
        return Err(format!("No such theme: {name}"));
    }
    fs::canonicalize(&folder).map_err(io(&folder))
}
fn config_file(folder: &Path) -> Res<PathBuf> {
    let meta = folder.join("metadata.desktop");
    let all = fs::read_to_string(&meta).map_err(io(&meta))?;
    let name = all.lines().find_map(|l| l.strip_prefix("ConfigFile=")).map(|n| n.trim().trim_matches('"')).filter(|n| !n.is_empty()).unwrap_or("theme.conf");
    inside(&folder.join(name), folder)
}
fn image(request: &Value) -> Res<Vec<u8>> {
    let name = text(request, "name")?.to_lowercase();
    let data = text(request, "data")?;
    if data.len() > LARGEST / 3 * 4 + 4 {
        return Err("That picture is over 40 MB.".into());
    }
    let data = base64::engine::general_purpose::STANDARD.decode(data).map_err(|_| "The picture arrived damaged.")?;
    let fits = match name.rsplit('.').next() {
        Some("png") => data.starts_with(b"\x89PNG\r\n"),
        Some("jpg" | "jpeg") => data.starts_with(b"\xff\xd8\xff"),
        Some("webp") => data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP"),
        _ => false,
    };
    if fits { Ok(data) } else { Err("That file is not a PNG, JPEG or WebP picture, or its extension is wrong.".into()) }
}
/// Quote a value for Qt's INI reader where it needs that.
fn quote(value: &str) -> String {
    let simple = value.trim() == value && value.chars().all(|c| c.is_ascii_alphanumeric() || "._/ -".contains(c));
    if simple { value.into() } else { format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\"")) }
}
fn ini(sections: Vec<(String, Vec<String>)>) -> String {
    sections.iter().map(|(s, rows)| format!("[{s}]\n{}\n", rows.join("\n"))).collect::<Vec<_>>().join("\n")
}
fn add_row(sections: &mut Vec<(String, Vec<String>)>, section: &str, row: String) {
    match sections.iter_mut().find(|s| s.0 == section) {
        Some(s) => s.1.push(row),
        None => sections.push((section.into(), vec![row])),
    }
}

fn plan(request: &Value) -> Res<Change> {
    let bad = || "The request is incomplete".to_owned();
    match text(request, "op")? {
        "config" => {
            let mut sections = vec![];
            for item in request["values"].as_array().ok_or_else(bad)? {
                let part = |i: usize| item[i].as_str().ok_or_else(bad);
                let (section, key, value) = (word(part(0)?, "section")?, word(part(1)?, "setting")?, line(part(2)?, part(1)?)?);
                if value.contains('#') {
                    return Err(format!("{key} can't contain '#'"));
                }
                add_row(&mut sections, section, format!("{key}={value}"));
            }
            let all = (!sections.is_empty()).then(|| format!("# Written by SDDM Studio (sddm-studio).\n{}", ini(sections)).into_bytes());
            Ok((OWN_CONF.into(), all))
        }
        "theme_config" => {
            let mut target = config_file(&theme_dir(text(request, "theme")?)?)?.into_os_string();
            target.push(".user");
            let mut sections = vec![];
            for (full, value) in request["values"].as_object().ok_or_else(bad)? {
                let (section, key) = full.rsplit_once('/').unwrap_or(("General", full));
                let plain = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_alphanumeric() || "_ .-".contains(c));
                if !plain(section) || !plain(key) {
                    return Err(format!("Invalid theme setting: {full:?}"));
                }
                add_row(&mut sections, section, format!("{key}={}", quote(line(value.as_str().ok_or_else(bad)?, key)?)));
            }
            Ok((target.into(), (!sections.is_empty()).then(|| ini(sections).into_bytes())))
        }
        "theme_variant" => {
            let folder = theme_dir(text(request, "theme")?)?;
            let name = line(text(request, "file")?, "variant")?;
            if !name.ends_with(".conf") || !inside(&folder.join(name), &folder)?.is_file() {
                return Err(format!("No such variant: {name}"));
            }
            let meta = folder.join("metadata.desktop");
            let (mut out, mut changed) = (String::new(), false);
            for row in fs::read_to_string(&meta).map_err(io(&meta))?.lines() {
                if row.starts_with("ConfigFile=") && !changed {
                    out += &format!("ConfigFile={name}\n");
                    changed = true;
                } else {
                    out += &format!("{row}\n");
                }
            }
            if changed { Ok((meta, Some(out.into_bytes()))) } else { Err("This theme has no ConfigFile line to change.".into()) }
        }
        "theme_image" => {
            let folder = theme_dir(text(request, "theme")?)?;
            let place = inside(&folder.join(line(text(request, "folder")?, "folder")?), &folder)?;
            if !place.is_dir() {
                return Err("The theme's picture folder is missing.".into());
            }
            Ok((place.join(word(text(request, "name")?, "file name")?), Some(image(request)?)))
        }
        "face" => {
            let user = word(text(request, "user")?, "user name")?;
            let known = fs::read_to_string("/etc/passwd").map_err(|e| e.to_string())?;
            if !known.lines().any(|l| l.split(':').next() == Some(user)) {
                return Err(format!("No such user: {user}"));
            }
            Ok((Path::new(FACES).join(format!("{user}.face.icon")), Some(image(request)?)))
        }
        "release" => {
            let path = PathBuf::from(text(request, "file")?);
            let direct = path.parent() == Some(Path::new(CONF_DIR)) && path.file_name().is_some_and(|n| word(&n.to_string_lossy(), "file").is_ok());
            if path != Path::new(MAIN_CONF) && !direct {
                return Err(format!("Not an SDDM config file: {}", path.display()));
            }
            let wanted = request["items"].as_array().ok_or_else(bad)?;
            let (mut out, mut section) = (String::new(), "General".to_owned());
            for row in fs::read_to_string(&path).map_err(io(&path))?.lines() {
                let clean = row.split('#').next().unwrap_or("").trim();
                if let Some(name) = clean.strip_prefix('[').and_then(|c| c.strip_suffix(']')) {
                    section = name.into();
                } else if let Some((key, _)) = clean.split_once('=') {
                    if wanted.iter().any(|w| w[0] == section.as_str() && w[1] == key.trim()) {
                        out += "# moved to SDDM Studio: ";
                    }
                }
                out += &format!("{row}\n");
            }
            Ok((path, Some(out.into_bytes())))
        }
        other => Err(format!("Unknown request: {other:?}")),
    }
}

/// Replace a file in one step.
fn write(path: &Path, data: Option<&[u8]>) -> Res<()> {
    let Some(data) = data else {
        return match fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io(path)(e)),
            _ => Ok(()),
        };
    };
    let folder = path.parent().ok_or("No folder")?;
    fs::DirBuilder::new().recursive(true).mode(0o755).create(folder).map_err(io(folder))?;
    let temp = folder.join(format!(".sddm-studio-{}", std::process::id()));
    let _ = fs::remove_file(&temp);
    let result = OpenOptions::new().write(true).create_new(true).mode(0o644).open(&temp).and_then(|mut f| {
        f.write_all(data)?;
        f.set_permissions(fs::Permissions::from_mode(0o644))?; // whatever the umask was
        f.sync_all()?;
        fs::rename(&temp, path)
    });
    result.map_err(|e| {
        let _ = fs::remove_file(&temp);
        io(path)(e)
    })
}

fn backups() -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = fs::read_dir(BACKUPS).into_iter().flatten().flatten().map(|e| e.path()).collect();
    all.sort();
    all
}
fn save_backup(changes: &[Change]) -> Res<()> {
    let private = |path: &Path| fs::DirBuilder::new().recursive(true).mode(0o700).create(path).map_err(io(path));
    private(Path::new(BACKUPS))?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let folder = Path::new(BACKUPS).join(format!("{stamp:020}"));
    private(&folder)?;
    let mut manifest = vec![];
    for (i, (path, _)) in changes.iter().enumerate() {
        let exists = path.is_file();
        if exists {
            fs::copy(path, folder.join(i.to_string())).map_err(io(path))?;
        }
        manifest.push(json!([path.to_string_lossy(), exists]));
    }
    fs::write(folder.join("manifest.json"), Value::Array(manifest).to_string()).map_err(io(&folder))?;
    let all = backups();
    for old in &all[..all.len().saturating_sub(KEEP)] {
        let _ = fs::remove_dir_all(old);
    }
    Ok(())
}
fn undo() -> Res<()> {
    let last = backups().pop().ok_or("There is nothing to undo.")?;
    let manifest = fs::read_to_string(last.join("manifest.json")).map_err(io(&last))?;
    let manifest: Value = serde_json::from_str(&manifest).map_err(|_| "The backup is damaged.")?;
    for (i, item) in manifest.as_array().into_iter().flatten().enumerate() {
        let path = Path::new(item[0].as_str().ok_or("The backup is damaged.")?);
        let old = if item[1] == true { Some(fs::read(last.join(i.to_string())).map_err(io(&last))?) } else { None };
        write(path, old.as_deref())?;
    }
    fs::remove_dir_all(&last).map_err(io(&last))
}

fn work() -> Res<&'static str> {
    let mut input = String::new();
    std::io::stdin().take(400 * 1024 * 1024).read_to_string(&mut input).map_err(|e| e.to_string())?;
    let requests: Value = serde_json::from_str(&input).map_err(|_| "The request isn't valid JSON.")?;
    let requests = requests.as_array().filter(|r| !r.is_empty()).ok_or("There is nothing to do.")?;
    if requests.len() == 1 && requests[0]["op"] == "undo" {
        undo()?;
        return Ok("The last save was undone.");
    }
    let mut changes: Vec<Change> = vec![];
    for request in requests {
        let change = plan(request)?;
        changes.retain(|c| c.0 != change.0); // the last version of a file counts
        changes.push(change);
    }
    save_backup(&changes)?;
    for (path, data) in &changes {
        write(path, data.as_deref())?;
    }
    Ok("Saved.")
}

fn main() -> ExitCode {
    match work() {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(text) => {
            eprintln!("{text}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostile_requests_are_refused() {
        for request in [
            r#"{"op":"config","values":[["Theme","Current","x\n[Autologin]\nUser=root"]]}"#,
            r#"{"op":"config","values":[["Theme","Current","a#b"]]}"#,
            r#"{"op":"config","values":[["Theme]\n[x","Current","a"]]}"#,
            r#"{"op":"config","values":[["Theme"]]}"#,
            r#"{"op":"theme_config","theme":"../../etc","values":{}}"#,
            r#"{"op":"theme_config","theme":".","values":{}}"#,
            r#"{"op":"theme_image","theme":"nope","folder":".","name":"a.png","data":""}"#,
            r#"{"op":"release","file":"/etc/shadow","items":[]}"#,
            r#"{"op":"release","file":"/etc/sddm.conf.d/../shadow","items":[]}"#,
            r#"{"op":"face","user":"root/../x","name":"a.png","data":"iVBORw0KGgo="}"#,
            r#"{"op":"face","user":"root","name":"a.png","data":"aGVsbG8="}"#,
            r#"{"op":"face","user":"nobody-here","name":"a.png","data":"iVBORw0KGgo="}"#,
            r#"{"op":"run"}"#,
            "5",
            "{}",
        ] {
            assert!(plan(&serde_json::from_str(request).unwrap()).is_err(), "{request}");
        }
    }

    #[test]
    fn paths_stay_inside() {
        let root = std::env::temp_dir().join(format!("sddm-studio-test-{}", std::process::id()));
        fs::create_dir_all(root.join("a")).unwrap();
        std::os::unix::fs::symlink("/etc", root.join("link")).unwrap();
        std::os::unix::fs::symlink("/etc/none", root.join("dead")).unwrap();
        assert!(inside(&root.join("a/new.png"), &root).is_ok());
        for bad in ["../x", "a/../../x", "link", "link/x", "dead", "/etc"] {
            assert!(inside(&root.join(bad), &root).is_err(), "{bad}");
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn quoting() {
        assert_eq!(quote("backgrounds/a b.jpg"), "backgrounds/a b.jpg");
        assert_eq!(quote("dddd, d MMMM"), "\"dddd, d MMMM\"");
        assert_eq!(quote("a\"b\\"), "\"a\\\"b\\\\\"");
    }
}
