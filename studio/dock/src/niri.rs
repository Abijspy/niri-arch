//! Talks to niri over its socket.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

#[derive(Clone, PartialEq, Debug)]
pub struct Window {
    pub id: u64,
    pub app: String,
    pub title: String,
    pub focused: bool,
    pub workspace: Option<u64>,
}
#[derive(Clone, PartialEq, Debug, Default)]
pub struct State {
    pub windows: Vec<Window>,
    /// The workspace shown on each monitor
    pub shown: Vec<(String, u64)>,
    pub overview: bool,
}
impl State {
    /// Is the monitor's workspace empty?
    pub fn empty(&self, monitor: &str) -> bool {
        self.shown.iter().find(|s| s.0 == monitor).is_some_and(|s| !self.windows.iter().any(|w| w.workspace == Some(s.1)))
    }
}

fn open(request: &Value) -> std::io::Result<BufReader<UnixStream>> {
    let path = std::env::var_os("NIRI_SOCKET").ok_or(std::io::ErrorKind::NotFound)?;
    let mut s = UnixStream::connect(path)?;
    s.write_all(format!("{request}\n").as_bytes())?;
    Ok(BufReader::new(s))
}
fn ask(request: Value) -> std::io::Result<Value> {
    let mut reader = open(&request)?;
    reader.get_ref().set_read_timeout(Some(Duration::from_secs(3)))?;
    let mut line = String::new();
    reader.read_line(&mut line)?;
    Ok(serde_json::from_str::<Value>(&line)?["Ok"].take())
}
/// Failing is harmless: the window may be gone already.
pub fn act(action: Value) {
    std::thread::spawn(move || ask(json!({ "Action": action })));
}
pub fn focus(id: u64) {
    act(json!({ "FocusWindow": { "id": id } }));
}
pub fn close(id: u64) {
    act(json!({ "CloseWindow": { "id": id } }));
}

pub fn read(windows: &Value, workspaces: &Value) -> State {
    let text = |v: &Value| v.as_str().unwrap_or("").to_owned();
    let mut all: Vec<Window> = windows["Windows"].as_array().into_iter().flatten()
        .filter_map(|w| Some(Window { id: w["id"].as_u64()?, app: text(&w["app_id"]), title: text(&w["title"]), focused: w["is_focused"] == true, workspace: w["workspace_id"].as_u64() }))
        .collect();
    all.sort_by_key(|w| w.id); // the order they were opened in
    let shown = workspaces["Workspaces"].as_array().into_iter().flatten().filter(|w| w["is_active"] == true).filter_map(|w| Some((text(&w["output"]), w["id"].as_u64()?))).collect();
    State { windows: all, shown, overview: false }
}

/// Calls `tell` with every new state, until niri ends.
pub fn follow(tell: impl Fn(State)) {
    let Ok(events) = open(&json!("EventStream")) else { return };
    let (mut overview, mut last) = (false, None);
    for line in events.lines() {
        let Ok(line) = line else { break };
        let event: Value = serde_json::from_str(&line).unwrap_or_default();
        if let Some(open) = event["OverviewOpenedOrClosed"]["is_open"].as_bool() {
            overview = open;
        } else if !line.contains("Window") && !line.contains("Workspace") {
            continue;
        }
        let (Ok(windows), Ok(workspaces)) = (ask(json!("Windows")), ask(json!("Workspaces"))) else { continue };
        let state = State { overview, ..read(&windows, &workspaces) };
        if last.as_ref() != Some(&state) {
            tell(state.clone());
            last = Some(state);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading() {
        let windows = json!({ "Windows": [{ "id": 7, "app_id": "b", "title": "B", "is_focused": true, "workspace_id": 2 }, { "id": 3, "app_id": null, "title": null, "is_focused": false, "workspace_id": null }, { "x": 1 }] });
        let workspaces = json!({ "Workspaces": [{ "id": 2, "output": "DP-1", "is_active": true }, { "id": 5, "output": "eDP-1", "is_active": true }, { "id": 6, "output": "eDP-1", "is_active": false }] });
        let s = read(&windows, &workspaces);
        assert_eq!(s.windows.iter().map(|w| w.id).collect::<Vec<_>>(), [3, 7]);
        assert!(!s.empty("DP-1") && s.empty("eDP-1") && !s.empty("gone"));
        assert_eq!(read(&Value::Null, &Value::Null), State::default());
    }
}
