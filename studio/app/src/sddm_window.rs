//! The SDDM Studio window and its command line.
use crate::sddm::{self, config_request, key, look_get, look_request, look_set, Field, Key, Kind, Look, Theme, OWN_CONF, SCHEMA};
use crate::settings::{copy_folder, cursor_themes, TempFolder};
use crate::system::{have, home, people};
use crate::ui::*;
use crate::Res;
use gtk::prelude::*;
use gtk::glib;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

pub const APP_ID: &str = "io.github.abijspy.SddmStudio";
const fn one(name: &'static str, icon: &'static str, pages: &'static [&'static str]) -> Group {
    Group { name, icon, pages }
}
const GROUPS: Groups = &[
    one("Theme", "applications-graphics-symbolic", &["Theme"]),
    one("Appearance", "preferences-system-symbolic", &["Appearance"]),
    one("Login", "system-log-out-symbolic", &["Login"]),
    one("Users", "avatar-default-symbolic", &["Users"]),
    one("Display", "video-display-symbolic", &["Display"]),
    one("Advanced", "emblem-system-symbolic", &["Advanced"]),
];

/// Everything that can be edited
#[derive(Clone, PartialEq, Default)]
struct State {
    conf: Vec<(Key, String)>,
    /// theme -> what the person changed
    looks: BTreeMap<String, Look>,
    /// theme -> another config file of it
    variants: BTreeMap<String, String>,
    /// (theme, setting) -> (picture to copy in, value)
    images: BTreeMap<(String, String), (PathBuf, String)>,
}
struct App {
    ui: Shell,
    themes: RefCell<Vec<Theme>>,
    now: RefCell<BTreeMap<Key, (String, PathBuf)>>,
    state: RefCell<State>,
    saved: RefCell<State>,
    busy: Cell<bool>,
    page: RefCell<String>,
    area: RefCell<Option<gtk::ScrolledWindow>>,
}

fn conf_get<'a>(conf: &'a [(Key, String)], k: &Key) -> Option<&'a str> {
    conf.iter().find(|x| x.0 == *k).map(|x| x.1.as_str())
}

