//! World clocks, timer and alarms: what is stored, what is due, and what the bar shows.
use crate::calendar::{self, on_day, unix, weekday, write_time, Event};
use crate::settings::{self, write};
use crate::system::{have, root, start, state_dir};
use crate::weather::{self, Place};
use crate::Res;
use gtk::glib;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Alarm {
    /// Minutes after midnight
    pub time: i64,
    /// 0 is Monday. Empty: once
    pub days: Vec<i64>,
    pub label: String,
    pub on: bool,
}
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Timer {
    /// Seconds since 1970
    pub end: i64,
    pub total: i64,
    pub label: String,
    /// Seconds left, while paused
    pub paused: Option<i64>,
}
impl Timer {
    pub fn left(&self, now: i64) -> i64 {
        self.paused.unwrap_or(self.end - now).max(0)
    }
}
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Stopwatch {
    /// In milliseconds since 1970, while running
    pub since: Option<i64>,
    pub before: i64,
}
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    pub zones: Vec<String>,
    pub alarms: Vec<Alarm>,
    pub timer: Option<Timer>,
    pub stopwatch: Stopwatch,
    /// (when, label)
    pub snoozed: Vec<(i64, String)>,
    pub place: Option<Place>,
    /// Past sums and their results, the newest first
    pub sums: Vec<(String, String)>,
}
fn file() -> PathBuf {
    root().join("clock.json")
}
pub fn load() -> Store {
    fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}
/// Reads the newest version first, because several windows may write.
pub fn update(edit: impl FnOnce(&mut Store)) -> Res<()> {
    let mut s = load();
    edit(&mut s);
    write(&file(), &(serde_json::to_string_pretty(&s).unwrap() + "\n"))
}
pub fn seconds() -> i64 {
    glib::real_time() / 1_000_000
}
/// 1:05:09 or 4:05
pub fn length(seconds: i64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}
const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
pub fn day_names(days: &[i64]) -> String {
    match days {
        [] => "Once".into(),
        d if d.len() == 7 => "Every day".into(),
        [0, 1, 2, 3, 4] => "Weekdays".into(),
        [5, 6] => "Weekends".into(),
        d => d.iter().filter_map(|i| DAYS.get(*i as usize).copied()).collect::<Vec<_>>().join(", "),
    }
}

// ---------- what is due ----------
#[derive(Clone, PartialEq, Debug)]
pub enum Due {
    /// An alarm, timer or snoozed one, with its label
    Ring(String),
    /// An event: title, text
    Remind(String, String),
}
fn alarm_label(a: &Alarm, full: bool) -> String {
    if a.label.trim().is_empty() { format!("Alarm {}", write_time(a.time, full)) } else { a.label.clone() }
}
/// Everything due after `from` and up to `to`, in seconds since 1970.
/// `today` is the local day at `to`.
pub fn due(s: &Store, events: &[Event], from: i64, to: i64, today: i64, remind: i64, full: bool) -> Vec<Due> {
    let inside = |t: i64| t > from && t <= to;
    let mut out = vec![];
    for a in s.alarms.iter().filter(|a| a.on) {
        if (today - 1..=today).any(|d| inside(unix(d, a.time)) && (a.days.is_empty() || a.days.contains(&weekday(d)))) {
            out.push(Due::Ring(alarm_label(a, full)));
        }
    }
    if let Some(t) = s.timer.as_ref().filter(|t| t.paused.is_none() && inside(t.end)) {
        out.push(Due::Ring(if t.label.is_empty() { format!("{} timer is over", length(t.total)) } else { t.label.clone() }));
    }
    out.extend(s.snoozed.iter().filter(|x| inside(x.0)).map(|x| Due::Ring(x.1.clone())));
    for e in events {
        // The general reminder is for events with a time. Midnight is no time to be reminded.
        let Some(before) = e.remind.or(Some(remind).filter(|r| *r > 0 && e.minute.is_some())) else { continue };
        for first in e.starts_between(today - 1, today + 1 + before / 1440) {
            let shown = calendar::Shown { event: e.clone(), first };
            if inside(shown.starts() - before * 60) {
                let day = match first - today { 0 => String::new(), 1 => "Tomorrow, ".into(), n => format!("In {n} days, ") };
                let place = if e.place.is_empty() { String::new() } else { format!(" · {}", e.place) };
                out.push(Due::Remind(e.title.clone(), format!("{day}{}{place}", shown.when(first, full))));
            }
        }
    }
    out
}
/// Switch off what rang once.
fn tidy(s: &mut Store, from: i64, to: i64, today: i64) {
    let inside = |t: i64| t > from && t <= to;
    for a in s.alarms.iter_mut().filter(|a| a.on && a.days.is_empty()) {
        if (today - 1..=today).any(|d| inside(unix(d, a.time))) {
            a.on = false;
        }
    }
    if s.timer.as_ref().is_some_and(|t| t.paused.is_none() && t.end <= to) {
        s.timer = None;
    }
    s.snoozed.retain(|x| x.0 > to);
}

