//! Calendar events in standard .ics files.
//!
//! Every file under ~/.local/share/calendars is read. That is where khal and vdirsyncer
//! keep calendars too, so synced ones show up by themselves. Own events are added there,
//! one file each.
use crate::settings::write;
use crate::system::data_home;
use crate::Res;
use gtk::glib;
use std::fs;
use std::path::{Path, PathBuf};

// ---------- days ----------
/// Days since 1 January 1970
pub type Day = i64;

pub fn day_of(y: i64, m: i64, d: i64) -> Day {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}
/// (year, month, day)
pub fn date_of(day: Day) -> (i64, i64, i64) {
    let z = day + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
}
/// 0 is Monday
pub fn weekday(day: Day) -> i64 {
    (day + 3).rem_euclid(7)
}
pub fn month_length(y: i64, m: i64) -> i64 {
    day_of(if m == 12 { y + 1 } else { y }, if m == 12 { 1 } else { m + 1 }, 1) - day_of(y, m, 1)
}
/// ISO week number
pub fn week_number(day: Day) -> i64 {
    let thursday = day - weekday(day) + 3;
    let (y, _, _) = date_of(thursday);
    (thursday - day_of(y, 1, 1)) / 7 + 1
}
pub fn parse_date(text: &str) -> Option<Day> {
    let p: Vec<i64> = text.trim().split('-').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    let [y, m, d] = p[..] else { return None };
    ((1900..=2200).contains(&y) && (1..=12).contains(&m) && (1..=month_length(y, m)).contains(&d)).then(|| day_of(y, m, d))
}
pub fn write_date(day: Day) -> String {
    let (y, m, d) = date_of(day);
    format!("{y:04}-{m:02}-{d:02}")
}
/// Minutes after midnight from "9", "9:30", "21:30" or "9:30 pm"
pub fn parse_time(text: &str) -> Option<i64> {
    let low = text.trim().to_lowercase();
    let half = if low.ends_with("pm") { Some(12) } else if low.ends_with("am") { Some(0) } else { None };
    let digits = low.trim_end_matches(['a', 'p', 'm']).trim();
    let (h, m) = digits.split_once(':').unwrap_or((digits, "00"));
    let (mut h, m): (i64, i64) = (h.parse().ok()?, m.parse().ok().filter(|_| m.len() == 2)?);
    if let Some(half) = half {
        if !(1..=12).contains(&h) {
            return None;
        }
        h = h % 12 + half;
    }
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}
pub fn write_time(minute: i64, full: bool) -> String {
    let (h, m) = (minute.rem_euclid(1440) / 60, minute.rem_euclid(60));
    if full { format!("{h:02}:{m:02}") } else { format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "AM" } else { "PM" }) }
}
/// Today and the minute of the day, in local time
pub fn now() -> (Day, i64) {
    match glib::DateTime::now_local() {
        Ok(n) => (day_of(n.year() as i64, n.month() as i64, n.day_of_month() as i64), (n.hour() * 60 + n.minute()) as i64),
        Err(_) => (0, 0),
    }
}
/// Local time as seconds since 1970
pub fn unix(day: Day, minute: i64) -> i64 {
    let (day, minute) = (day + minute.div_euclid(1440), minute.rem_euclid(1440));
    let (y, m, d) = date_of(day);
    glib::DateTime::from_local(y as i32, m as i32, d as i32, (minute / 60) as i32, (minute % 60) as i32, 0.0).map(|t| t.to_unix()).unwrap_or(0)
}