/// Open SDDM's own greeter in test mode on a temporary copy with unsaved changes.
fn preview(theme: &Theme, config: &str, look: &Look, images: &[(PathBuf, String)]) -> Res<std::process::Child> {
    let greeter = if theme.qt6 { "sddm-greeter-qt6" } else { "sddm-greeter" };
    if !have(greeter) {
        return Err(format!("{greeter} is not installed, so this theme can't be previewed."));
    }
    let temp = TempFolder::new()?;
    let copy = temp.0.join(&theme.id);
    let bad = |e: std::io::Error| e.to_string();
    copy_folder(&theme.folder, &copy).map_err(bad)?;
    if config != theme.config {
        let meta = copy.join("metadata.desktop");
        let text = std::fs::read_to_string(&meta).map_err(bad)?;
        let lines: Vec<String> = text.lines().map(|l| if l.starts_with("ConfigFile=") { format!("ConfigFile={config}") } else { l.into() }).collect();
        std::fs::write(&meta, lines.join("\n") + "\n").map_err(bad)?;
    }
    let mut sections: BTreeMap<&str, String> = BTreeMap::new();
    for (full, value) in look {
        let (section, name) = full.rsplit_once('/').unwrap_or(("General", full));
        *sections.entry(section).or_default() += &format!("{name}=\"{}\"\n", value.replace('\\', "\\\\").replace('"', "\\\""));
    }
    let text: String = sections.iter().map(|(s, rows)| format!("[{s}]\n{rows}\n")).collect();
    std::fs::write(copy.join(format!("{config}.user")), text).map_err(bad)?;
    for (source, inside) in images {
        std::fs::copy(source, copy.join(inside)).map_err(bad)?;
    }
    let child = Command::new("sh")
        .args(["-c", r#""$1" --test-mode --theme "$2"; rm -rf -- "$3""#, "sh", greeter])
        .args([&copy, &temp.0])
        .spawn()
        .map_err(bad)?;
    std::mem::forget(temp); // the shell deletes it when the preview closes
    Ok(child)
}

impl App {
    fn new(app: &gtk::Application) -> Rc<App> {
        let me = Rc::new(App {
            ui: Shell::new(app, "SDDM Studio", GROUPS),
            themes: RefCell::default(),
            now: RefCell::default(),
            state: RefCell::default(),
            saved: RefCell::default(),
            busy: Cell::default(),
            page: RefCell::new("Theme".into()),
            area: RefCell::default(),
        });
        me.ui.preview.set_tooltip_text(Some("Open the login screen in a window, with unsaved changes. Close the window to end it."));
        me.read();
        let a = me.clone();
        me.ui.nav.on_page(move |page| {
            *a.page.borrow_mut() = page.to_owned();
            a.draw(0.0);
        });
        let a = me.clone();
        me.ui.save.connect_clicked(move |_| a.save());
        let a = me.clone();
        me.ui.undo.connect_clicked(move |_| {
            let b = a.clone();
            let go = move || b.send(vec![json!({ "op": "undo" })], vec![]);
            if a.dirty() {
                sure(&a.ui.window, "Undo the last save? Your unsaved changes will be lost too.", "Undo", go);
            } else {
                go();
            }
        });
        let a = me.clone();
        me.ui.preview.connect_clicked(move |_| {
            if let Err(text) = a.preview() {
                problem(&a.ui.window, "The preview didn't start", &text);
            }
        });
        let a = me.clone();
        me.ui.window.connect_close_request(move |w| {
            if !a.dirty() {
                return glib::Propagation::Proceed;
            }
            let (a2, w) = (a.clone(), w.clone());
            sure(&a.ui.window, "Close without saving your changes?", "Discard", move || {
                *a2.state.borrow_mut() = a2.saved.borrow().clone();
                w.close();
            });
            glib::Propagation::Stop
        });
        me.ui.go("Theme");
        me
    }
    /// Read everything from disk and forget unsaved changes.
    fn read(&self) {
        let themes = sddm::themes();
        let state = State {
            conf: sddm::read_conf(Path::new(OWN_CONF)),
            looks: themes.iter().map(|t| (t.id.clone(), t.user(&t.config))).collect(),
            ..Default::default()
        };
        *self.themes.borrow_mut() = themes;
        *self.now.borrow_mut() = sddm::effective();
        *self.saved.borrow_mut() = state.clone();
        *self.state.borrow_mut() = state;
    }
    fn dirty(&self) -> bool {
        *self.state.borrow() != *self.saved.borrow()
    }
    fn refresh(&self) {
        let (dirty, busy) = (self.dirty(), self.busy.get());
        self.ui.save.set_sensitive(dirty && !busy);
        self.ui.undo.set_sensitive(!busy);
        self.ui.preview.set_sensitive(self.theme().is_some());
        self.ui.status.set_text(if dirty { "Unsaved changes" } else { "Changes show at the next login screen" });
    }
    fn draw(self: &Rc<Self>, place: f64) {
        let name = self.page.borrow().clone();
        let area = match name.as_str() {
            "Theme" => self.theme_page(),
            "Appearance" => self.look_page(),
            other => self.settings_page(other),
        };
        self.ui.stack.add_child(&area);
        self.ui.stack.set_visible_child(&area);
        if let Some(old) = self.area.replace(Some(area.clone())) {
            self.ui.stack.remove(&old);
        }
        self.refresh();
        glib::idle_add_local_once(move || area.vadjustment().set_value(place));
    }
    fn redraw_soon(self: &Rc<Self>) {
        let me = self.clone();
        glib::idle_add_local_once(move || {
            let place = me.area.borrow().as_ref().map(|a| a.vadjustment().value()).unwrap_or(0.0);
            me.draw(place);
        });
    }

    // ---------- values ----------
    /// The value from other files, or SDDM's default
    fn base(&self, k: &Key) -> String {
        let mut value = sddm::default_of(k).unwrap_or("").to_owned();
        for path in sddm::conf_files().into_iter().filter(|p| p != Path::new(OWN_CONF)) {
            if let Some(v) = conf_get(&sddm::read_conf(&path), k) {
                value = v.to_owned();
            }
        }
        value
    }
    fn value(&self, k: &Key) -> String {
        conf_get(&self.state.borrow().conf, k).map(str::to_owned).unwrap_or_else(|| self.base(k))
    }
    fn set(&self, k: &Key, value: &str) {
        let base = self.base(k);
        {
            let conf = &mut self.state.borrow_mut().conf;
            match conf.iter_mut().find(|x| x.0 == *k) {
                _ if value == base => conf.retain(|x| x.0 != *k),
                Some(old) => old.1 = value.into(),
                None => conf.push((k.clone(), value.into())),
            }
        }
        self.refresh();
    }
    fn theme(&self) -> Option<Theme> {
        let id = self.value(&key("Theme", "Current"));
        self.themes.borrow().iter().find(|t| t.id == id).cloned()
    }
    fn config_of(&self, theme: &Theme) -> String {
        self.state.borrow().variants.get(&theme.id).cloned().unwrap_or(theme.config.clone())
    }
    fn set_look(&self, theme: &str, name: &str, value: &str, default: Option<&str>) {
        look_set(self.state.borrow_mut().looks.entry(theme.into()).or_default(), name, Some(value).filter(|v| Some(*v) != default));
        self.refresh();
    }

    // ---------- pages ----------
    fn theme_page(self: &Rc<Self>) -> gtk::ScrolledWindow {
        let (area, column) = page("Theme", &format!("Themes installed in {}", sddm::THEMES));
        let grid = cards();
        let current = self.value(&key("Theme", "Current"));
        for t in self.themes.borrow().iter() {
            let mut look = t.defaults(&t.config);
            for (k, v) in self.state.borrow().looks.get(&t.id).into_iter().flatten() {
                look_set(&mut look, k, Some(v));
            }
            let picture = look.iter().filter(|(k, v)| sddm::field(k, v) == Field::Image).find_map(|(_, v)| t.resolve(v));
            add_card(&grid, &t.name, &t.id, t.shot.clone().or(picture), &[], t.id == current);
        }
        if self.themes.borrow().is_empty() {
            column.append(&label("No themes are installed there yet.", ""));
        }
        let me = self.clone();
        grid.connect_child_activated(move |_, c| me.set(&key("Theme", "Current"), &c.widget_name()));
        column.append(&grid);
        if let Some(t) = self.theme().filter(|t| !t.about.is_empty()) {
            column.append(&label(&format!("{}: {}", t.name, t.about), "hint"));
        }
        area
    }

    fn look_page(self: &Rc<Self>) -> gtk::ScrolledWindow {
        let Some(theme) = self.theme() else { return page("Appearance", "Choose a theme first.").0 };
        let (area, column) = page("Appearance", &format!("Settings of the theme “{}”. Its own files stay unchanged, so Reset always works.", theme.name));
        let config = self.config_of(&theme);
        let defaults = Rc::new(theme.defaults(&config));
        let look = self.state.borrow().looks.get(&theme.id).cloned().unwrap_or_default();

        let presets = theme.presets();
        if !presets.is_empty() {
            column.append(&heading("Color presets"));
            let line = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).max_children_per_line(5).column_spacing(6).row_spacing(6).build();
            for (name, values) in presets {
                let title: Vec<String> = name.split('-').map(|w| w[..1].to_uppercase() + &w[1..]).collect();
                let (me, id, d) = (self.clone(), theme.id.clone(), defaults.clone());
                line.append(&button(&title.join(" "), move || {
                    for (k, v) in &values {
                        me.state.borrow_mut().images.remove(&(id.clone(), k.clone()));
                        me.set_look(&id, k, v, look_get(&d, k));
                    }
                    me.redraw_soon();
                }));
            }
            column.append(&line);
        }
        let variants = theme.variants();
        if !variants.is_empty() {
            let (me, t) = (self.clone(), theme.clone());
            let choose = menu(&same(variants), &config, move |v| {
                {
                    let mut s = me.state.borrow_mut();
                    if v == t.config {
                        s.variants.remove(&t.id);
                    } else {
                        s.variants.insert(t.id.clone(), v.into());
                    }
                    s.images.retain(|k, _| k.0 != t.id);
                    s.looks.insert(t.id.clone(), t.user(v));
                }
                me.refresh();
                me.redraw_soon();
            });
            column.append(&row("Style", &choose, "This theme ships several ready-made styles."));
        }

        let notes = theme.notes();
        if defaults.is_empty() {
            column.append(&label("This theme has no settings.", ""));
        }
        let mut section: Option<String> = None;
        for (name, default) in defaults.iter() {
            let (group, short) = name.rsplit_once('/').unwrap_or(("", name));
            if section.as_deref() != Some(group) && (!group.is_empty() || section.is_some()) {
                column.append(&heading(if group.is_empty() { "General" } else { group }));
            }
            section = Some(group.to_owned());
            let note = &notes[name.as_str()];
            let title = note["label"].as_str().map(str::to_owned).unwrap_or_else(|| words(short));
            let now = look_get(&look, name).unwrap_or(default).to_owned();
            let (me, id, k, d) = (self.clone(), theme.id.clone(), name.clone(), default.clone());
            let write = move |v: &str| me.set_look(&id, &k, v, Some(&d));
            let choices = note["kind"].as_str().and_then(|k| k.strip_prefix("choice:"));
            let control: gtk::Widget = match sddm::field(name, default) {
                _ if choices.is_some() => menu(&same(choices.unwrap().split('|')), &now, write).upcast(),
                Field::Bool => switch(now.to_lowercase() == "true", move |on| write(if on { "true" } else { "false" })).upcast(),
                Field::Color => color(&now, write).upcast(),
                Field::Int if now.parse::<i64>().is_ok() => {
                    spin(now.parse().unwrap(), note["min"].as_i64().unwrap_or(-99999), note["max"].as_i64().unwrap_or(99999), move |n| write(&n.to_string())).upcast()
                }
                Field::Font => font(&now, false, write).upcast(),
                Field::Image => self.image_control(&theme, name, default, &now).upcast(),
                _ => entry(&now, "", 280, write).upcast(),
            };
            let end: Option<(&str, Box<dyn Fn()>)> = look_get(&look, name).is_some().then(|| {
                let (me, id, k) = (self.clone(), theme.id.clone(), name.clone());
                let action: Box<dyn Fn()> = Box::new(move || {
                    let mut s = me.state.borrow_mut();
                    look_set(s.looks.entry(id.clone()).or_default(), &k, None);
                    s.images.remove(&(id.clone(), k.clone()));
                    drop(s);
                    me.refresh();
                    me.redraw_soon();
                });
                ("Reset", action)
            });
            column.append(&row_with(&title, &control, Extra { hint: note["help"].as_str().unwrap_or(""), end, ..Default::default() }));
        }
        area
    }
    fn image_control(self: &Rc<Self>, theme: &Theme, name: &str, default: &str, now: &str) -> gtk::Box {
        let pending = self.state.borrow().images.get(&(theme.id.clone(), name.to_owned())).map(|x| x.0.clone());
        let small = thumb(pending.or_else(|| theme.resolve(now)), 128, 72);
        let (me, t, k, d) = (self.clone(), theme.clone(), name.to_owned(), default.to_owned());
        let choose = button("Choose…", move || {
            let (m, t, k, d) = (me.clone(), t.clone(), k.clone(), d.clone());
            choose_file(&me.ui.window, "Choose a picture", "Pictures", PICTURES, &pictures_folder(), move |path| match t.image(&d, &path) {
                Ok((_, value, _)) => {
                    m.state.borrow_mut().images.insert((t.id.clone(), k.clone()), (path, value.clone()));
                    m.set_look(&t.id, &k, &value, Some(&d));
                    m.redraw_soon();
                }
                Err(text) => problem(&m.ui.window, "That picture can't be used", &text),
            });
        });
        beside(&[small.upcast_ref(), choose.upcast_ref()])
    }

    fn settings_page(self: &Rc<Self>, name: &str) -> gtk::ScrolledWindow {
        let hint = if name == "Advanced" {
            format!("Wrong values here can keep the login screen from starting. If that happens, press Ctrl+Alt+F3, log in, and run: sudo rm {OWN_CONF}")
        } else {
            String::new()
        };
        let (area, column) = page(name, &hint);
        let mut mine: Vec<Key> = SCHEMA.iter().filter(|s| s.page == name).map(|s| key(s.section, s.key)).collect();
        if name == "Login" {
            mine.push(key("Theme", "Current"));
        }
        let blocked = sddm::overriders(&mine);
        if !blocked.is_empty() {
            let names: Vec<String> = blocked.iter().map(|(p, k, _)| format!("{} in {}", k.1, p.display())).collect();
            let me = self.clone();
            let fix = button("Manage them here", move || me.take_over(&blocked));
            let card = row(&format!("These settings are also set in files that SDDM reads later, so those win over what you choose here: {}.", names.join(", ")), &fix, "");
            card.add_css_class("warn");
            column.append(&card);
        }
        for s in SCHEMA.iter().filter(|s| s.page == name) {
            let k = key(s.section, s.key);
            let now = self.value(&k);
            let (me, k2) = (self.clone(), k.clone());
            let write = move |v: &str| me.set(&k2, v);
            let first = |text: &str, list: Vec<String>| [vec![(String::new(), text.to_owned())], same(list)].concat();
            let control: gtk::Widget = match s.kind {
                Kind::Bool => switch(now.to_lowercase() == "true", move |on| write(if on { "true" } else { "false" })).upcast(),
                Kind::Int => spin(now.parse().unwrap_or(0), 0, 2_000_000, move |n| write(&n.to_string())).upcast(),
                Kind::Text => entry(&now, "", 300, write).upcast(),
                Kind::Choice(all) => menu(&same(all.iter().copied()), &now, write).upcast(),
                Kind::Cursor => menu(&first("Default", cursor_themes()), &now, write).upcast(),
                Kind::Font => font(&now, false, write).upcast(),
                Kind::User => menu(&first("Off", people().unwrap_or_default().into_iter().map(|p| p.name).filter(|n| n != "root").collect()), &now, write).upcast(),
                Kind::Session => menu(&first("Last used", sessions()), &now, write).upcast(),
            };
            let origin = self.now.borrow().get(&k).filter(|x| x.1 != Path::new(OWN_CONF)).map(|x| format!("Currently set in {}", x.1.display())).unwrap_or_default();
            let end: Option<(&str, Box<dyn Fn()>)> = conf_get(&self.state.borrow().conf, &k).is_some().then(|| {
                let me = self.clone();
                let action: Box<dyn Fn()> = Box::new(move || {
                    me.state.borrow_mut().conf.retain(|x| x.0 != k);
                    me.refresh();
                    me.redraw_soon();
                });
                ("Reset", action)
            });
            column.append(&row_with(s.label, &control, Extra { hint: s.help, origin: &origin, danger: s.kind == Kind::User, end }));
        }
        if name == "Users" {
            column.append(&heading("Pictures"));
            for p in people().unwrap_or_default().into_iter().filter(|p| p.name != "root") {
                let (me, user) = (self.clone(), p.name.clone());
                let choose = button("Choose…", move || {
                    if me.dirty() {
                        return problem(&me.ui.window, "Save your changes first", "Pictures are saved right away, which would drop your other unsaved changes.");
                    }
                    let (m, user) = (me.clone(), user.clone());
                    choose_file(&me.ui.window, "Choose a picture", "Pictures", PICTURES, &home(), move |path| match sddm::face_request(&user, &path) {
                        Ok(request) => m.send(vec![request], vec![]),
                        Err(text) => problem(&m.ui.window, "That picture can't be used", &text),
                    });
                });
                column.append(&row(&p.name, &choose, "Saved right away"));
            }
        }
        area
    }
    /// Comment the lines out elsewhere and keep their values in our file.
    fn take_over(self: &Rc<Self>, blocked: &[(PathBuf, Key, String)]) {
        let mut values = self.saved.borrow().conf.clone();
        let mut files: BTreeMap<&Path, Vec<Value>> = BTreeMap::new();
        for (path, k, v) in blocked {
            values.retain(|x| x.0 != *k);
            values.push((k.clone(), v.clone()));
            files.entry(path).or_default().push(json!([k.0, k.1]));
        }
        let mut requests: Vec<Value> = files.iter().map(|(f, items)| json!({ "op": "release", "file": f.to_string_lossy(), "items": items })).collect();
        requests.push(config_request(&values));
        self.send(requests, vec![]);
    }

    // ---------- saving ----------
    /// What to send now, and what only makes sense once a new variant is active
    fn requests(&self) -> Res<(Vec<Value>, Vec<Value>)> {
        let (s, saved) = (self.state.borrow(), self.saved.borrow());
        let (mut now, mut later) = (vec![], vec![]);
        for (_, v) in &s.conf {
            sddm::check_value(v)?;
        }
        if s.conf != saved.conf {
            now.push(config_request(&s.conf));
        }
        for t in self.themes.borrow().iter() {
            let config = s.variants.get(&t.id).unwrap_or(&t.config);
            let look = &s.looks[&t.id];
            let defaults = t.defaults(config);
            for ((owner, k), (source, value)) in &s.images {
                if *owner == t.id && look_get(look, k) == Some(value) {
                    now.push(t.image(look_get(&defaults, k).unwrap_or(""), source)?.0);
                }
            }
            if s.variants.contains_key(&t.id) {
                now.push(json!({ "op": "theme_variant", "theme": t.id, "file": config }));
                if *look != t.user(config) {
                    later.push(look_request(&t.id, look));
                }
            } else if *look != saved.looks[&t.id] {
                now.push(look_request(&t.id, look));
            }
        }
        Ok((now, later))
    }
    fn save(self: &Rc<Self>) {
        if self.busy.get() || !self.dirty() {
            return;
        }
        let (now, later) = match self.requests() {
            Ok(r) => r,
            Err(text) => return problem(&self.ui.window, "Not saved", &text),
        };
        let k = key("Autologin", "User");
        let user = conf_get(&self.state.borrow().conf, &k).unwrap_or("").to_owned();
        let before = conf_get(&self.saved.borrow().conf, &k).unwrap_or("").to_owned();
        if !user.is_empty() && user != before {
            let me = self.clone();
            sure(
                &self.ui.window,
                &format!("Turn on automatic login for {user}? Anyone who starts this computer will get into this account without a password."),
                "Turn on",
                move || me.send(now, later),
            );
        } else {
            self.send(now, later);
        }
    }
    fn send(self: &Rc<Self>, requests: Vec<Value>, later: Vec<Value>) {
        if self.busy.replace(true) {
            return;
        }
        self.refresh();
        self.ui.status.set_text("Saving…");
        let me = self.clone();
        work(
            move || {
                let text = sddm::call_helper(&requests)?;
                if later.is_empty() { Ok(text) } else { sddm::call_helper(&later) }
            },
            move |done| {
                me.busy.set(false);
                match done {
                    Ok(text) => {
                        let place = me.area.borrow().as_ref().map(|a| a.vadjustment().value()).unwrap_or(0.0);
                        me.read();
                        me.draw(place);
                        me.ui.status.set_text(&text);
                    }
                    Err(text) => {
                        me.refresh();
                        problem(&me.ui.window, "Not saved", &text);
                    }
                }
            },
        );
    }
    fn preview(&self) -> Res<()> {
        let theme = self.theme().ok_or("Choose a theme first.")?;
        let (config, s) = (self.config_of(&theme), self.state.borrow());
        let defaults = theme.defaults(&config);
        let mut images = vec![];
        for ((owner, k), (source, _)) in &s.images {
            if *owner == theme.id {
                images.push((source.clone(), theme.image(look_get(&defaults, k).unwrap_or(""), source)?.2));
            }
        }
        let mut child = preview(&theme, &config, &s.looks[&theme.id], &images)?;
        std::thread::spawn(move || child.wait());
        Ok(())
    }
}

fn sessions() -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for folder in ["/usr/share/wayland-sessions", "/usr/share/xsessions", "/usr/local/share/wayland-sessions", "/usr/local/share/xsessions"] {
        let names = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned());
        out.extend(names.filter(|n| n.ends_with(".desktop")));
    }
    out.sort();
    out.dedup();
    out
}
/// "panelPosition" and "panel-position" become "Panel position".
fn words(name: &str) -> String {
    let mut out = String::new();
    let mut before = ' ';
    for c in name.chars() {
        if c == '-' || c == '_' {
            out.push(' ');
        } else if c.is_uppercase() && before.is_lowercase() {
            out.push(' ');
            out.extend(c.to_lowercase());
        } else if out.is_empty() {
            out.extend(c.to_uppercase());
        } else {
            out.push(c);
        }
        before = c;
    }
    out
}