/// Runs in the background for the whole session and makes things ring.
pub fn watch() -> Res<()> {
    let lock = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or(std::env::temp_dir()).join("desktop-panel.lock");
    let lock = fs::File::create(&lock).map_err(|e| e.to_string())?;
    if lock.try_lock().is_err() {
        return Ok(()); // one is enough
    }
    let mark = state_dir().join("niri-arch/clock-seen");
    // Catch up on the last ten minutes, for example after a restart
    let seen = fs::read_to_string(&mark).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0);
    let mut last = seconds().min(seen).max(seconds() - 600);
    let (mut events, mut read_at) = (vec![], 0);
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    loop {
        let now = seconds();
        if now - read_at >= 60 || now < read_at {
            events = calendar::load();
            read_at = now;
        }
        let (s, d) = (load(), settings::load());
        let remind = d.get("remind").parse().unwrap_or(0);
        // After a long sleep, old alarms are of no use any more
        let from = last.max(now - 6 * 3600);
        let today = calendar::now().0;
        let list = due(&s, &events, from, now, today, remind, d.get("clock_24") == "true");
        if list.iter().any(|x| matches!(x, Due::Ring(_))) {
            let _ = update(|s| tidy(s, from, now, today));
        }
        for x in list {
            let _ = match x {
                Due::Ring(label) => start(&[me.as_os_str(), "--ring".as_ref(), label.as_ref()]),
                Due::Remind(title, text) => {
                    chime("message-new-instant");
                    start(&["notify-send", "-a", "Calendar", "-i", "x-office-calendar", "--", &title, &text])
                }
            };
        }
        last = now;
        let _ = write(&mark, &now.to_string());
        let running = s.timer.is_some_and(|t| t.paused.is_none());
        std::thread::sleep(Duration::from_secs(if running { 1 } else { 5 }));
    }
}
/// (player, file) for a sound of the desktop, if there is one
fn player(name: &str) -> Option<(&'static str, String)> {
    let path = format!("/usr/share/sounds/freedesktop/stereo/{name}.oga");
    let tool = ["pw-play", "paplay"].into_iter().find(|t| have(t))?;
    fs::exists(&path).unwrap_or(false).then_some((tool, path))
}
pub fn chime(name: &str) {
    if let Some((tool, path)) = player(name) {
        let _ = start(&[tool, &path]);
    }
}
/// Like chime, but the sound can be stopped.
pub fn sound(name: &str) -> Option<std::process::Child> {
    let (tool, path) = player(name)?;
    let quiet = std::process::Stdio::null;
    std::process::Command::new(tool).arg(path).stdin(quiet()).stdout(quiet()).stderr(quiet()).spawn().ok()
}

// ---------- world clocks ----------
pub fn zones() -> Vec<String> {
    let text = fs::read_to_string("/usr/share/zoneinfo/zone.tab").unwrap_or_default();
    text.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split('\t').nth(2)).map(String::from).collect()
}
pub fn city(zone: &str) -> String {
    let name = zone.rsplit('/').next().unwrap_or(zone).replace('_', " ");
    // The time zone list keeps some old names
    match name.as_str() { "Calcutta" => "Kolkata".into(), "Saigon" => "Ho Chi Minh City".into(), "Katmandu" => "Kathmandu".into(), "Rangoon" => "Yangon".into(), "Kiev" => "Kyiv".into(), _ => name }
}
/// Minute of the day there, and how it compares to here
pub fn elsewhere(zone: &str) -> Option<(i64, String)> {
    let there = glib::DateTime::now(&glib::TimeZone::from_identifier(Some(zone))?).ok()?;
    let here = there.to_local().ok()?;
    let gap = (there.utc_offset().0 - here.utc_offset().0) / 60_000_000;
    Some(((there.hour() * 60 + there.minute()) as i64, compare(gap, (there.day_of_month() - here.day_of_month()) as i64)))
}
fn compare(gap: i64, days: i64) -> String {
    let day = match days { 0 => "Today", 1 | ..=-2 => "Tomorrow", _ => "Yesterday" };
    let (h, m) = (gap.abs() / 60, gap.abs() % 60);
    match (gap, m) {
        (0, _) => format!("{day}, same time"),
        (_, 0) => format!("{day}, {h} h {}", if gap > 0 { "ahead" } else { "behind" }),
        _ => format!("{day}, {h} h {m} min {}", if gap > 0 { "ahead" } else { "behind" }),
    }
}