// ---------- events ----------
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Every {
    Day,
    Week,
    Month,
    Year,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Rule {
    pub every: Every,
    pub step: i64,
    pub count: Option<i64>,
    /// Last day
    pub until: Option<Day>,
    /// (which one in the month or 0 for all, weekday)
    pub days: Vec<(i64, i64)>,
    pub month_days: Vec<i64>,
    pub months: Vec<i64>,
}
impl Rule {
    pub fn simple(every: Every) -> Rule {
        Rule { every, step: 1, count: None, until: None, days: vec![], month_days: vec![], months: vec![] }
    }
    /// None for the rare rules this doesn't know. Such events show once.
    fn read(text: &str) -> Option<Rule> {
        let mut r = Rule::simple(Every::Day);
        for part in text.split(';') {
            let (k, v) = part.split_once('=')?;
            let numbers = || v.split(',').map(|n| n.parse::<i64>().ok()).collect::<Option<Vec<_>>>();
            match k.to_uppercase().as_str() {
                "FREQ" => {
                    r.every = match v.to_uppercase().as_str() {
                        "DAILY" => Every::Day,
                        "WEEKLY" => Every::Week,
                        "MONTHLY" => Every::Month,
                        "YEARLY" => Every::Year,
                        _ => return None,
                    }
                }
                "INTERVAL" => r.step = v.parse().ok().filter(|n| *n > 0)?,
                "COUNT" => r.count = Some(v.parse().ok()?),
                "UNTIL" => r.until = Some(read_stamp(v, None)?.0),
                "BYMONTHDAY" => r.month_days = numbers()?,
                "BYMONTH" => r.months = numbers()?,
                "BYDAY" => {
                    for d in v.split(',') {
                        let (nth, name) = d.split_at(d.len().checked_sub(2)?);
                        let i = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"].iter().position(|x| x.eq_ignore_ascii_case(name))?;
                        r.days.push((if nth.is_empty() { 0 } else { nth.parse().ok()? }, i as i64));
                    }
                }
                "WKST" => {}
                _ => return None,
            }
        }
        Some(r)
    }
    fn write(&self) -> String {
        let name = match self.every { Every::Day => "DAILY", Every::Week => "WEEKLY", Every::Month => "MONTHLY", Every::Year => "YEARLY" };
        format!("FREQ={name}{}", if self.step > 1 { format!(";INTERVAL={}", self.step) } else { String::new() })
    }
    fn fits(&self, start: Day, day: Day) -> bool {
        let ((sy, sm, sd), (y, m, d)) = (date_of(start), date_of(day));
        let length = month_length(y, m);
        let nth = |n: i64| match n { 0 => true, n if n > 0 => (d - 1) / 7 + 1 == n, n => (length - d) / 7 + 1 == -n };
        let by_day = || self.days.iter().any(|(n, w)| *w == weekday(day) && nth(*n));
        let by_month_day = || self.month_days.iter().any(|n| *n == d || (*n < 0 && length + n + 1 == d));
        let in_month = match (self.days.is_empty(), self.month_days.is_empty()) {
            (true, true) => d == sd,
            (false, true) => by_day(),
            (true, false) => by_month_day(),
            (false, false) => by_day() && by_month_day(),
        };
        if !self.months.is_empty() && !self.months.contains(&m) {
            return false;
        }
        match self.every {
            Every::Day => (day - start) % self.step == 0 && (self.days.is_empty() || by_day()) && (self.month_days.is_empty() || by_month_day()),
            Every::Week => {
                let weeks = ((day - weekday(day)) - (start - weekday(start))) / 7;
                weeks % self.step == 0 && if self.days.is_empty() { weekday(day) == weekday(start) } else { by_day() }
            }
            Every::Month => ((y - sy) * 12 + m - sm) % self.step == 0 && in_month,
            Every::Year => (y - sy) % self.step == 0 && (!self.months.is_empty() || m == sm) && in_month,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Event {
    pub uid: String,
    pub title: String,
    pub place: String,
    pub start: Day,
    /// None: all day
    pub minute: Option<i64>,
    /// Minutes, or whole days for all-day events
    pub length: i64,
    pub rule: Option<Rule>,
    pub skip: Vec<Day>,
    /// Minutes before the start
    pub remind: Option<i64>,
    pub file: PathBuf,
    /// Written by this app, and alone in its file
    pub own: bool,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Shown {
    pub event: Event,
    /// The day this occurrence starts
    pub first: Day,
}
impl Shown {
    pub fn when(&self, day: Day, full: bool) -> String {
        match self.event.minute {
            None => "All day".into(),
            Some(_) if day > self.first => "Continues".into(),
            Some(m) if self.event.length > 0 => format!("{} – {}", write_time(m, full), write_time(m + self.event.length, full)),
            Some(m) => write_time(m, full),
        }
    }
    pub fn starts(&self) -> i64 {
        unix(self.first, self.event.minute.unwrap_or(0))
    }
}
impl Event {
    /// Days after the first one that this touches
    fn extra_days(&self) -> i64 {
        match self.minute {
            None => (self.length - 1).max(0),
            Some(m) => (m + self.length - i64::from(self.length > 0)).div_euclid(1440).max(0),
        }
    }
    /// Start days of the occurrences between two days, both included
    pub fn starts_between(&self, from: Day, to: Day) -> Vec<Day> {
        let Some(rule) = &self.rule else {
            return if (from..=to).contains(&self.start) { vec![self.start] } else { vec![] };
        };
        let to = rule.until.map(|u| u.min(to)).unwrap_or(to);
        // A count has to be counted from the beginning
        let mut day = if rule.count.is_some() { self.start } else { self.start.max(from) };
        let (mut seen, mut out) = (0, vec![]);
        while day <= to && rule.count.is_none_or(|c| seen < c) {
            if day == self.start || rule.fits(self.start, day) {
                seen += 1;
                if day >= from && !self.skip.contains(&day) {
                    out.push(day);
                }
            }
            day += 1;
        }
        out
    }
}
/// What happens on one day, in order
pub fn on_day(events: &[Event], day: Day) -> Vec<Shown> {
    let mut out = vec![];
    for e in events {
        out.extend(e.starts_between(day - e.extra_days(), day).into_iter().map(|first| Shown { event: e.clone(), first }));
    }
    out.sort_by_key(|s| (if s.first < day { -1 } else { s.event.minute.unwrap_or(-1) }, s.event.title.to_lowercase()));
    out
}

// ---------- reading ----------
/// A date with an optional time, in local time
fn read_stamp(value: &str, zone: Option<&str>) -> Option<(Day, Option<i64>)> {
    let n = |a: usize, b: usize| value.get(a..b)?.parse::<i64>().ok();
    let (y, m, d) = (n(0, 4)?, n(4, 6)?, n(6, 8)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    if !value.contains('T') {
        return Some((day_of(y, m, d), None));
    }
    let (h, min) = (n(9, 11)?, n(11, 13)?);
    let from = if value.ends_with('Z') { Some(glib::TimeZone::utc()) } else { zone.and_then(|z| glib::TimeZone::from_identifier(Some(z.trim_start_matches('/')))) };
    let local = from.and_then(|z| glib::DateTime::new(&z, y as i32, m as i32, d as i32, h as i32, min as i32, 0.0).ok()).and_then(|t| t.to_local().ok());
    Some(match local {
        Some(t) => (day_of(t.year() as i64, t.month() as i64, t.day_of_month() as i64), Some((t.hour() * 60 + t.minute()) as i64)),
        None => (day_of(y, m, d), Some(h * 60 + min)),
    })
}
/// Minutes in a length such as P1DT2H30M or -PT15M
fn read_length(text: &str) -> Option<i64> {
    let (sign, rest) = match text.strip_prefix('-') { Some(r) => (-1, r), None => (1, text.trim_start_matches('+')) };
    let (mut sum, mut number) = (0, String::new());
    for c in rest.strip_prefix('P')?.chars() {
        match c {
            '0'..='9' => number.push(c),
            'T' => {}
            _ => {
                let n: i64 = std::mem::take(&mut number).parse().ok()?;
                sum += match c { 'W' => n * 10080, 'D' => n * 1440, 'H' => n * 60, 'M' => n, 'S' => 0, _ => return None };
            }
        }
    }
    Some(sign * sum)
}
fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match (c, c == '\\') {
            (_, true) => match chars.next() {
                Some('n' | 'N') => out.push(' '),
                Some(other) => out.push(other),
                None => {}
            },
            _ => out.push(c),
        }
    }
    out.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}
fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace('\n', "\\n")
}

pub fn parse(text: &str, file: &Path) -> Vec<Event> {
    // Long lines are folded: a line starting with a space continues the one before
    let mut lines: Vec<String> = vec![];
    for line in text.lines() {
        match (line.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => lines.push(line.to_owned()),
        }
    }
    // Only edit what can be written back without losing anything
    const KNOWN: [&str; 19] = [
        "BEGIN", "END", "VERSION", "PRODID", "CALSCALE", "UID", "DTSTAMP", "CREATED", "LAST-MODIFIED", "SEQUENCE", "DTSTART", "DTEND", "SUMMARY", "LOCATION", "RRULE", "ACTION", "DESCRIPTION", "TRIGGER", "STATUS",
    ];
    let mut ours = text.contains("PRODID:-//niri-arch//");
    let mut out: Vec<Event> = vec![];
    let mut moved: Vec<(String, Day)> = vec![];
    let mut now: Option<Event> = None;
    let (mut ends, mut cancelled, mut alarm, mut replaces, mut blocks) = (None, false, false, None, 0);
    for line in &lines {
        // The name ends at the first ':' outside quotes
        let mut quoted = false;
        let Some(colon) = line.find(|c| { quoted ^= c == '"'; c == ':' && !quoted }) else { continue };
        let (head, value) = (&line[..colon], &line[colon + 1..]);
        let mut parts = head.split(';');
        let name = parts.next().unwrap_or("").to_uppercase();
        let zone = parts.find_map(|p| p.split_once('=').filter(|x| x.0.eq_ignore_ascii_case("TZID"))).map(|x| x.1.trim_matches('"').to_owned());
        let zone = zone.as_deref();
        if name == "BEGIN" && value == "VEVENT" {
            blocks += 1;
            (ends, cancelled, replaces) = (None, false, None);
            now = Some(Event {
                uid: String::new(), title: String::new(), place: String::new(), start: Day::MIN, minute: None, length: 0,
                rule: None, skip: vec![], remind: None, file: file.to_owned(), own: false,
            });
        }
        ours &= KNOWN.contains(&name.as_str()) && zone.is_none() && !(name == "DESCRIPTION" && !alarm);
        let Some(e) = now.as_mut() else { continue };
        match name.as_str() {
            "BEGIN" if value == "VALARM" => alarm = true,
            "END" if value == "VALARM" => alarm = false,
            "TRIGGER" if alarm => {
                if let Some(m) = read_length(value) {
                    e.remind = Some(e.remind.unwrap_or(0).max(-m));
                }
            }
            _ if alarm => {}
            "UID" => e.uid = value.into(),
            "SUMMARY" => e.title = unescape(value),
            "LOCATION" => e.place = unescape(value),
            "STATUS" => cancelled = value.eq_ignore_ascii_case("CANCELLED"),
            "DTSTART" => {
                if let Some((day, minute)) = read_stamp(value, zone) {
                    (e.start, e.minute) = (day, minute);
                }
            }
            "DTEND" => ends = read_stamp(value, zone),
            "DURATION" => e.length = read_length(value).unwrap_or(0).max(0),
            "RRULE" => e.rule = Rule::read(value),
            "EXDATE" => e.skip.extend(value.split(',').filter_map(|v| Some(read_stamp(v, zone)?.0))),
            "RECURRENCE-ID" => replaces = read_stamp(value, zone).map(|s| s.0),
            "END" if value == "VEVENT" => {
                let mut e = now.take().unwrap();
                if let Some((day, minute)) = ends {
                    e.length = match (e.minute, minute) {
                        (Some(a), Some(b)) => ((day - e.start) * 1440 + b - a).max(0),
                        _ => day - e.start,
                    };
                } else if e.minute.is_none() {
                    e.length /= 1440;
                }
                if e.minute.is_none() {
                    e.length = e.length.max(1);
                }
                if e.title.trim().is_empty() {
                    e.title = "Untitled".into();
                }
                if let Some(day) = replaces {
                    moved.push((e.uid.clone(), day));
                }
                if e.start != Day::MIN && !cancelled {
                    out.push(e);
                }
            }
            _ => {}
        }
    }
    // One changed day of a series replaces the original day
    for (uid, day) in moved {
        out.iter_mut().filter(|e| e.uid == uid && e.rule.is_some()).for_each(|e| e.skip.push(day));
    }
    if ours && blocks == 1 {
        out.iter_mut().for_each(|e| e.own = e.rule.as_ref().is_none_or(|r| *r == Rule { step: r.step, ..Rule::simple(r.every) }));
    }
    out
}

pub fn folder() -> PathBuf {
    data_home().join("calendars")
}
fn files(folder: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() && depth > 0 {
            files(&path, depth - 1, out);
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ics")) {
            out.push(path);
        }
    }
}
pub fn load() -> Vec<Event> {
    let mut all = vec![];
    files(&folder(), 4, &mut all);
    all.sort();
    all.iter().filter_map(|p| Some(parse(&String::from_utf8_lossy(&fs::read(p).ok()?), p))).flatten().collect()
}

// ---------- writing ----------
/// Lines may be at most 75 bytes long
fn fold(line: &str) -> String {
    let (mut out, mut width) = (String::new(), 0);
    for c in line.chars() {
        if width + c.len_utf8() > 73 {
            out.push_str("\r\n ");
            width = 1;
        }
        out.push(c);
        width += c.len_utf8();
    }
    out + "\r\n"
}
pub fn to_ics(e: &Event) -> String {
    let day = |d: Day| write_date(d).replace('-', "");
    let stamp = |d: Day, m: i64| {
        let (d, m) = (d + m.div_euclid(1440), m.rem_euclid(1440));
        format!("{}T{:02}{:02}00", day(d), m / 60, m % 60) // no zone: local time, wherever you are
    };
    let made = glib::DateTime::now_utc().ok().and_then(|n| n.format("%Y%m%dT%H%M%SZ").ok()).map(String::from).unwrap_or("19700101T000000Z".into());
    let mut lines = vec!["BEGIN:VCALENDAR".into(), "VERSION:2.0".into(), "PRODID:-//niri-arch//Desktop Panel//EN".into(), "BEGIN:VEVENT".into(), format!("UID:{}", e.uid), format!("DTSTAMP:{made}")];
    match e.minute {
        Some(m) => lines.extend([format!("DTSTART:{}", stamp(e.start, m)), format!("DTEND:{}", stamp(e.start, m + e.length))]),
        None => lines.extend([format!("DTSTART;VALUE=DATE:{}", day(e.start)), format!("DTEND;VALUE=DATE:{}", day(e.start + e.length.max(1)))]),
    }
    lines.push(format!("SUMMARY:{}", escape(&e.title)));
    if !e.place.is_empty() {
        lines.push(format!("LOCATION:{}", escape(&e.place)));
    }
    if let Some(rule) = &e.rule {
        lines.push(format!("RRULE:{}", rule.write()));
    }
    if let Some(m) = e.remind {
        lines.extend(["BEGIN:VALARM".into(), "ACTION:DISPLAY".into(), "DESCRIPTION:Reminder".into(), format!("TRIGGER:-PT{m}M"), "END:VALARM".into()]);
    }
    lines.extend(["END:VEVENT".into(), "END:VCALENDAR".into()]);
    lines.iter().map(|l| fold(l)).collect()
}
/// Saves a new event, or an own one again
pub fn save(event: &Event) -> Res<()> {
    let mut e = event.clone();
    if e.title.trim().is_empty() {
        return Err("Give the event a name.".into());
    }
    if e.uid.is_empty() {
        let id = fs::read_to_string("/proc/sys/kernel/random/uuid").map_err(|e| e.to_string())?;
        e.uid = id.trim().to_owned();
        e.file = folder().join(format!("personal/{}.ics", e.uid));
    }
    write(&e.file, &to_ics(&e))
}
pub fn delete(event: &Event) -> Res<()> {
    if !event.own {
        return Err("This event comes from another calendar, so delete it there.".into());
    }
    fs::remove_file(&event.file).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Day {
        parse_date(text).unwrap()
    }
    fn one(lines: &str) -> Event {
        let text = format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:x\r\n{}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n", lines.replace('\n', "\r\n"));
        parse(&text, Path::new("/x.ics")).remove(0)
    }
    fn dates(e: &Event, from: &str, to: &str) -> Vec<String> {
        e.starts_between(d(from), d(to)).into_iter().map(write_date).collect()
    }

    #[test]
    fn days() {
        assert_eq!((day_of(1970, 1, 1), day_of(2000, 3, 1), weekday(d("2026-12-25"))), (0, 11017, 4));
        for day in (-200_000..200_000).step_by(37) {
            let (y, m, dd) = date_of(day);
            assert_eq!(day_of(y, m, dd), day);
        }
        assert_eq!([month_length(2024, 2), month_length(2100, 2), month_length(2026, 12)], [29, 28, 31]);
        // Checked against Python's date.isocalendar
        for (date, week) in [("2026-12-25", 52), ("2027-01-01", 53), ("2027-01-04", 1), ("2024-12-30", 1), ("2021-01-03", 53)] {
            assert_eq!(week_number(d(date)), week, "{date}");
        }
        assert!(parse_date("2026-02-30").is_none() && parse_date("x").is_none());
    }

    #[test]
    fn times() {
        for (text, m) in [("9", 540), ("9:05", 545), ("21:30", 1290), ("9:30 pm", 1290), ("12 am", 0), ("12:15PM", 735)] {
            assert_eq!(parse_time(text), Some(m), "{text}");
        }
        for bad in ["", "24:00", "9:5", "13 pm", "x", "-1"] {
            assert_eq!(parse_time(bad), None, "{bad}");
        }
        assert_eq!([write_time(0, false), write_time(750, false), write_time(1290, false), write_time(545, true)], ["12:00 AM", "12:30 PM", "9:30 PM", "09:05"]);
    }

    #[test]
    fn repeats() {
        let e = one("DTSTART:20260105T090000\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,WE");
        assert_eq!(dates(&e, "2026-01-01", "2026-02-04"), ["2026-01-05", "2026-01-07", "2026-01-19", "2026-01-21", "2026-02-02", "2026-02-04"]);
        let e = one("DTSTART;VALUE=DATE:20260131\nRRULE:FREQ=MONTHLY");
        assert_eq!(dates(&e, "2026-01-01", "2026-06-01"), ["2026-01-31", "2026-03-31", "2026-05-31"]);
        let e = one("DTSTART:20260130T100000\nRRULE:FREQ=MONTHLY;BYDAY=-1FR;COUNT=3");
        assert_eq!(dates(&e, "2026-02-01", "2027-01-01"), ["2026-02-27", "2026-03-27"]);
        let e = one("DTSTART;VALUE=DATE:20240229\nRRULE:FREQ=YEARLY");
        assert_eq!(dates(&e, "2024-01-01", "2029-01-01"), ["2024-02-29", "2028-02-29"]);
        let e = one("DTSTART;VALUE=DATE:20261126\nRRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=4TH");
        assert_eq!(dates(&e, "2026-01-01", "2028-12-31"), ["2026-11-26", "2027-11-25", "2028-11-23"]);
        let e = one("DTSTART:20260101T080000\nRRULE:FREQ=DAILY;UNTIL=20260104T235900\nEXDATE:20260102T080000");
        assert_eq!(dates(&e, "2025-01-01", "2027-01-01"), ["2026-01-01", "2026-01-03", "2026-01-04"]);
        let e = one("DTSTART:20260101T080000\nRRULE:FREQ=MONTHLY;BYDAY=MO;BYSETPOS=1");
        assert_eq!(dates(&e, "2025-01-01", "2027-01-01"), ["2026-01-01"]);
    }

    #[test]
    fn reading() {
        let e = one("DTSTART:20260110T220000\nDTEND:20260111T010000\nSUMMARY:Dinner\\, wi\n th friends\nLOCATION:Home\nBEGIN:VALARM\nTRIGGER;RELATED=START:-PT15M\nSUMMARY:no\nEND:VALARM");
        assert_eq!((e.title.as_str(), e.place.as_str(), e.minute, e.length, e.remind), ("Dinner, with friends", "Home", Some(1320), 180, Some(15)));
        assert_eq!(on_day(&[e.clone()], d("2026-01-11"))[0].when(d("2026-01-11"), true), "Continues");
        assert_eq!(on_day(&[e.clone()], d("2026-01-10"))[0].when(d("2026-01-10"), true), "22:00 – 01:00");
        assert!(on_day(&[e], d("2026-01-12")).is_empty());
        let trip = one("DTSTART;VALUE=DATE:20260110\nDTEND;VALUE=DATE:20260113\nSUMMARY:Trip");
        let on: Vec<bool> = (9..14).map(|i| !on_day(&[trip.clone()], d(&format!("2026-01-{i:02}"))).is_empty()).collect();
        assert_eq!(on, [false, true, true, true, false]);
        assert_eq!([read_length("P1DT2H"), read_length("-PT15M"), read_length("P1W"), read_length("x")], [Some(1560), Some(-15), Some(10080), None]);
    }

    #[test]
    fn a_moved_day_replaces_the_original() {
        let text = "BEGIN:VEVENT\nUID:a\nDTSTART:20260105T090000\nRRULE:FREQ=DAILY;COUNT=3\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nRECURRENCE-ID:20260106T090000\nDTSTART:20260106T150000\nSUMMARY:Later\nEND:VEVENT\nBEGIN:VEVENT\nUID:b\nSTATUS:CANCELLED\nDTSTART:20260106T090000\nEND:VEVENT\n";
        let all = parse(text, Path::new("x"));
        let on = on_day(&all, d("2026-01-06"));
        assert_eq!((on.len(), on[0].event.title.as_str()), (1, "Later"));
    }

    #[test]
    fn writing_and_reading_again() {
        let e = Event {
            uid: "u".into(), title: "Büro; a, b \\ c — ஒரு மிக நீளமான தலைப்பு with a long title that must be folded somewhere".into(), place: "X, Y".into(), start: d("2026-12-31"),
            minute: Some(1380), length: 120, rule: Some(Rule { step: 2, ..Rule::simple(Every::Week) }), skip: vec![], remind: Some(30), file: "/x.ics".into(), own: true,
        };
        let text = to_ics(&e);
        assert!(text.lines().all(|l| l.len() <= 75), "{text}");
        assert_eq!(parse(&text, Path::new("/x.ics")), [e.clone()]);
        for more in ["DESCRIPTION:Bring cake", "EXDATE:20270114T230000", "ATTENDEE:mailto:a@b.c"] {
            let edited = text.replace("SUMMARY", &format!("{more}\r\nSUMMARY"));
            assert!(!parse(&edited, Path::new("/x.ics"))[0].own, "{more}");
        }
        assert!(!parse(&text.replace("INTERVAL=2", "COUNT=3"), Path::new("/x.ics"))[0].own);
        let all_day = Event { minute: None, length: 2, rule: None, remind: None, ..e };
        assert_eq!(parse(&to_ics(&all_day), Path::new("/x.ics")), [all_day]);
    }

    #[test]
    fn junk_does_no_harm() {
        for text in ["", "BEGIN:VEVENT", "BEGIN:VEVENT\nDTSTART:2026\nEND:VEVENT", "BEGIN:VEVENT\nDTSTART:20261399\nRRULE:FREQ=X\nEND:VEVENT", ":::\nBEGIN:VEVENT\nDTSTART:é0260101T\nRRULE:FREQ=DAILY;BYDAY=é\nEND:VEVENT"] {
            assert!(parse(text, Path::new("x")).len() <= 1);
        }
    }
}
