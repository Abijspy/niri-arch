//! Weather from Open-Meteo, which needs no account. It is only asked about the place the
//! person chose, and nothing is asked until they have chosen one.
use crate::calendar::{parse_date, Day};
use crate::settings::write;
use crate::system::{have, home, run_with, Run};
use crate::Res;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

const FRESH: i64 = 20 * 60;
const USABLE: i64 = 6 * 3600;

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Hour {
    pub minute: i64,
    pub temp: f64,
    pub code: i64,
    pub rain: Option<i64>,
    pub light: bool,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Forecast {
    pub day: Day,
    pub code: i64,
    pub high: f64,
    pub low: f64,
    pub rain: Option<i64>,
    pub sunrise: String,
    pub sunset: String,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Weather {
    pub place: String,
    pub temp: f64,
    pub feels: f64,
    pub humidity: i64,
    pub wind: String,
    pub code: i64,
    pub light: bool,
    pub hours: Vec<Hour>,
    pub days: Vec<Forecast>,
    /// When it was fetched, in seconds since 1970
    pub at: i64,
}

pub fn words(code: i64) -> &'static str {
    match code {
        0 => "Clear",
        1 => "Mostly clear",
        2 => "Partly cloudy",
        3 => "Overcast",
        45 | 48 => "Fog",
        51 | 53 | 55 => "Drizzle",
        56 | 57 => "Freezing drizzle",
        61 => "Light rain",
        63 => "Rain",
        65 => "Heavy rain",
        66 | 67 => "Freezing rain",
        71 => "Light snow",
        73 | 77 => "Snow",
        75 => "Heavy snow",
        80 | 81 => "Showers",
        82 => "Heavy showers",
        85 | 86 => "Snow showers",
        95 | 97 => "Thunderstorm",
        96 | 99 => "Thunderstorm with hail",
        _ => "Unknown",
    }
}
/// (icon name for windows, letter of the Nerd Font for the bar)
pub fn icon(code: i64, light: bool) -> (&'static str, char) {
    match code {
        0 | 1 if light => ("weather-clear-symbolic", '\u{e30d}'),
        0 | 1 => ("weather-clear-night-symbolic", '\u{e32b}'),
        2 if light => ("weather-few-clouds-symbolic", '\u{e302}'),
        2 => ("weather-few-clouds-night-symbolic", '\u{e37e}'),
        45 | 48 => ("weather-fog-symbolic", '\u{e313}'),
        51..=57 => ("weather-showers-scattered-symbolic", '\u{e31b}'),
        61..=67 => ("weather-showers-symbolic", '\u{e318}'),
        71..=77 | 85 | 86 => ("weather-snow-symbolic", '\u{e31a}'),
        80..=82 => ("weather-showers-symbolic", '\u{e319}'),
        95..=99 => ("weather-storm-symbolic", '\u{e31d}'),
        _ => ("weather-overcast-symbolic", '\u{e312}'),
    }
}

fn encode(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
fn get(address: &str) -> Res<Value> {
    if !have("curl") {
        return Err("curl is not installed.".into());
    }
    let out = run_with(&["curl", "-sS", "--proto", "=https", "--max-time", "15", "--max-filesize", "2000000", address], Run { seconds: 20, ..Run::default() })
        .map_err(|_| "The weather service can't be reached. Check your internet connection.".to_owned())?;
    let value: Value = serde_json::from_str(&out).map_err(|_| "The weather service gave an unexpected answer.")?;
    if value["error"] == true {
        return Err(format!("The weather service says: {}", value["reason"].as_str().unwrap_or("no reason given")));
    }
    Ok(value)
}

pub fn search(name: &str) -> Res<Vec<Place>> {
    if name.trim().chars().count() < 2 {
        return Err("Type at least two letters.".into());
    }
    read_places(&get(&format!("https://geocoding-api.open-meteo.com/v1/search?count=8&name={}", encode(name.trim())))?)
}
fn read_places(v: &Value) -> Res<Vec<Place>> {
    let list: Vec<Place> = v["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let mut parts: Vec<&str> = ["name", "admin1", "country"].iter().filter_map(|k| r[*k].as_str()).collect();
            parts.dedup();
            Some(Place { name: parts.join(", "), lat: r["latitude"].as_f64()?, lon: r["longitude"].as_f64()? })
        })
        .collect();
    if list.is_empty() { Err("No place with that name was found.".into()) } else { Ok(list) }
}

fn cache() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or(home().join(".cache")).join("niri-arch/weather.json")
}
/// The weather, from the last 20 minutes if possible. Older data is better than none.
pub fn weather(place: &Place, fahrenheit: bool, now: i64) -> Res<Weather> {
    let key = json!([place.lat, place.lon, fahrenheit]);
    let old: Value = fs::read_to_string(cache()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let at = if old["key"] == key { old["at"].as_i64().unwrap_or(0) } else { 0 };
    let age = now - at;
    if (0..FRESH).contains(&age) {
        if let Ok(w) = read(&old["data"], &place.name, at) {
            return Ok(w);
        }
    }
    let units = if fahrenheit { "&temperature_unit=fahrenheit&wind_speed_unit=mph" } else { "" };
    let address = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}&current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m,is_day\
         &hourly=temperature_2m,weather_code,precipitation_probability,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,sunrise,sunset\
         &forecast_days=7&timezone=auto{units}",
        place.lat, place.lon
    );
    match get(&address).and_then(|data| Ok((read(&data, &place.name, now)?, data))) {
        Ok((w, data)) => {
            let _ = write(&cache(), &json!({ "key": key, "at": now, "data": data }).to_string());
            Ok(w)
        }
        Err(_) if (0..USABLE).contains(&age) && at > 0 => read(&old["data"], &place.name, at),
        Err(text) => Err(text),
    }
}