// ---------- the bar ----------
fn plain(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
fn short(text: &str, most: usize) -> String {
    if text.chars().count() > most { text.chars().take(most - 1).collect::<String>() + "…" } else { text.into() }
}
/// The timer, or what comes within the next hour. (text, tooltip, class)
pub fn next(s: &Store, events: &[Event], now: i64, today: i64, full: bool) -> Option<(String, String, &'static str)> {
    if let Some(t) = &s.timer {
        let name = if t.label.is_empty() { "Timer" } else { &t.label };
        let class = if t.paused.is_some() { "paused" } else { "timer" };
        return Some((format!("\u{f252}  {}", length(t.left(now))), name.to_owned(), class));
    }
    let mut soon: Vec<(i64, String, String, &str)> = vec![];
    for day in [today, today + 1] {
        for x in on_day(events, day).iter().filter(|x| x.first == day && x.event.minute.is_some()) {
            soon.push((x.starts(), x.event.title.clone(), x.when(day, full), "event"));
        }
        for a in s.alarms.iter().filter(|a| a.on && (a.days.is_empty() || a.days.contains(&weekday(day)))) {
            soon.push((unix(day, a.time), alarm_label(a, full), write_time(a.time, full), "alarm"));
        }
    }
    soon.extend(s.snoozed.iter().map(|x| (x.0, x.1.clone(), "Snoozed".into(), "alarm")));
    let (at, title, when, class) = soon.into_iter().filter(|x| x.0 > now && x.0 - now <= 3600).min_by_key(|x| x.0)?;
    let icon = if class == "event" { '\u{f073}' } else { '\u{f0f3}' };
    Some((format!("{icon}  {} in {} min", short(&title, 22), (at - now + 59) / 60), format!("{title}\n{when}"), class))
}
pub fn degrees(t: f64) -> String {
    format!("{:.0}°", if t.round() == 0.0 { 0.0 } else { t }) // never "-0°"
}
/// Prints one line of JSON for Waybar whenever something changes. Ends when Waybar does.
pub fn bar(what: &str) -> Res<()> {
    let mut before = String::new();
    let (mut events, mut read_at, mut tries) = (vec![], 0, 0);
    let mut weather_at = (0, None);
    let mut forecast: Option<weather::Weather> = None;
    loop {
        let (now, s, d) = (seconds(), load(), settings::load());
        let full = d.get("clock_24") == "true";
        let mut pause = 5;
        let line = match what {
            "next" => {
                if now - read_at >= 60 || now < read_at {
                    events = calendar::load();
                    read_at = now;
                }
                if s.timer.as_ref().is_some_and(|t| t.paused.is_none()) {
                    pause = 1;
                }
                next(&s, &events, now, calendar::now().0, full).map(|(text, tip, class)| json!({ "text": plain(&text), "tooltip": plain(&tip), "class": class }))
            }
            "weather" => {
                let key = s.place.clone().map(|p| (p, d.get("weather_units") == "fahrenheit"));
                if key != weather_at.1 || now >= weather_at.0 {
                    let result = key.as_ref().map(|(p, f)| weather::weather(p, *f, now));
                    // Tried again soon while there is no connection, such as right after login
                    tries = if matches!(result, Some(Err(_))) { tries + 1 } else { 0 };
                    weather_at = (now + if tries > 0 { (15 * tries).min(300) } else { 1200 }, key);
                    forecast = result.and_then(|r| r.ok());
                }
                forecast.as_ref().map(|w| {
                    let mut tip = format!("{}\n{}, feels like {}", w.place, weather::words(w.code), degrees(w.feels));
                    if let Some(day) = w.days.first() {
                        tip += &format!("\nToday {} to {}", degrees(day.low), degrees(day.high));
                        tip += &day.rain.map(|r| format!(", {r}% chance of rain")).unwrap_or_default();
                    }
                    json!({ "text": format!("{}  {}", weather::icon(w.code, w.light).1, degrees(w.temp)), "tooltip": plain(&tip) })
                })
            }
            _ => return Err("Use --bar next or --bar weather.".into()),
        };
        let line = line.unwrap_or(json!({ "text": "" })).to_string();
        if line != before {
            let mut out = std::io::stdout();
            if writeln!(out, "{line}").and_then(|_| out.flush()).is_err() {
                return Ok(()); // Waybar is gone
            }
            before = line;
        }
        std::thread::sleep(Duration::from_secs(pause));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::parse_date;

    fn event(day: i64, minute: Option<i64>, remind: Option<i64>) -> Event {
        Event { uid: "a".into(), title: "Call <Asha>".into(), place: "Room 1".into(), start: day, minute, length: 30, rule: None, skip: vec![], remind, file: "x".into(), own: true }
    }

    #[test]
    fn things_ring_once_and_on_time() {
        let day = parse_date("2026-12-25").unwrap(); // a Friday
        let seven = unix(day, 420);
        let mut s = Store { alarms: vec![Alarm { time: 420, on: true, ..Default::default() }, Alarm { time: 420, days: vec![0], on: true, ..Default::default() }, Alarm { time: 420, ..Default::default() }], ..Default::default() };
        assert_eq!(due(&s, &[], seven - 5, seven, day, 0, true), [Due::Ring("Alarm 07:00".into())]);
        assert!(due(&s, &[], seven - 10, seven - 5, day, 0, true).is_empty() && due(&s, &[], seven, seven + 5, day, 0, true).is_empty());
        tidy(&mut s, seven - 5, seven, day);
        assert_eq!(s.alarms.iter().map(|a| a.on).collect::<Vec<_>>(), [false, true, false]);
        // Past midnight
        let late = Store { alarms: vec![Alarm { time: 1439, on: true, label: "Late".into(), ..Default::default() }], ..Default::default() };
        assert_eq!(due(&late, &[], unix(day, 1438), unix(day + 1, 1), day + 1, 0, true), [Due::Ring("Late".into())]);
        let mut s = Store { timer: Some(Timer { end: 100, total: 90, ..Default::default() }), snoozed: vec![(100, "Again".into()), (500, "Later".into())], ..Default::default() };
        assert_eq!(due(&s, &[], 95, 100, 0, 0, true).len(), 2);
        tidy(&mut s, 95, 100, 0);
        assert_eq!((s.timer.clone(), s.snoozed.len()), (None, 1));
        s.timer = Some(Timer { end: 1, total: 90, paused: Some(40), ..Default::default() });
        assert!(due(&s, &[], 0, 5, 0, 0, true).is_empty() && s.timer.unwrap().left(1000) == 40);
    }

    #[test]
    fn reminders() {
        let day = parse_date("2026-12-25").unwrap();
        let at = unix(day, 600);
        let s = Store::default();
        let list = due(&s, &[event(day, Some(600), None)], at - 605, at - 600, day, 10, true);
        assert_eq!(list, [Due::Remind("Call <Asha>".into(), "10:00 – 10:30 · Room 1".into())]);
        assert!(due(&s, &[event(day, Some(600), None)], at - 605, at - 600, day, 0, true).is_empty());
        assert!(due(&s, &[event(day, None, None)], unix(day, 0) - 605, unix(day, 0) - 600, day - 1, 10, true).is_empty());
        let week = due(&s, &[event(day, Some(600), Some(2880))], at - 172805, at - 172800, day - 2, 10, true);
        assert_eq!(week, [Due::Remind("Call <Asha>".into(), "In 2 days, 10:00 – 10:30 · Room 1".into())]);
    }

    #[test]
    fn other_places() {
        assert_eq!([compare(330, 0), compare(-60, -1), compare(60, -30), compare(0, 0), compare(-60, 30)], ["Today, 5 h 30 min ahead", "Yesterday, 1 h behind", "Tomorrow, 1 h ahead", "Today, same time", "Yesterday, 1 h behind"]);
        assert!(elsewhere("Asia/Tokyo").is_some() && elsewhere("No/Where").is_none() && city("America/New_York") == "New York");
    }

    #[test]
    fn the_bar() {
        let day = parse_date("2026-12-25").unwrap();
        let now = unix(day, 600) - 30 * 60;
        let events = [event(day, Some(600), None)];
        let mut s = Store::default();
        assert_eq!(next(&s, &events, now, day, true).unwrap().0, "\u{f073}  Call <Asha> in 30 min");
        assert!(next(&s, &events, now - 3600, day, true).is_none() && next(&s, &events, now + 3600, day, true).is_none());
        s.timer = Some(Timer { end: now + 65, total: 90, ..Default::default() });
        assert_eq!(next(&s, &events, now, day, true).unwrap().0, "\u{f252}  1:05");
        assert_eq!((length(3725), day_names(&[0, 1, 2, 3, 4]), day_names(&[0, 6])), ("1:02:05".into(), "Weekdays".into(), "Mon, Sun".into()));
        assert_eq!(degrees(-0.2), "0°");
    }
}
