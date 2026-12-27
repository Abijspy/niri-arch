//! Reading and changing the computer's own settings, through its standard tools.
//!
//! No window code in here. Tools that need administrator rights ask through polkit.
use crate::Res;
use regex_lite::Regex;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsStr;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

// ---------- running tools ----------
pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/".into())
}

fn xdg(name: &str, fallback: &str) -> PathBuf {
    match std::env::var_os(name) {
        Some(v) if !v.is_empty() => v.into(),
        _ => home().join(fallback),
    }
}
pub fn config_dir() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config")
}
pub fn state_dir() -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state")
}
pub fn data_home() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share")
}

pub fn uid() -> u32 {
    fs::metadata("/proc/self").map(|m| m.uid()).unwrap_or(0)
}

pub fn have(tool: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(tool).is_file()))
}

pub struct Run<'a> {
    pub input: Option<&'a str>,
    pub seconds: u64,
    pub ok: &'a [i32],
}
impl Default for Run<'_> {
    fn default() -> Self {
        Run { input: None, seconds: 20, ok: &[0] }
    }
}

/// Output of a command. C locale, so it can be parsed.
pub fn run_with<S: AsRef<OsStr>>(command: &[S], how: Run) -> Res<String> {
    let name = command[0].as_ref().to_string_lossy().into_owned();
    let mut child = Command::new(&command[0])
        .args(&command[1..])
        .env("LC_ALL", "C.UTF-8")
        .stdin(if how.input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| format!("{name} is not installed."))?;
    if let (Some(text), Some(mut pipe)) = (how.input, child.stdin.take()) {
        let text = text.to_owned();
        std::thread::spawn(move || drop(pipe.write_all(text.as_bytes())));
    }
    fn reader(pipe: Option<impl Read + Send + 'static>) -> std::sync::mpsc::Receiver<String> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut p) = pipe {
                let _ = p.read_to_end(&mut bytes);
            }
            let _ = tx.send(String::from_utf8_lossy(&bytes).into_owned());
        });
        rx
    }
    let (out, err) = (reader(child.stdout.take()), reader(child.stderr.take()));
    let end = Instant::now() + Duration::from_secs(how.seconds);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{name} took too long to answer."));
            }
        }
    };
    // A program left behind in the background may hold the pipes open, so don't wait forever.
    let wait = Duration::from_secs(2);
    let (out, err) = (out.recv_timeout(wait).unwrap_or_default(), err.recv_timeout(wait).unwrap_or_default());
    let code = status.code().unwrap_or(-1);
    if how.ok.contains(&code) {
        return Ok(out);
    }
    if name == "pkexec" && (code == 126 || code == 127) {
        return Err(if err.contains("No authentication agent") || err.contains("/dev/tty") {
            "Nothing was changed: the password popup isn't running. Install polkit-gnome or polkit-kde-agent, then log in again."
        } else {
            "Nothing was changed: administrator access was not granted."
        }
        .into());
    }
    let text = [err.trim(), out.trim()].into_iter().find(|t| !t.is_empty()).map(str::to_owned).unwrap_or(format!("{name} failed."));
    let skip = text.chars().count().saturating_sub(900);
    Err(text.chars().skip(skip).collect())
}

pub fn run<S: AsRef<OsStr>>(command: &[S]) -> Res<String> {
    run_with(command, Run::default())
}
/// For changes that may wait for a password.
pub fn run_long<S: AsRef<OsStr>>(command: &[S]) -> Res<String> {
    run_with(command, Run { seconds: 300, ..Run::default() })
}
pub fn quiet<S: AsRef<OsStr>>(command: &[S]) -> String {
    run_with(command, Run { seconds: 8, ..Run::default() }).unwrap_or_default()
}
pub fn done(result: Res<String>) -> Res<()> {
    result.map(|_| ())
}

/// Start a program that keeps running on its own.
pub fn start<S: AsRef<OsStr>>(command: &[S]) -> Res<()> {
    let mut child = Command::new(&command[0])
        .args(&command[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|_| format!("{} is not installed.", command[0].as_ref().to_string_lossy()))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// The desktop file of the chosen terminal, or nothing
pub fn default_terminal() -> String {
    let list = fs::read_to_string(config_dir().join("xdg-terminals.list")).unwrap_or_default();
    list.lines().map(str::trim).find(|l| l.ends_with(".desktop")).unwrap_or("").to_owned()
}
/// Run something that needs typing in a floating terminal that stays open.
pub fn terminal(command: &str) -> Res<()> {
    start(&["kitty", "--class", "nr-float", "sh", "-c", &format!("{command}; printf '\\nPress Enter to close'; read -r _")])
}

fn found<'t>(pattern: &str, text: &'t str) -> Option<&'t str> {
    Regex::new(pattern).unwrap().captures(text).and_then(|c| c.get(1)).map(|m| m.as_str().trim())
}
fn matches(pattern: &str, text: &str) -> bool {
    Regex::new(pattern).unwrap().is_match(text)
}

pub fn service_on(name: &str) -> bool {
    quiet(&["systemctl", "is-active", name]).trim() == "active"
}
pub fn set_service(name: &str, on: bool) -> Res<()> {
    done(run_long(&["systemctl", if on { "enable" } else { "disable" }, "--now", name]))
}

// ---------- network ----------
/// nmcli -t puts a backslash before ':' and '\' inside values.
pub fn split_terse(line: &str) -> Vec<String> {
    let (mut out, mut now, mut escaped) = (vec![], String::new(), false);
    for c in line.chars() {
        match c {
            _ if escaped => {
                now.push(c);
                escaped = false;
            }
            '\\' => escaped = true,
            ':' => out.push(std::mem::take(&mut now)),
            _ => now.push(c),
        }
    }
    out.push(now);
    out
}

fn nm(fields: &str, args: &[&str]) -> Res<Vec<Vec<String>>> {
    let out = run_with(&[&["nmcli", "-t", "-f", fields], args].concat(), Run { seconds: 40, ..Run::default() })?;
    Ok(out.lines().filter(|l| !l.is_empty()).map(split_terse).collect())
}