fn read(v: &Value, place: &str, at: i64) -> Res<Weather> {
    let missing = || "The weather service left something out.".to_owned();
    let c = &v["current"];
    let time = c["time"].as_str().ok_or_else(missing)?;
    let (h, d) = (&v["hourly"], &v["daily"]);
    let clock = |t: &str| t.split_once('T').map(|x| x.1.to_owned()).unwrap_or_default();
    let minute = |t: &str| clock(t).split_once(':').and_then(|(h, m)| Some(h.parse::<i64>().ok()? * 60 + m.parse::<i64>().ok()?)).unwrap_or(0);
    let mut hours = vec![];
    for (i, t) in h["time"].as_array().into_iter().flatten().enumerate() {
        // ISO dates sort as text. The hour we are in counts as well.
        let t = t.as_str().unwrap_or("");
        if t.get(..13) >= time.get(..13) && hours.len() < 24 {
            if let Some(temp) = h["temperature_2m"][i].as_f64() {
                hours.push(Hour { minute: minute(t), temp, code: h["weather_code"][i].as_i64().unwrap_or(-1), rain: h["precipitation_probability"][i].as_i64(), light: h["is_day"][i] != 0 });
            }
        }
    }
    let mut days = vec![];
    for (i, t) in d["time"].as_array().into_iter().flatten().enumerate() {
        if let (Some(day), Some(high), Some(low)) = (t.as_str().and_then(parse_date), d["temperature_2m_max"][i].as_f64(), d["temperature_2m_min"][i].as_f64()) {
            days.push(Forecast {
                day, high, low,
                code: d["weather_code"][i].as_i64().unwrap_or(-1),
                rain: d["precipitation_probability_max"][i].as_i64(),
                sunrise: clock(d["sunrise"][i].as_str().unwrap_or("")),
                sunset: clock(d["sunset"][i].as_str().unwrap_or("")),
            });
        }
    }
    Ok(Weather {
        place: place.into(),
        temp: c["temperature_2m"].as_f64().ok_or_else(missing)?,
        feels: c["apparent_temperature"].as_f64().unwrap_or(0.0),
        humidity: c["relative_humidity_2m"].as_i64().unwrap_or(0),
        wind: format!("{:.0} {}", c["wind_speed_10m"].as_f64().unwrap_or(0.0), v["current_units"]["wind_speed_10m"].as_str().unwrap_or("km/h").replace("mp/h", "mph")),
        code: c["weather_code"].as_i64().unwrap_or(-1),
        light: c["is_day"] != 0,
        hours, days, at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers() {
        let v: Value = serde_json::from_str(include_str!("../../testdata/forecast.json")).unwrap();
        let w = read(&v, "Paris", 5).unwrap();
        assert_eq!((w.temp, w.humidity, w.wind.as_str(), words(w.code), w.light), (7.4, 81, "14 km/h", "Light rain", true));
        assert_eq!((w.hours[0].minute, w.hours.len(), w.hours[0].rain), (14 * 60, 3, Some(60)));
        assert_eq!((w.days.len(), w.days[0].sunrise.as_str(), w.days[1].low), (2, "08:42", 1.5));
        assert!(read(&json!({}), "x", 0).is_err());
        assert!(read(&json!({ "current": { "time": "é", "temperature_2m": 1 }, "hourly": { "time": ["é", 5] } }), "x", 0).is_ok());
    }

    #[test]
    fn places() {
        let v = json!({ "results": [{ "name": "Delhi", "admin1": "Delhi", "country": "India", "latitude": 28.65, "longitude": 77.23 }, { "name": "x" }] });
        assert_eq!(read_places(&v).unwrap(), [Place { name: "Delhi, India".into(), lat: 28.65, lon: 77.23 }]);
        assert!(read_places(&json!({})).is_err());
        assert_eq!(encode("São Paulo&x=1"), "S%C3%A3o%20Paulo%26x%3D1");
    }
}