// ---------- command line ----------
const HELP: &str = "SDDM Studio: a graphical editor for SDDM settings and themes.

  sddm-studio                       open the editor
  sddm-studio --list                show every setting, its value and where it comes from
  sddm-studio --set Section/Key=VALUE [...]      an empty VALUE goes back to the default
  sddm-studio --theme NAME          switch theme
  sddm-studio --preset NAME         apply a color preset of the current theme
  sddm-studio --preview [NAME]      show a theme in a window
  sddm-studio --undo                revert the last save";

fn find_theme(name: Option<&str>) -> Res<Theme> {
    let name = name.map(str::to_owned).unwrap_or_else(|| sddm::effective().get(&key("Theme", "Current")).map(|x| x.0.clone()).unwrap_or_default());
    let all = sddm::themes();
    all.iter().find(|t| t.id == name).cloned().ok_or_else(|| {
        let ids: Vec<&str> = all.iter().map(|t| t.id.as_str()).collect();
        format!("Theme not found: {}. Installed: {}", if name.is_empty() { "(none set)" } else { &name }, ids.join(", "))
    })
}
fn save_values(changes: Vec<(Key, String)>) -> Res<String> {
    let mut values = sddm::read_conf(Path::new(OWN_CONF));
    for (k, v) in &changes {
        sddm::check_value(v)?;
        values.retain(|x| x.0 != *k);
        if !v.is_empty() {
            values.push((k.clone(), v.clone()));
        }
    }
    let mut text = sddm::call_helper(&[config_request(&values)])?;
    let keys: Vec<Key> = changes.into_iter().map(|c| c.0).collect();
    for (path, k, _) in sddm::overriders(&keys) {
        text += &format!("\nNote: {} also sets {}/{}, and it wins.", path.display(), k.0, k.1);
    }
    Ok(text)
}
fn command(args: &[&str]) -> Res<String> {
    match args {
        ["--list"] => {
            let now = sddm::effective();
            let mut rows: Vec<String> = SCHEMA.iter().map(|s| (key(s.section, s.key), s.default)).chain([(key("Theme", "Current"), "")]).map(|(k, d)| {
                let (value, origin) = now.get(&k).map(|(v, p)| (v.as_str(), p.display().to_string())).unwrap_or((d, "default".into()));
                format!("{}/{}={value}    [{origin}]", k.0, k.1)
            }).collect();
            rows.sort();
            Ok(rows.join("\n"))
        }
        ["--set", items @ ..] if !items.is_empty() => {
            let mut changes = vec![];
            for item in items {
                let parsed = item.split_once('=').and_then(|(name, v)| Some((name.split_once('/')?, v))).map(|((s, k), v)| (key(s, k), v.to_owned()));
                changes.push(parsed.filter(|(k, _)| sddm::default_of(k).is_some()).ok_or(format!("Unknown setting: {item}. See sddm-studio --list"))?);
            }
            save_values(changes)
        }
        ["--theme", name] => save_values(vec![(key("Theme", "Current"), find_theme(Some(name))?.id)]),
        ["--preset", name] => {
            let theme = find_theme(None)?;
            let presets = theme.presets();
            let Some((_, values)) = presets.iter().find(|p| p.0 == *name) else {
                let names: Vec<&str> = presets.iter().map(|p| p.0.as_str()).collect();
                return Err(format!("{} has no preset {name}. Available: {}", theme.name, names.join(", ")));
            };
            let mut look = theme.user(&theme.config);
            for (k, v) in values {
                look_set(&mut look, k, Some(v));
            }
            sddm::call_helper(&[look_request(&theme.id, &look)])
        }
        ["--preview"] | ["--preview", _] => {
            let theme = find_theme(args.get(1).copied())?;
            preview(&theme, &theme.config, &theme.user(&theme.config), &[])?.wait().map_err(|e| e.to_string())?;
            Ok(String::new())
        }
        ["--undo"] => sddm::call_helper(&[json!({ "op": "undo" })]),
        ["--help"] | ["-h"] => Ok(HELP.into()),
        ["--version"] => Ok(format!("sddm-studio {}", env!("CARGO_PKG_VERSION"))),
        _ => Err(HELP.into()),
    }
}

pub fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        return match command(&args.iter().map(String::as_str).collect::<Vec<_>>()) {
            Ok(text) => {
                println!("{text}");
                glib::ExitCode::SUCCESS
            }
            Err(text) => {
                eprintln!("{text}");
                glib::ExitCode::FAILURE
            }
        };
    }
    let app = gtk::Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| {
        load_style();
        follow_style(|| {});
    });
    app.connect_activate(|app| match app.active_window() {
        Some(w) => w.present(),
        None => App::new(app).ui.window.present(),
    });
    app.run()
}

#[cfg(test)]
mod tests {
    #[test]
    fn labels() {
        assert_eq!(super::words("panelPosition"), "Panel position");
        assert_eq!(super::words("animated-background"), "Animated background");
    }
}