#[derive(Clone, PartialEq, Debug)]
pub struct Device {
    pub name: String,
    pub kind: String,
    pub state: String,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Saved {
    pub name: String,
    pub uuid: String,
    pub kind: String,
    pub active: bool,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Net {
    pub ssid: String,
    pub signal: u32,
    pub security: String,
    pub active: bool,
    pub known: bool,
}
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Network {
    pub has_wifi: bool,
    pub wifi_on: bool,
    pub nets: Vec<Net>,
    pub devices: Vec<Device>,
    pub saved: Vec<Saved>,
}

pub fn network(scan: bool) -> Res<Network> {
    let devices: Vec<Device> = nm("DEVICE,TYPE,STATE", &["device"])?
        .into_iter()
        .filter(|r| r.len() == 3 && (r[1] == "wifi" || r[1] == "ethernet"))
        .map(|r| Device { name: r[0].clone(), kind: r[1].clone(), state: r[2].clone() })
        .collect();
    let saved: Vec<Saved> = nm("NAME,UUID,TYPE,ACTIVE", &["connection", "show"])?
        .into_iter()
        .filter(|r| r.len() == 4)
        .map(|r| Saved { name: r[0].clone(), uuid: r[1].clone(), kind: r[2].clone(), active: r[3] == "yes" })
        .collect();
    let has_wifi = devices.iter().any(|d| d.kind == "wifi");
    let wifi_on = quiet(&["nmcli", "radio", "wifi"]).trim() == "enabled";
    let mut nets: Vec<Net> = vec![];
    if has_wifi && wifi_on {
        for r in nm("IN-USE,SSID,SIGNAL,SECURITY", &["device", "wifi", "list", "--rescan", if scan { "yes" } else { "auto" }])? {
            if r.len() != 4 || r[1].is_empty() {
                continue;
            }
            let known = saved.iter().any(|s| s.kind == "802-11-wireless" && s.name == r[1]);
            let security = r[3].trim_matches(['-', ' ']).to_owned();
            let net = Net { ssid: r[1].clone(), signal: r[2].parse().unwrap_or(0), security, active: r[0] == "*", known };
            match nets.iter_mut().find(|n| n.ssid == net.ssid) {
                Some(old) if net.active || (!old.active && net.signal > old.signal) => *old = net,
                Some(_) => {}
                None => nets.push(net),
            }
        }
        // Rounded, so the list doesn't jump around on every refresh
        nets.sort_by_key(|n| (!n.active, !n.known, std::cmp::Reverse(n.signal / 20), n.ssid.to_lowercase()));
    }
    Ok(Network { has_wifi, wifi_on, nets, devices, saved })
}

pub fn network_details(device: &str) -> Res<Vec<(String, String)>> {
    let rows = nm("GENERAL.HWADDR,IP4.ADDRESS,IP4.GATEWAY,IP4.DNS,IP6.ADDRESS", &["device", "show", device])?;
    Ok(rows
        .into_iter()
        .filter(|r| r.len() > 1 && !r[1].is_empty() && r[1] != "--")
        .map(|r| {
            let key = r[0].split('[').next().unwrap_or("");
            let name = match key {
                "GENERAL.HWADDR" => "Hardware address",
                "IP4.ADDRESS" => "IPv4 address",
                "IP4.GATEWAY" => "Router",
                "IP4.DNS" => "DNS",
                "IP6.ADDRESS" => "IPv6 address",
                other => other,
            };
            (name.to_owned(), r[1..].join(":"))
        })
        .collect())
}

pub fn set_wifi(on: bool) -> Res<()> {
    done(run(&["nmcli", "radio", "wifi", if on { "on" } else { "off" }]))
}

/// Goes through stdin, because command lines are visible to every user.
pub fn set_network_password(connection: &str, password: &str) -> Res<()> {
    if password.chars().any(char::is_control) {
        return Err("That password contains characters that can't be used.".into());
    }
    let text = format!("set 802-11-wireless-security.psk {password}\nsave persistent\nquit\n");
    done(run_with(&["nmcli", "connection", "edit", connection], Run { input: Some(&text), seconds: 30, ..Run::default() }))
}

pub fn join_wifi(ssid: &str, security: &str, password: &str, hidden: bool) -> Res<()> {
    let long = |c: &[&str]| run_with(c, Run { seconds: 60, ..Run::default() });
    if password.is_empty() {
        let mut command = vec!["nmcli", "device", "wifi", "connect", ssid];
        if hidden {
            command.extend(["hidden", "yes"]);
        }
        return done(long(&command));
    }
    if password.chars().count() < 8 {
        return Err("Wi-Fi passwords have at least 8 characters.".into());
    }
    let kind = if security.contains("WPA3") && !security.contains("WPA2") { "sae" } else { "wpa-psk" };
    let uuid = fs::read_to_string("/proc/sys/kernel/random/uuid").map_err(|e| e.to_string())?;
    let uuid = uuid.trim();
    run(&[
        "nmcli", "connection", "add", "type", "wifi", "con-name", ssid, "ssid", ssid, "connection.uuid", uuid, "connection.autoconnect", "no",
        "802-11-wireless.hidden", if hidden { "yes" } else { "no" }, "wifi-sec.key-mgmt", kind,
    ])?;
    let joined = set_network_password(uuid, password)
        .and_then(|_| long(&["nmcli", "connection", "up", "uuid", uuid]))
        .and_then(|_| run(&["nmcli", "connection", "modify", uuid, "connection.autoconnect", "yes"]));
    joined.map(|_| ()).map_err(|text| {
        quiet(&["nmcli", "connection", "delete", uuid]);
        if text.contains("ecrets") || text.to_lowercase().contains("timeout") {
            "The password is wrong, or the network is out of reach.".into()
        } else {
            text
        }
    })
}

pub fn connection_up(uuid: &str, up: bool) -> Res<()> {
    done(run_with(&["nmcli", "connection", if up { "up" } else { "down" }, uuid], Run { seconds: 60, ..Run::default() }))
}
pub fn forget(uuid: &str) -> Res<()> {
    done(run(&["nmcli", "connection", "delete", uuid]))
}
pub fn import_vpn(path: &str) -> Res<()> {
    let kind = if path.ends_with(".conf") { "wireguard" } else { "openvpn" };
    done(run(&["nmcli", "connection", "import", "type", kind, "file", path]))
}

// ---------- bluetooth ----------
#[derive(Clone, PartialEq, Debug)]
pub struct BtDevice {
    pub mac: String,
    pub name: String,
    pub paired: bool,
    pub connected: bool,
    pub battery: Option<u32>,
}
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Bluetooth {
    pub present: bool,
    pub service: bool,
    pub on: bool,
    pub visible: bool,
    pub devices: Vec<BtDevice>,
}

pub fn bluetooth() -> Res<Bluetooth> {
    let show = quiet(&["bluetoothctl", "show"]);
    if !show.contains("Controller") {
        return Ok(Bluetooth { service: service_on("bluetooth"), ..Default::default() });
    }
    let mut devices = vec![];
    for line in quiet(&["bluetoothctl", "devices"]).lines() {
        let mut parts = line.splitn(3, ' ');
        let (Some("Device"), Some(mac), Some(name)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let info = quiet(&["bluetoothctl", "info", mac]);
        let paired = info.contains("Paired: yes");
        // Nameless devices nearby are only noise
        if paired || name.replace('-', ":") != mac {
            let battery = found(r"Battery Percentage: \S+ \((\d+)\)", &info).and_then(|b| b.parse().ok());
            devices.push(BtDevice { mac: mac.into(), name: name.into(), paired, connected: info.contains("Connected: yes"), battery });
        }
    }
    devices.sort_by_key(|d| (!d.connected, !d.paired, d.name.to_lowercase()));
    Ok(Bluetooth { present: true, service: true, on: show.contains("Powered: yes"), visible: show.contains("Discoverable: yes"), devices })
}

pub fn bt(args: &[&str]) -> Res<()> {
    let out = run_with(&[&["bluetoothctl"], args].concat(), Run { seconds: 45, ..Run::default() })?;
    if out.contains("Failed") || out.contains("not available") {
        let clean = Regex::new(r"\x1b\[[0-9;]*m").unwrap().replace_all(&out, "").trim().to_owned();
        return Err(clean.lines().last().unwrap_or("Bluetooth failed.").to_owned());
    }
    Ok(())
}
pub fn bt_scan() -> Res<()> {
    let _ = run_with(&["bluetoothctl", "--timeout", "8", "scan", "on"], Run { seconds: 15, ..Run::default() });
    Ok(())
}
pub fn bt_pair(mac: &str) -> Res<()> {
    bt(&["pair", mac])?;
    bt(&["trust", mac])?;
    bt(&["connect", mac])
}

// ---------- sound ----------
#[derive(Clone, PartialEq, Debug)]
pub struct Volume {
    pub id: String,
    pub name: String,
    pub percent: i32,
    pub mute: bool,
    /// Such as front-left and front-right
    pub channels: Vec<String>,
    /// -100 is only left, 100 only right
    pub balance: i32,
}
impl Volume {
    pub fn stereo(&self) -> bool {
        let any = |side: &str| self.channels.iter().any(|c| c.contains(side));
        any("left") && any("right")
    }
}
/// The balance of (channel, percent) pairs, from the loudest one on each side
fn balance_of(levels: &[(String, i32)]) -> i32 {
    let side = |name: &str| levels.iter().filter(|l| l.0.contains(name)).map(|l| l.1).max().unwrap_or(0) as f64;
    let (left, right) = (side("left"), side("right"));
    let most = left.max(right);
    if most == 0.0 { 0 } else { ((right - left) / most * 100.0).round() as i32 }
}
/// The level of each channel for a volume and balance
fn levels(channels: &[String], percent: i32, balance: i32) -> Vec<i32> {
    let part = |c: &String| match balance {
        b if b > 0 && c.contains("left") => 100 - b,
        b if b < 0 && c.contains("right") => 100 + b,
        _ => 100,
    };
    channels.iter().map(|c| (percent as f64 * part(c) as f64 / 100.0).round() as i32).collect()
}
#[derive(Clone, PartialEq, Debug)]
pub struct Card {
    pub id: String,
    pub name: String,
    pub active: String,
    pub profiles: Vec<(String, String)>,
}
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Sound {
    pub outputs: Vec<Volume>,
    pub output: String,
    pub inputs: Vec<Volume>,
    pub input: String,
    pub apps: Vec<Volume>,
    pub cards: Vec<Card>,
}

pub fn sound() -> Res<Sound> {
    let list = |kind: &str| -> Res<Vec<Value>> {
        let out = run(&["pactl", "--format=json", "list", kind])
            .map_err(|e| if e.contains("onnection") { "The sound service isn't running. Install pipewire-pulse, or log in again.".into() } else { e })?;
        serde_json::from_str(if out.trim().is_empty() { "[]" } else { &out }).map_err(|_| "The sound service gave an unexpected answer.".into())
    };
    let text = |v: &Value| v.as_str().unwrap_or("").to_owned();
    let volume = |v: &Value, id: String, name: String| {
        let read = |c: &Value| c["value_percent"].as_str().and_then(|p| p.trim_matches(['%', ' ']).parse().ok()).unwrap_or(0);
        let all: Vec<(String, i32)> = v["volume"].as_object().map(|o| o.iter().map(|(k, c)| (k.clone(), read(c))).collect()).unwrap_or_default();
        Volume { id, name, percent: all.iter().map(|l| l.1).max().unwrap_or(0), mute: v["mute"] == true, balance: balance_of(&all), channels: all.into_iter().map(|l| l.0).collect() }
    };
    let devices = |kind: &str| -> Res<Vec<Volume>> { Ok(list(kind)?.iter().map(|v| volume(v, text(&v["name"]), text(&v["description"]))).collect()) };
    let apps = list("sink-inputs")?;
    let cards = list("cards")?;
    Ok(Sound {
        outputs: devices("sinks")?,
        output: run(&["pactl", "get-default-sink"])?.trim().into(),
        inputs: devices("sources")?.into_iter().filter(|d| !d.id.ends_with(".monitor")).collect(),
        input: run(&["pactl", "get-default-source"])?.trim().into(),
        apps: apps
            .iter()
            .map(|v| {
                let p = &v["properties"];
                let name = p["application.name"].as_str().or(p["media.name"].as_str()).unwrap_or("App").to_owned();
                volume(v, v["index"].to_string(), name)
            })
            .collect(),
        cards: cards
            .iter()
            .map(|c| Card {
                id: text(&c["name"]),
                name: c["properties"]["device.description"].as_str().unwrap_or(c["name"].as_str().unwrap_or("")).into(),
                active: text(&c["active_profile"]),
                profiles: c["profiles"]
                    .as_object()
                    .map(|o| o.iter().filter(|(_, p)| p["available"] != false).map(|(k, p)| (k.clone(), text(&p["description"]))).collect())
                    .unwrap_or_default(),
            })
            .collect(),
    })
}

/// kind: sink, source or sink-input. Volume and balance go together, or one would undo the other.
pub fn set_volume(kind: &str, id: &str, channels: &[String], percent: i32, balance: i32) -> Res<()> {
    let mut command = vec!["pactl".to_owned(), format!("set-{kind}-volume"), id.to_owned()];
    command.extend(levels(channels, percent.clamp(0, 150), balance.clamp(-100, 100)).iter().map(|l| format!("{l}%")));
    done(run(&command))
}
/// Louder or quieter on the current output, for the volume keys. Keeps the balance.
pub fn step_volume(step: i32) -> Res<()> {
    let now = sound()?;
    let out = now.outputs.iter().find(|v| v.id == now.output).ok_or("No sound output was found.")?;
    if step > 0 && out.mute {
        set_mute("sink", &out.id, false)?;
    }
    // Quieter always works; louder stops at 100%
    let percent = (out.percent + step).clamp(0, out.percent.max(100));
    set_volume("sink", &out.id, &out.channels, percent, out.balance)
}
pub fn set_mute(kind: &str, id: &str, on: bool) -> Res<()> {
    done(run(&["pactl", &format!("set-{kind}-mute"), id, if on { "1" } else { "0" }]))
}
pub fn set_default_sound(kind: &str, id: &str) -> Res<()> {
    done(run(&["pactl", &format!("set-default-{kind}"), id]))
}

// ---------- brightness ----------
pub fn brightness() -> Res<Option<i32>> {
    let out = quiet(&["brightnessctl", "--class=backlight", "-m"]);
    Ok(out.lines().find_map(|l| l.split(',').nth(3)?.trim_end_matches('%').parse().ok()))
}
pub fn set_brightness(percent: i32) -> Res<()> {
    done(run(&["brightnessctl", "-q", "--class=backlight", "set", &format!("{}%", percent.max(1))]))
}

// ---------- how busy the computer is ----------
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Load {
    /// Percent
    pub cpu: i32,
    pub memory: i32,
    pub memory_text: String,
    pub heat: Option<i32>,
}
pub fn load() -> Res<Load> {
    let sample = || -> (f64, f64) {
        let text = fs::read_to_string("/proc/stat").unwrap_or_default();
        let n: Vec<f64> = text.lines().next().unwrap_or("").split_whitespace().skip(1).take(8).filter_map(|x| x.parse().ok()).collect();
        (n.iter().sum(), n.get(3).unwrap_or(&0.0) + n.get(4).unwrap_or(&0.0))
    };
    let (all, idle) = sample();
    std::thread::sleep(Duration::from_millis(300));
    let (all2, idle2) = sample();
    let mem = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let kib = |key: &str| found(&format!(r"{key}:\s+(\d+)"), &mem).and_then(|m| m.parse::<f64>().ok()).unwrap_or(0.0);
    let (total, free) = (kib("MemTotal").max(1.0), kib("MemAvailable"));
    let heat = entries("/sys/class/hwmon").into_iter().find(|f| ["k10temp", "coretemp", "zenpower", "cpu_thermal"].contains(&fs::read_to_string(f.join("name")).unwrap_or_default().trim()));
    Ok(Load {
        cpu: if all2 > all { (100.0 * (1.0 - (idle2 - idle) / (all2 - all))).round() as i32 } else { 0 },
        memory: (100.0 * (1.0 - free / total)).round() as i32,
        memory_text: format!("{:.1} of {:.1} GiB", (total - free) / 1048576.0, total / 1048576.0),
        heat: heat.and_then(|f| fs::read_to_string(f.join("temp1_input")).ok()).and_then(|t| Some(t.trim().parse::<i32>().ok()? / 1000)),
    })
}

// ---------- power ----------
#[derive(Clone, PartialEq, Debug)]
pub struct Battery {
    pub percent: i32,
    pub status: String,
    pub health: Option<i32>,
    pub cycles: Option<i32>,
    /// Power going in or out right now
    pub watts: Option<f64>,
    /// Until empty or full
    pub minutes: Option<i64>,
}
impl Battery {
    pub fn time(&self) -> Option<String> {
        let m = self.minutes?;
        let what = if self.status == "Charging" { "until full" } else { "left" };
        Some(if m >= 60 { format!("{} h {} min {what}", m / 60, m % 60) } else { format!("{m} min {what}") })
    }
}
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Power {
    pub batteries: Vec<Battery>,
    /// None: the tool isn't installed
    pub profiles: Option<Vec<String>>,
    pub profile: String,
    /// (logind setting, action), only on laptops
    pub lid: Vec<(String, String)>,
}
pub const LID_KEYS: [&str; 2] = ["HandleLidSwitch", "HandleLidSwitchExternalPower"];
pub const LID_ACTIONS: [(&str, &str); 5] =
    [("suspend", "Sleep"), ("hibernate", "Hibernate"), ("lock", "Lock"), ("poweroff", "Shut down"), ("ignore", "Do nothing")];

fn entries(folder: impl AsRef<Path>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(folder).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    out.sort();
    out
}

pub fn batteries(root: &Path) -> Vec<Battery> {
    let read = |folder: &Path, name: &str| fs::read_to_string(folder.join(name)).unwrap_or_default().trim().to_owned();
    entries(root)
        .into_iter()
        .filter(|f| read(f, "type") == "Battery" && read(f, "scope") != "Device")
        .map(|f| {
            let number = |name: &str| read(&f, name).parse::<f64>().unwrap_or(0.0);
            let first = |a: f64, b: f64| if a > 0.0 { a } else { b };
            let full = first(number("energy_full"), number("charge_full"));
            let design = first(number("energy_full_design"), number("charge_full_design"));
            // Some batteries report energy in µWh, others charge in µAh
            let by_energy = number("energy_full") > 0.0;
            let (now, rate) = if by_energy { (number("energy_now"), number("power_now")) } else { (number("charge_now"), number("current_now")) };
            let rate = rate.abs();
            let status = read(&f, "status");
            let to_go = match status.as_str() { "Charging" => Some(full - now), "Discharging" => Some(now), _ => None };
            let watts = if number("power_now") != 0.0 { number("power_now").abs() / 1e6 } else { number("current_now").abs() * number("voltage_now") / 1e12 };
            Battery {
                percent: number("capacity") as i32,
                minutes: to_go.filter(|g| rate > 0.0 && *g > 0.0).map(|g| (g / rate * 60.0) as i64).filter(|m| *m < 6000),
                watts: Some((watts * 10.0).round() / 10.0).filter(|w| *w > 0.0),
                status,
                health: (design > 0.0).then(|| (100.0 * full / design).round() as i32),
                cycles: Some(number("cycle_count") as i32).filter(|c| *c > 0),
            }
        })
        .collect()
}

pub fn power() -> Res<Power> {
    let profiles = have("powerprofilesctl").then(|| {
        let list = quiet(&["powerprofilesctl", "list"]);
        Regex::new(r"(?m)^[* ] ([a-z-]+):$").unwrap().captures_iter(&list).map(|c| c[1].to_owned()).collect::<Vec<_>>()
    });
    let mut lid = vec![];
    if !entries("/proc/acpi/button/lid").is_empty() {
        for key in LID_KEYS {
            let out = quiet(&["busctl", "get-property", "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager", key]);
            lid.push((key.to_owned(), found(r#""(.+)""#, &out).unwrap_or("suspend").to_owned()));
        }
    }
    Ok(Power { batteries: batteries(Path::new("/sys/class/power_supply")), profile: quiet(&["powerprofilesctl", "get"]).trim().into(), profiles, lid })
}

pub fn set_profile(name: &str) -> Res<()> {
    done(run(&["powerprofilesctl", "set", name]))
}

pub fn set_lid(actions: &[(String, String)]) -> Res<()> {
    if actions.iter().any(|(k, v)| !LID_KEYS.contains(&k.as_str()) || !LID_ACTIONS.iter().any(|a| a.0 == v)) {
        return Err("That lid action isn't available.".into());
    }
    let mut text = "# Written by Desktop Studio\n[Login]\n".to_owned();
    for (k, v) in actions {
        text += &format!("{k}={v}\n");
    }
    // The text travels as an argument, so there is no temporary file to tamper with.
    let script = r#"mkdir -p /etc/systemd/logind.conf.d && printf '%s' "$1" > /etc/systemd/logind.conf.d/50-desktop-studio.conf && systemctl reload systemd-logind"#;
    done(run_long(&["pkexec", "sh", "-c", script, "sh", &text]))
}

// ---------- date, time and language ----------
#[derive(Clone, PartialEq, Debug)]
pub struct Clock {
    pub zone: String,
    pub auto: bool,
    pub zones: Vec<String>,
}
pub fn clock() -> Res<Clock> {
    let show = run(&["timedatectl", "show"])?;
    let get = |key: &str| show.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('=')).unwrap_or("").to_owned();
    let zones = run(&["timedatectl", "list-timezones"])?.split_whitespace().map(str::to_owned).collect();
    Ok(Clock { zone: get("Timezone"), auto: get("NTP") == "yes", zones })
}
pub fn set_zone(zone: &str) -> Res<()> {
    done(run_long(&["timedatectl", "set-timezone", zone]))
}
pub fn set_auto_time(on: bool) -> Res<()> {
    done(run_long(&["timedatectl", "set-ntp", if on { "true" } else { "false" }]))
}
pub fn set_time(text: &str) -> Res<()> {
    if !matches(r"^\d{4}-\d\d-\d\d \d\d:\d\d(:\d\d)?$", text) {
        return Err("Write the time like 2026-12-25 21:30.".into());
    }
    done(run_long(&["timedatectl", "set-time", text]))
}

#[derive(Clone, PartialEq, Debug)]
pub struct Language {
    pub lang: String,
    pub formats: String,
    pub ready: Vec<String>,
    pub available: Vec<String>,
    pub layout: String,
    pub variant: String,
}
pub fn language() -> Res<Language> {
    let status = quiet(&["localectl", "status"]);
    let get = |pattern: &str| found(pattern, &status).unwrap_or("").to_owned();
    let ready: Vec<String> = quiet(&["localectl", "list-locales"])
        .split_whitespace()
        .filter(|l| !["c.utf-8", "c.utf8", "c", "posix"].contains(&l.to_lowercase().as_str()))
        .map(str::to_owned)
        .collect();
    let plain = |l: &str| l.to_lowercase().replace('-', "");
    let have: BTreeSet<String> = ready.iter().map(|l| plain(l)).collect();
    let available = fs::read_to_string("/usr/share/i18n/SUPPORTED")
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once(' '))
        .filter(|(name, set)| set.trim() == "UTF-8" && !name.starts_with('#') && !have.contains(&plain(name)))
        .map(|(name, _)| name.to_owned())
        .collect();
    Ok(Language { lang: get(r"LANG=(\S+)"), formats: get(r"LC_TIME=(\S+)"), ready, available, layout: get(r"X11 Layout: (.*)"), variant: get(r"X11 Variant: (.*)") })
}
pub fn set_language(lang: &str, formats: &str) -> Res<()> {
    let mut command = vec!["localectl".to_owned(), "set-locale".into(), format!("LANG={lang}")];
    if !formats.is_empty() && formats != lang {
        command.extend(["LC_TIME", "LC_NUMERIC", "LC_MONETARY", "LC_PAPER", "LC_MEASUREMENT"].map(|k| format!("{k}={formats}")));
    }
    done(run_long(&command))
}
pub fn add_language(name: &str) -> Res<()> {
    if !matches(r"^[a-z]{2,3}(_[A-Z]{2})?(\.UTF-8)?(@[a-z]+)?$", name) {
        return Err("Choose a language from the list.".into());
    }
    let script = r#"l="$1 UTF-8"; grep -qxF "$l" /etc/locale.gen || printf '%s\n' "$l" >> /etc/locale.gen; locale-gen"#;
    done(run_long(&["pkexec", "sh", "-c", script, "sh", name]))
}
pub fn set_system_layout(layout: &str, variant: &str) -> Res<()> {
    if !matches(r"^[a-z,]+$", layout) || !matches(r"^[A-Za-z0-9_,-]*$", variant) {
        return Err("Layouts are codes such as us or us,in.".into());
    }
    done(run_long(&["localectl", "set-x11-keymap", layout, "", variant]))
}

// ---------- people ----------
#[derive(Clone, PartialEq, Debug)]
pub struct Person {
    pub name: String,
    pub full: String,
    pub id: u32,
    pub home: String,
    pub shell: String,
    pub admin: bool,
    pub me: bool,
    pub groups: Vec<String>,
    /// Logged in right now
    pub online: bool,
}
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Accounts {
    pub people: Vec<Person>,
    pub shells: Vec<String>,
    /// Groups worth offering, with what they allow. Only those that exist here.
    pub groups: Vec<(String, &'static str)>,
}
const ADMINS: [&str; 2] = ["wheel", "sudo"];
const GROUPS: [(&str, &str); 12] = [
    ("audio", "Direct access to sound cards. Normally not needed."),
    ("video", "Direct access to cameras and screen brightness."),
    ("input", "Read all keyboards and mice, for tools such as key remappers."),
    ("storage", "Manage removable drives."),
    ("lp", "Manage printers."),
    ("scanner", "Use scanners."),
    ("uucp", "Use serial ports, for example for Arduino boards."),
    ("wireshark", "Capture network traffic."),
    ("kvm", "Run virtual machines at full speed."),
    ("libvirt", "Manage virtual machines."),
    ("docker", "Use Docker. This gives full control of the computer."),
    ("gamemode", "Let games raise their priority."),
];

pub fn read_people(passwd: &str, group: &str, me: u32, online: &[String]) -> Vec<Person> {
    let groups: Vec<Vec<&str>> = group.lines().map(|l| l.split(':').collect()).filter(|p: &Vec<&str>| p.len() == 4).collect();
    let mut out: Vec<Person> = passwd
        .lines()
        .map(|l| l.split(':').collect::<Vec<_>>())
        .filter(|p| p.len() == 7)
        .filter_map(|p| {
            let id: u32 = p[2].parse().ok()?;
            let person = (1000..60000).contains(&id) && !p[6].ends_with("nologin") && !p[6].ends_with("false");
            let inside: Vec<String> = groups.iter().filter(|g| g[3].split(',').any(|m| m == p[0]) || g[2] == p[3]).map(|g| g[0].to_owned()).collect();
            (id == me || person).then(|| Person {
                name: p[0].into(),
                full: p[4].split(',').next().unwrap_or("").into(),
                id,
                home: p[5].into(),
                shell: p[6].into(),
                admin: id == 0 || inside.iter().any(|g| ADMINS.contains(&g.as_str())),
                me: id == me,
                online: online.iter().any(|o| o == p[0]),
                groups: inside,
            })
        })
        .collect();
    out.sort_by_key(|p| (!p.me, p.name.clone()));
    out
}
pub fn accounts() -> Res<Accounts> {
    let read = |path: &str| fs::read_to_string(path).unwrap_or_default();
    let group = read("/etc/group");
    let online: Vec<String> = quiet(&["loginctl", "list-users", "--no-legend"]).lines().filter_map(|l| Some(l.split_whitespace().nth(1)?.to_owned())).collect();
    let exists = |name: &str| group.lines().any(|l| l.split(':').next() == Some(name));
    let mut shells: Vec<String> = vec![];
    for shell in read("/etc/shells").lines().map(str::trim).filter(|l| l.starts_with('/') && Path::new(l).is_file()) {
        // /bin and /usr/bin are the same folder on Arch, so each shell is listed twice
        let name = shell.rsplit('/').next().unwrap_or("");
        if !["git-shell", "nologin", "false", "systemd-home-fallback-shell", "tmux", "screen"].contains(&name) && !shells.iter().any(|s| s.rsplit('/').next() == Some(name)) {
            shells.push(shell.to_owned());
        }
    }
    Ok(Accounts {
        people: read_people(&read("/etc/passwd"), &group, uid(), &online),
        shells,
        groups: GROUPS.iter().filter(|g| exists(g.0)).map(|g| (g.0.to_owned(), g.1)).collect(),
    })
}
pub fn people() -> Res<Vec<Person>> {
    accounts().map(|a| a.people)
}
pub fn my_name() -> String {
    people().ok().and_then(|l| l.into_iter().find(|p| p.me)).map(|p| p.name).unwrap_or_default()
}
fn check_name(name: &str) -> Res<()> {
    if matches(r"^[a-z_][a-z0-9_-]{0,31}$", name) {
        Ok(())
    } else {
        Err("User names use small letters, digits, - and _, and start with a letter.".into())
    }
}
fn not_me(name: &str, what: &str) -> Res<()> {
    check_name(name)?;
    if name == my_name() { Err(format!("You can't {what} the account you're using.")) } else { Ok(()) }
}
pub fn set_full_name(name: &str, full: &str) -> Res<()> {
    check_name(name)?;
    if full.contains([':', ',', '=']) || full.chars().any(char::is_control) {
        return Err("Names can't contain : , or =.".into());
    }
    done(run_long(&["pkexec", "usermod", "-c", full, name]))
}
/// In a terminal, because passwd asks for the new password there.
pub fn add_person(name: &str, admin: bool) -> Res<()> {
    check_name(name)?;
    if fs::read_to_string("/etc/passwd").unwrap_or_default().lines().any(|l| l.split(':').next() == Some(name)) {
        return Err(format!("{name} already exists."));
    }
    let groups = if admin { " -G wheel" } else { "" };
    terminal(&format!("echo 'Creating {name}'; sudo useradd -m{groups} {name} && sudo passwd {name}"))
}
pub fn change_password(name: &str, me: bool) -> Res<()> {
    check_name(name)?;
    terminal(&if me { "passwd".to_owned() } else { format!("sudo passwd {name}") })
}
/// The person has to choose a new password at the next login.
pub fn expire_password(name: &str) -> Res<()> {
    not_me(name, "expire the password of")?;
    done(run_long(&["pkexec", "passwd", "--expire", name]))
}
pub fn set_admin(name: &str, on: bool) -> Res<()> {
    check_name(name)?;
    if !on && !people()?.iter().any(|p| p.admin && p.name != name && p.id != 0) {
        return Err(format!("{name} is the only administrator. Make someone else one first, or nobody could manage this computer."));
    }
    set_group(name, "wheel", on)
}
pub fn set_group(name: &str, group: &str, on: bool) -> Res<()> {
    check_name(name)?;
    if group != "wheel" && !GROUPS.iter().any(|g| g.0 == group) {
        return Err("That group can't be changed here.".into());
    }
    done(run_long(&["pkexec", "gpasswd", if on { "-a" } else { "-d" }, name, group]))
}
pub fn set_shell(name: &str, shell: &str) -> Res<()> {
    check_name(name)?;
    if !accounts()?.shells.iter().any(|s| s == shell) {
        return Err("Choose a shell from the list.".into());
    }
    done(run_long(&["pkexec", "usermod", "-s", shell, name]))
}
/// Blocks password, key and automatic logins alike. Nothing is deleted.
pub fn set_blocked(name: &str, on: bool) -> Res<()> {
    not_me(name, "block")?;
    let days = if on { "1" } else { "" }; // day 1 of 1970, so already over
    done(run_long(&["pkexec", "usermod", if on { "-L" } else { "-U" }, "-e", days, name]))
}
pub fn sign_out(name: &str) -> Res<()> {
    not_me(name, "sign out")?;
    done(run_long(&["loginctl", "terminate-user", name]))
}
pub fn remove_person(name: &str, files: bool) -> Res<()> {
    not_me(name, "remove")?;
    if people()?.iter().any(|p| p.name == name && p.online) {
        return Err(format!("{name} is logged in. Sign them out first."));
    }
    let mut command = vec!["pkexec", "userdel"];
    if files {
        command.push("-r");
    }
    command.push(name);
    // 12: removed, but the home folder could not be deleted completely
    done(run_with(&command, Run { seconds: 300, ok: &[0, 12], ..Run::default() }))
}

// ---------- apps ----------
pub const APP_KINDS: [(&str, &[&str]); 15] = [
    ("Web browser", &["text/html", "x-scheme-handler/http", "x-scheme-handler/https"]),
    ("File manager", &["inode/directory"]),
    ("Email", &["x-scheme-handler/mailto"]),
    ("Text files", &["text/plain"]),
    ("PDF files", &["application/pdf"]),
    ("Pictures", &["image/png", "image/jpeg", "image/webp", "image/gif", "image/bmp", "image/tiff"]),
    ("Videos", &["video/mp4", "video/x-matroska", "video/webm", "video/quicktime", "video/x-msvideo"]),
    ("Music", &["audio/mpeg", "audio/flac", "audio/ogg", "audio/x-wav", "audio/mp4"]),
    ("Archives", &["application/zip", "application/x-tar", "application/x-compressed-tar", "application/x-7z-compressed", "application/x-xz-compressed-tar"]),
    ("Documents", &["application/vnd.openxmlformats-officedocument.wordprocessingml.document", "application/msword", "application/vnd.oasis.opendocument.text", "application/rtf"]),
    ("Spreadsheets", &["application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", "application/vnd.ms-excel", "application/vnd.oasis.opendocument.spreadsheet", "text/csv"]),
    ("Presentations", &["application/vnd.openxmlformats-officedocument.presentationml.presentation", "application/vnd.ms-powerpoint", "application/vnd.oasis.opendocument.presentation"]),
    ("E-books", &["application/epub+zip", "application/x-mobipocket-ebook"]),
    ("Calendar", &["text/calendar", "x-scheme-handler/webcal"]),
    ("Torrents", &["application/x-bittorrent", "x-scheme-handler/magnet"]),
];

/// The [Desktop Entry] section of a .desktop file.
pub fn read_desktop(path: &Path) -> HashMap<String, String> {
    let text = String::from_utf8_lossy(&fs::read(path).unwrap_or_default()).into_owned();
    let mut inside = false;
    let mut out = HashMap::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[Desktop Entry]";
        } else if let (true, Some((k, v))) = (inside && !line.starts_with('#'), line.split_once('=')) {
            out.entry(k.trim().to_owned()).or_insert_with(|| v.trim().to_owned());
        }
    }
    out
}
fn search_path(name: &str, fallback: &str) -> Vec<PathBuf> {
    let value = std::env::var(name).ok().filter(|v| !v.is_empty()).unwrap_or(fallback.into());
    value.split(':').filter(|d| !d.is_empty()).map(PathBuf::from).collect()
}
pub fn data_dirs() -> Vec<PathBuf> {
    [vec![data_home()], search_path("XDG_DATA_DIRS", "/usr/local/share:/usr/share")].concat()
}
fn walk(folder: &Path, depth: usize, each: &mut dyn FnMut(&Path)) {
    for path in entries(folder) {
        if path.is_dir() && !path.is_symlink() && depth > 0 {
            walk(&path, depth - 1, each);
        } else {
            each(&path);
        }
    }
}

type Apps = BTreeMap<String, HashMap<String, String>>;
fn installed_apps() -> Apps {
    let mut apps = Apps::new();
    for base in data_dirs().iter().map(|d| d.join("applications")) {
        walk(&base, 4, &mut |path| {
            if path.extension() == Some(OsStr::new("desktop")) {
                if let Ok(inner) = path.strip_prefix(&base) {
                    apps.entry(inner.to_string_lossy().replace('/', "-")).or_insert_with(|| read_desktop(path));
                }
            }
        });
    }
    apps.retain(|_, a| a.get("Hidden").map(String::as_str) != Some("true"));
    apps
}
fn has(app: &HashMap<String, String>, key: &str, value: &str) -> bool {
    app.get(key).is_some_and(|v| v.split(';').any(|x| x == value))
}
/// (id, name) of the apps that fit, sorted by name. The one in use is always among them.
fn choices(apps: &Apps, now: &str, fits: impl Fn(&HashMap<String, String>) -> bool) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> =
        apps.iter().filter(|(id, a)| *id == now || fits(a)).map(|(id, a)| (id.clone(), a.get("Name").cloned().unwrap_or(id.clone()))).collect();
    if !now.is_empty() && !out.iter().any(|f| f.0 == now) {
        out.push((now.into(), format!("{now} (not installed)")));
    }
    out.sort_by_key(|f| f.1.to_lowercase());
    out
}
fn default_for(mime: &str) -> String {
    quiet(&["xdg-mime", "query", "default", mime]).trim().to_owned()
}

#[derive(Clone, PartialEq, Debug)]
pub struct AppKind {
    pub kind: &'static str,
    pub now: String,
    pub apps: Vec<(String, String)>,
}
pub fn default_apps() -> Res<Vec<AppKind>> {
    let apps = installed_apps();
    let mut out: Vec<AppKind> = APP_KINDS
        .iter()
        .map(|(kind, mimes)| {
            let now = default_for(mimes[0]);
            AppKind { kind, apps: choices(&apps, &now, |a| has(a, "MimeType", mimes[0])), now }
        })
        .collect();
    // The freedesktop list that xdg-terminal-exec reads too
    let list = fs::read_to_string(config_dir().join("xdg-terminals.list")).unwrap_or_default();
    let now = list.lines().map(str::trim).find(|l| l.ends_with(".desktop")).unwrap_or("kitty.desktop").to_owned();
    let terminals = choices(&apps, &now, |a| has(a, "Categories", "TerminalEmulator"));
    out.insert(2, AppKind { kind: TERMINAL, apps: terminals, now });
    Ok(out)
}
pub const TERMINAL: &str = "Terminal";
pub fn set_default_app(kind: &str, id: &str) -> Res<()> {
    if kind == TERMINAL {
        let path = config_dir().join("xdg-terminals.list");
        let old = fs::read_to_string(&path).unwrap_or_default();
        let rest: String = old.lines().filter(|l| l.trim() != id).map(|l| format!("{l}\n")).collect();
        return crate::settings::write(&path, &format!("{id}\n{rest}"));
    }
    let mimes = APP_KINDS.iter().find(|k| k.0 == kind).ok_or("Unknown kind of file.")?.1;
    done(run(&[&["xdg-mime", "default", id], mimes].concat()))
}

/// What opens files with this ending: (type, app in use, all apps).
/// Apps made for the type come first, then every app that opens files.
pub fn apps_for(ending: &str) -> Res<(String, String, Vec<(String, String)>)> {
    let ending = ending.trim().trim_start_matches(['*', '.']).to_lowercase();
    if !matches(r"^[a-z0-9][a-z0-9.+_-]{0,19}$", &ending) {
        return Err("Write a file ending such as svg or blend.".into());
    }
    let (mime, _) = gtk::gio::content_type_guess(Some(format!("file.{ending}")), None::<&[u8]>);
    if mime == "application/octet-stream" {
        return Err(format!("This computer doesn't know the file type .{ending}. Installing an app for it usually fixes that."));
    }
    let apps = installed_apps();
    let now = default_for(&mime);
    let mut list = choices(&apps, &now, |a| has(a, "MimeType", &mime));
    let opens = |a: &HashMap<String, String>| a.get("NoDisplay").map(String::as_str) != Some("true") && a.get("Exec").is_some_and(|e| ["%f", "%F", "%u", "%U"].iter().any(|c| e.contains(c)));
    for other in choices(&apps, "", opens) {
        if !list.iter().any(|x| x.0 == other.0) {
            list.push(other);
        }
    }
    Ok((mime.into(), now, list))
}
pub fn set_app_for(mime: &str, id: &str) -> Res<()> {
    done(run(&["xdg-mime", "default", id, mime]))
}

#[derive(Clone, PartialEq, Debug)]
pub struct StartupApp {
    pub file: String,
    pub path: PathBuf,
    pub name: String,
    pub on: bool,
}
/// Apps that ask to start at login through the standard autostart folders.
pub fn autostart() -> Res<Vec<StartupApp>> {
    let mut out: Vec<StartupApp> = vec![];
    let mut seen = BTreeSet::new();
    for base in [vec![config_dir()], search_path("XDG_CONFIG_DIRS", "/etc/xdg")].concat() {
        for path in entries(base.join("autostart")).into_iter().filter(|p| p.extension() == Some(OsStr::new("desktop"))) {
            let file = path.file_name().unwrap().to_string_lossy().into_owned();
            let entry = read_desktop(&path);
            let has = |key: &str| entry.get(key).map(|v| v.split(';').filter(|x| !x.is_empty()).map(str::to_owned).collect::<Vec<_>>()).unwrap_or_default();
            let (only, not) = (has("OnlyShowIn"), has("NotShowIn"));
            if entry.is_empty() || !seen.insert(file.clone()) || (!only.is_empty() && !only.contains(&"niri".into())) || not.contains(&"niri".into()) {
                continue;
            }
            let on = entry.get("Hidden").map(|h| h.to_lowercase()) != Some("true".into());
            out.push(StartupApp { name: entry.get("Name").cloned().unwrap_or(file.clone()), file, path, on });
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    Ok(out)
}
pub fn set_autostart(app: &StartupApp, on: bool) -> Res<()> {
    let text = fs::read_to_string(&app.path).map_err(|e| e.to_string())?;
    let mut out = String::new();
    for line in text.lines().filter(|l| !l.starts_with("Hidden=")) {
        out += line;
        out.push('\n');
        if !on && line.trim() == "[Desktop Entry]" {
            out += "Hidden=true\n";
        }
    }
    let folder = config_dir().join("autostart");
    fs::create_dir_all(&folder).and_then(|_| fs::write(folder.join(&app.file), out)).map_err(|e| e.to_string())
}

// ---------- GTK apps ----------
pub const FACE: &str = "org.gnome.desktop.interface";
pub const PRIVACY: &str = "org.gnome.desktop.privacy";
pub const A11Y: &str = "org.gnome.desktop.a11y.interface";
pub const A11Y_APPS: &str = "org.gnome.desktop.a11y.applications";

pub fn gget(schema: &str, key: &str) -> Option<String> {
    let raw = quiet(&["gsettings", "get", schema, key]);
    let raw = raw.trim();
    let text = raw.strip_prefix('\'').and_then(|r| r.strip_suffix('\'')).or(raw.strip_prefix('"').and_then(|r| r.strip_suffix('"')));
    (!raw.is_empty()).then(|| text.unwrap_or(raw).to_owned())
}
pub fn gset(schema: &str, key: &str, value: &str) -> Res<()> {
    done(run(&["gsettings", "set", schema, key, value]))
}

#[derive(Clone, PartialEq, Debug)]
pub struct Look {
    pub themes: Vec<String>,
    pub icons: Vec<String>,
    pub values: HashMap<&'static str, String>,
}
/// None if the settings store isn't installed.
pub fn look() -> Res<Option<Look>> {
    let mut values = HashMap::new();
    for key in ["color-scheme", "gtk-theme", "icon-theme", "font-name", "document-font-name", "monospace-font-name", "font-antialiasing", "font-hinting"] {
        match gget(FACE, key) {
            Some(v) => values.insert(key, v),
            None if key == "color-scheme" => return Ok(None),
            None => continue,
        };
    }
    let list = |kind: &str, fits: &dyn Fn(&Path) -> bool| -> BTreeSet<String> {
        let folders = data_dirs().into_iter().flat_map(|d| entries(d.join(kind)));
        folders.filter(|p| fits(p)).filter_map(|p| Some(p.file_name()?.to_string_lossy().into_owned())).collect()
    };
    let mut themes = list("themes", &|p| p.join("gtk-3.0").is_dir());
    themes.insert("Adwaita".into());
    let mut icons = list("icons", &|p| fs::read(p.join("index.theme")).is_ok_and(|t| String::from_utf8_lossy(&t).contains("\nDirectories=")));
    icons.remove("hicolor");
    icons.remove("default");
    Ok(Some(Look { themes: themes.into_iter().collect(), icons: icons.into_iter().collect(), values }))
}

#[derive(Clone, PartialEq, Debug)]
pub struct Access {
    pub scale: f64,
    pub motion: bool,
    pub contrast: Option<bool>,
    pub reader: bool,
    pub orca: bool,
    pub thin_bars: bool,
}
pub fn accessibility() -> Res<Option<Access>> {
    let Some(scale) = gget(FACE, "text-scaling-factor") else { return Ok(None) };
    let on = |schema: &str, key: &str| gget(schema, key).map(|v| v == "true");
    Ok(Some(Access {
        scale: scale.parse().unwrap_or(1.0),
        motion: on(FACE, "enable-animations").unwrap_or(true),
        contrast: on(A11Y, "high-contrast"),
        reader: on(A11Y_APPS, "screen-reader-enabled").unwrap_or(false),
        orca: have("orca"),
        thin_bars: on(FACE, "overlay-scrolling").unwrap_or(true),
    }))
}
pub fn set_reader(on: bool) -> Res<()> {
    gset(A11Y_APPS, "screen-reader-enabled", if on { "true" } else { "false" })?;
    if on {
        start(&["orca", "--replace"])
    } else {
        quiet(&["pkill", "-x", "-u", &uid().to_string(), "orca"]);
        Ok(())
    }
}

// ---------- printers ----------
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Printers {
    pub installed: bool,
    pub on: bool,
    pub list: Vec<String>,
    pub default: String,
    pub jobs: usize,
}
pub fn printers() -> Res<Printers> {
    if !have("lpstat") {
        return Ok(Printers::default());
    }
    if !service_on("cups.service") && !service_on("cups.socket") {
        return Ok(Printers { installed: true, ..Default::default() });
    }
    Ok(Printers {
        installed: true,
        on: true,
        list: quiet(&["lpstat", "-e"]).split_whitespace().map(str::to_owned).collect(),
        default: found(r"destination: (\S+)", &quiet(&["lpstat", "-d"])).unwrap_or("").to_owned(),
        jobs: quiet(&["lpstat", "-o"]).lines().count(),
    })
}

// ---------- storage ----------
#[derive(Clone, PartialEq, Debug)]
pub struct Drive {
    pub path: String,
    pub name: String,
    pub fs: String,
    pub size: u64,
    pub total: u64,
    pub used: u64,
    pub mounts: Vec<String>,
    pub removable: bool,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Storage {
    pub drives: Vec<Drive>,
    pub trash: u64,
    pub packages: u64,
}
fn number(v: &Value) -> u64 {
    v.as_u64().or_else(|| v.as_str()?.parse().ok()).unwrap_or(0)
}
pub fn read_drives(json: &str) -> Res<Vec<Drive>> {
    fn visit(node: &Value, removable: bool, model: &str, out: &mut Vec<Drive>) {
        let removable = removable || node["hotplug"] == true || node["rm"] == true;
        let model = node["model"].as_str().map(str::trim).filter(|m| !m.is_empty()).unwrap_or(model);
        let mounts: Vec<String> = node["mountpoints"].as_array().map(|a| a.iter().filter_map(|m| Some(m.as_str()?.to_owned())).collect()).unwrap_or_default();
        let path = node["path"].as_str().unwrap_or("");
        if let Some(fs) = node["fstype"].as_str().filter(|f| !["swap", "crypto_LUKS", "LVM2_member", "linux_raid_member"].contains(f)) {
            if node["type"] != "loop" && !out.iter().any(|d| d.path == path) {
                let name = node["label"].as_str().filter(|l| !l.is_empty()).or(Some(model).filter(|m| !m.is_empty())).or(node["name"].as_str()).unwrap_or("Disk");
                out.push(Drive {
                    path: path.into(),
                    name: name.into(),
                    fs: fs.into(),
                    size: number(&node["size"]),
                    total: number(&node["fssize"]),
                    used: number(&node["fsused"]),
                    mounts,
                    removable,
                });
            }
        }
        for child in node["children"].as_array().into_iter().flatten() {
            visit(child, removable, model, out);
        }
    }
    let all: Value = serde_json::from_str(json).map_err(|_| "The list of disks couldn't be read.")?;
    let mut out = vec![];
    for node in all["blockdevices"].as_array().into_iter().flatten() {
        visit(node, false, "", &mut out);
    }
    Ok(out)
}
fn folder_size(folder: &Path) -> u64 {
    let mut sum = 0;
    walk(folder, 40, &mut |p| sum += fs::symlink_metadata(p).map(|m| m.len()).unwrap_or(0));
    sum
}
pub fn storage() -> Res<Storage> {
    let out = run(&["lsblk", "-J", "-b", "-o", "NAME,PATH,LABEL,MODEL,SIZE,FSTYPE,FSSIZE,FSUSED,MOUNTPOINTS,RM,HOTPLUG,TYPE"])?;
    Ok(Storage { drives: read_drives(&out)?, trash: folder_size(&data_home().join("Trash/files")), packages: folder_size(Path::new("/var/cache/pacman/pkg")) })
}
pub fn human(bytes: u64) -> String {
    let (mut n, mut unit) = (bytes as f64, "B");
    for next in ["KB", "MB", "GB", "TB"] {
        if n < 1000.0 {
            break;
        }
        n /= 1000.0;
        unit = next;
    }
    if n >= 10.0 || unit == "B" {
        format!("{n:.0} {unit}")
    } else {
        format!("{n:.1} {unit}")
    }
}

// ---------- updates ----------
#[derive(Clone, PartialEq, Debug)]
pub struct Updates {
    /// name, old, new
    pub list: Vec<(String, String, String)>,
    pub last: String,
    pub command: String,
}
pub fn updates() -> Res<Updates> {
    if !have("checkupdates") {
        return Err("Install pacman-contrib to check for updates.".into());
    }
    if !have("fakeroot") {
        return Err("Install fakeroot to check for updates. In a terminal: sudo pacman -S fakeroot".into());
    }
    let helper = ["paru", "yay"].into_iter().find(|h| have(h));
    let mut text = run_with(&["checkupdates"], Run { seconds: 120, ok: &[0, 2], ..Run::default() })?;
    if let Some(helper) = helper {
        text += &run_with(&[helper, "-Qua"], Run { seconds: 120, ok: &[0, 1], ..Run::default() })?;
    }
    let list = text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>()).filter(|p| p.len() >= 4).map(|p| (p[0].into(), p[1].into(), p[3].into())).collect();
    let log = fs::read("/var/log/pacman.log").unwrap_or_default();
    let last = String::from_utf8_lossy(&log).lines().rfind(|l| l.contains("starting full system upgrade")).and_then(|l| Some(l.get(1..17)?.replace('T', " "))).unwrap_or_default();
    let mut command = helper.map(|h| format!("{h} -Syu")).unwrap_or("sudo pacman -Syu".into());
    if have("flatpak") {
        command += "; flatpak update";
    }
    Ok(Updates { list, last, command })
}

/// The new version of niri-arch, or None if this is the newest
pub fn release(now: bool) -> Res<Option<String>> {
    let tool = root().join("bin/nr-upgrade");
    let mut command = vec![tool.as_os_str(), OsStr::new("check")];
    if now {
        command.push(OsStr::new("--now"));
    }
    let new = run_with(&command, Run { seconds: 40, ..Run::default() })?;
    Ok(Some(new.trim().to_owned()).filter(|v| !v.is_empty()))
}

// ---------- privacy ----------
#[derive(Clone, PartialEq, Debug)]
pub struct Privacy {
    pub recent: Option<bool>,
    pub clips: Option<usize>,
    /// None: no firewall installed
    pub firewall: Option<bool>,
}
pub fn privacy() -> Res<Privacy> {
    Ok(Privacy {
        recent: gget(PRIVACY, "remember-recent-files").map(|v| v == "true"),
        clips: have("cliphist").then(|| quiet(&["cliphist", "list"]).lines().count()),
        firewall: have("ufw").then(|| fs::read_to_string("/etc/ufw/ufw.conf").is_ok_and(|t| t.contains("ENABLED=yes"))),
    })
}
pub fn clear_recent() -> Res<()> {
    match fs::remove_file(data_home().join("recently-used.xbel")) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}
pub fn set_firewall(on: bool) -> Res<()> {
    let script = if on { "ufw --force enable && systemctl enable --now ufw" } else { "ufw disable && systemctl disable --now ufw" };
    done(run_long(&["pkexec", "sh", "-c", script]))
}

// ---------- about ----------
#[derive(Clone, PartialEq, Debug, Default)]
pub struct About {
    pub distro: String,
    /// Icon names to try, best first
    pub logos: Vec<String>,
    pub tagline: String,
    /// (title, address)
    pub links: Vec<(&'static str, String)>,
    pub host: String,
    pub sections: Vec<(&'static str, Vec<(&'static str, String)>)>,
}
/// KEY=value lines, with quotes removed
pub fn read_release(text: &str) -> HashMap<String, String> {
    text.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_owned(), v.trim().trim_matches(['"', '\'']).to_owned())).collect()
}
fn day(seconds: &str) -> String {
    let n: i64 = seconds.trim().parse().unwrap_or(0);
    if n > 0 { quiet(&["date", "-d", &format!("@{n}"), "+%d %B %Y"]).trim().to_owned() } else { String::new() }
}
/// "Waybar 0.15.0" from what a program says about its version. Some print log messages first.
fn program(name: &str, said: &str) -> String {
    let number = Regex::new(r"(?i)^(?:\S+ )?(?:version:? *)?v?(\d+(?:\.\d+)+)").unwrap();
    match said.lines().find_map(|l| number.captures(l.trim())) {
        Some(found) => format!("{name} {}", &found[1]),
        None if said.trim().is_empty() => String::new(), // not installed
        None => name.to_owned(),
    }
}
pub fn about() -> Res<About> {
    let read = |path: &str| fs::read_to_string(path).unwrap_or_default().trim().to_owned();
    let os = read_release(&fs::read_to_string("/etc/os-release").or_else(|_| fs::read_to_string("/usr/lib/os-release")).unwrap_or_default());
    let get = |key: &str| os.get(key).cloned().unwrap_or_default();
    let (cpu, memory, id) = (read("/proc/cpuinfo"), read("/proc/meminfo"), get("ID"));
    let distro = [get("PRETTY_NAME"), get("NAME")].into_iter().find(|n| !n.is_empty()).unwrap_or("Linux".into());

    let build = [get("VERSION"), get("BUILD_ID")].into_iter().find(|v| !v.is_empty()).unwrap_or_default();
    let version = if build == "rolling" { "Rolling release, always the newest".to_owned() } else { build };
    let (packages, chosen, foreign, last) = if have("pacman") {
        let count = |flag: &str| quiet(&["pacman", flag]).lines().count();
        let log = fs::read("/var/log/pacman.log").unwrap_or_default();
        let last = String::from_utf8_lossy(&log).lines().rfind(|l| l.contains("starting full system upgrade")).and_then(|l| Some(l.get(1..17)?.replace('T', " ")));
        (count("-Qq"), count("-Qqe"), count("-Qqm"), last.unwrap_or_default())
    } else {
        (0, 0, 0, String::new())
    };
    let first = |command: &[&str]| quiet(command).lines().next().unwrap_or("").trim().to_owned();
    let system = vec![
        ("Distribution", distro.clone()),
        ("Version", version),
        ("Based on", get("ID_LIKE")),
        ("Kernel", format!("Linux {}", read("/proc/sys/kernel/osrelease"))),
        ("Architecture", std::env::consts::ARCH.to_owned()),
        ("Packages", if packages > 0 { format!("{packages} installed, {chosen} chosen by you, {foreign} from the AUR or elsewhere") } else { String::new() }),
        ("Installed on", day(&quiet(&["stat", "-c", "%W", "/"]))),
        ("Last full update", last),
        ("Running for", quiet(&["uptime", "-p"]).trim().trim_start_matches("up ").to_owned()),
    ];

    let env = |key: &str| std::env::var(key).unwrap_or_default();
    let desktop = vec![
        ("Window manager", program("niri", &quiet(&["niri", "--version"]))),
        ("Display system", match env("XDG_SESSION_TYPE").as_str() { "wayland" => "Wayland".into(), "x11" => "X11".into(), _ if !env("WAYLAND_DISPLAY").is_empty() => "Wayland".into(), _ => String::new() }),
        ("Bar", program("Waybar", &quiet(&["waybar", "--version"]))),
        ("Launcher", program("Rofi", &quiet(&["rofi", "-version"]))),
        ("Login screen", first(&["pacman", "-Q", "sddm"]).replace("sddm ", "SDDM ")),
        ("Theme", crate::settings::palettes().get(&crate::settings::current_palette()).and_then(|p| p.get("name").cloned()).unwrap_or_default()),
        ("Desktop Studio", env!("CARGO_PKG_VERSION").to_owned()),
    ];

    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    let pci = quiet(&["lspci"]);
    let gpu = Regex::new(r"(?m)(?:VGA compatible|3D|Display) controller: (.*?)(?: \(rev .*\))?$").unwrap();
    let gpus: Vec<&str> = gpu.captures_iter(&pci).map(|c| c.get(1).unwrap().as_str()).collect();
    let disk: Vec<u64> = quiet(&["df", "-B1", "--output=avail,size", "/"]).lines().nth(1).unwrap_or("").split_whitespace().filter_map(|n| n.parse().ok()).collect();
    let gib = |key: &str| found(&format!(r"{key}:\s+(\d+)"), &memory).and_then(|m| m.parse::<f64>().ok()).unwrap_or(0.0) / 1024.0 / 1024.0;
    let dmi = |name: &str| Some(read(&format!("/sys/class/dmi/id/{name}"))).filter(|v| !["", "To be filled by O.E.M.", "System manufacturer", "System Product Name", "Default string"].contains(&v.as_str()));
    let (maker, model) = (dmi("sys_vendor").unwrap_or_default(), dmi("product_name").unwrap_or_default());
    let hardware = vec![
        ("Model", if model.starts_with(&maker) { model } else { format!("{maker} {model}").trim().to_owned() }),
        ("Processor", found(r"(?m)^model name\s*: (.*)$", &cpu).map(|c| format!("{c} ({threads} threads)")).unwrap_or_default()),
        ("Graphics", gpus.join("\n")),
        ("Memory", format!("{:.1} GiB", gib("MemTotal"))),
        ("Swap", if gib("SwapTotal") > 0.0 { format!("{:.1} GiB", gib("SwapTotal")) } else { String::new() }),
        ("System disk", if disk.len() == 2 { format!("{} free of {}", human(disk[0]), human(disk[1])) } else { String::new() }),
        ("Firmware", format!("{} {}", if Path::new("/sys/firmware/efi").is_dir() { "UEFI" } else { "BIOS" }, dmi("bios_version").unwrap_or_default()).trim().to_owned()),
    ];
    let keep = |rows: Vec<(&'static str, String)>| rows.into_iter().filter(|r| !r.1.is_empty()).collect::<Vec<_>>();
    let links = [("Website", "HOME_URL"), ("Documentation", "DOCUMENTATION_URL"), ("Get help", "SUPPORT_URL"), ("Report a bug", "BUG_REPORT_URL")];
    Ok(About {
        tagline: if id == "arch" { "A lightweight and flexible Linux distribution".into() } else { String::new() },
        logos: [get("LOGO"), format!("{id}-logo"), format!("distributor-logo-{id}"), format!("distributor-logo-{id}linux")].into_iter().filter(|l| !l.is_empty()).collect(),
        links: links.iter().map(|(t, k)| (*t, get(k))).filter(|l| l.1.starts_with("https://") || l.1.starts_with("http://")).collect(),
        host: read("/proc/sys/kernel/hostname"),
        sections: vec![("System", keep(system)), ("Desktop", keep(desktop)), ("Hardware", keep(hardware))],
        distro,
    })
}
pub fn set_host(name: &str) -> Res<()> {
    if !matches(r"^[A-Za-z0-9]([A-Za-z0-9-]{0,61}[A-Za-z0-9])?$", name) {
        return Err("Computer names use letters, digits and hyphens.".into());
    }
    done(run_long(&["hostnamectl", "set-hostname", name]))
}

/// The config folder of this desktop.
pub fn root() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| config_dir().join("niri-arch"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_of_programs() {
        assert_eq!(program("Waybar", "[2026-12-27 08:22:15.465] [info] JOURNAL_STREAM does not point to stderr 1.2\nWaybar v0.15.0\n"), "Waybar 0.15.0");
        assert_eq!(program("Waybar", "Waybar v0.9.24"), "Waybar 0.9.24");
        assert_eq!(program("Rofi", "Version: 2.1.2-dirty"), "Rofi 2.1.2");
        assert_eq!(program("niri", "niri 26.04 (v26.04-modified)"), "niri 26.04");
        assert_eq!((program("Rofi", ""), program("Rofi", "[info] hello")), (String::new(), "Rofi".into()));
    }

    #[test]
    fn terse_lines_keep_escaped_colons() {
        assert_eq!(split_terse(r"*:My\:Net\\x:70:WPA2"), ["*", r"My:Net\x", "70", "WPA2"]);
        assert_eq!(split_terse("::30:"), ["", "", "30", ""]);
    }

    #[test]
    fn names_that_reach_a_shell_are_strict() {
        for bad in ["", "Root", "a b", "a;reboot", "$(x)", "-rf", "a'b", "é", "a\nb"] {
            assert!(check_name(bad).is_err(), "{bad:?}");
        }
        assert!(check_name("asha_r-2").is_ok());
        assert!(add_language("hi_IN; rm").is_err());
        assert!(set_host("a b").is_err());
        assert!(set_system_layout("us;x", "").is_err());
        assert!(set_time("now").is_err());
        assert!(set_lid(&[("HandleLidSwitch".into(), "x\ny".into())]).is_err());
    }

    #[test]
    fn drives() {
        let json = r#"{"blockdevices":[{"name":"sda","path":"/dev/sda","label":null,"model":"Ultra","size":64,"fstype":null,"mountpoints":[null],"rm":true,"hotplug":true,"type":"disk",
            "children":[{"name":"sda1","path":"/dev/sda1","label":null,"model":null,"size":64,"fstype":"exfat","fssize":"60","fsused":"10","mountpoints":["/run/x"],"rm":false,"hotplug":false,"type":"part"},
            {"name":"sda2","path":"/dev/sda2","fstype":"swap","mountpoints":["[SWAP]"],"type":"part"}]}]}"#;
        let list = read_drives(json).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].name.as_str(), list[0].total, list[0].removable), ("Ultra", 60, true));
    }

    #[test]
    fn accounts_from_files() {
        let passwd = "root:x:0:0::/root:/bin/bash\nasha:x:1000:1000:Asha Rao,,,:/home/asha:/bin/fish\nguest:x:1001:1001::/home/guest:/bin/bash\nbot:x:1002:1002::/:/usr/bin/nologin\nhttp:x:33:33::/:/bin/bash\n";
        let group = "wheel:x:998:asha\nvideo:x:985:guest,asha\nasha:x:1000:\n";
        let list = read_people(passwd, group, 1001, &["asha".into()]);
        assert_eq!(list.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["guest", "asha"]);
        assert_eq!((list[1].full.as_str(), list[1].admin, list[1].online, list[1].me), ("Asha Rao", true, true, false));
        assert_eq!(list[1].groups, ["wheel", "video", "asha"]);
        assert!(!list[0].admin && list[0].me);
        assert!(set_group("asha", "shadow", true).is_err() && set_group("a b", "video", true).is_err());
        assert!(set_shell("asha", "/bin/evil").is_err());
    }

    #[test]
    fn release_file() {
        let r = read_release("NAME=\"Arch Linux\"\nBUILD_ID=rolling\nLOGO=archlinux-logo\n# x\n");
        assert_eq!((r["NAME"].as_str(), r["BUILD_ID"].as_str(), r["LOGO"].as_str()), ("Arch Linux", "rolling", "archlinux-logo"));
    }

    #[test]
    fn file_endings() {
        for bad in ["", "a b", "../x", "$(x)", "--x"] {
            assert!(apps_for(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn balance() {
        let two = ["front-left".to_owned(), "front-right".to_owned()];
        assert_eq!(levels(&two, 60, 0), [60, 60]);
        assert_eq!(levels(&two, 60, -50), [60, 30]);
        assert_eq!(levels(&two, 60, 100), [0, 60]);
        assert_eq!(levels(&["mono".into()], 60, 40), [60]);
        for b in [-100, -35, 0, 20, 100] {
            let now: Vec<(String, i32)> = two.iter().cloned().zip(levels(&two, 100, b)).collect();
            assert_eq!(balance_of(&now), b);
        }
        assert_eq!(balance_of(&[("front-left".into(), 0), ("front-right".into(), 0)]), 0);
    }

    #[test]
    fn battery_facts() {
        let root = std::env::temp_dir().join(format!("studio-battery-{}", std::process::id()));
        for (name, files) in [
            ("BAT0", vec![("type", "Battery"), ("capacity", "76"), ("status", "Discharging"), ("energy_full", "45500000"), ("energy_now", "34000000"), ("power_now", "8500000"), ("energy_full_design", "50000000"), ("cycle_count", "143")]),
            ("mouse", vec![("type", "Battery"), ("scope", "Device"), ("capacity", "20")]),
            ("AC", vec![("type", "Mains")]),
        ] {
            fs::create_dir_all(root.join(name)).unwrap();
            files.iter().for_each(|(f, v)| fs::write(root.join(name).join(f), v).unwrap());
        }
        assert_eq!(batteries(&root), [Battery { percent: 76, status: "Discharging".into(), health: Some(91), cycles: Some(143), watts: Some(8.5), minutes: Some(240) }]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sizes() {
        assert_eq!([human(999), human(1500), human(412_000_000_000)], ["999 B", "1.5 KB", "412 GB"]);
    }

    #[test]
    fn a_stuck_program_is_stopped() {
        let start = Instant::now();
        assert!(run_with(&["sleep", "30"], Run { seconds: 1, ..Run::default() }).is_err());
        assert!(start.elapsed().as_secs() < 5);
        assert_eq!(run_with(&["cat"], Run { input: Some("hi"), ..Run::default() }).unwrap(), "hi");
    }
}
