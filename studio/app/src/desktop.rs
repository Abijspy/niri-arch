//! The Desktop Studio window: saved settings, colors, monitors, shortcuts and bar modules.
use crate::scheme;
use crate::settings::{self, Data, Kind, Screen, AREAS, MODULES, SCHEMA};
use crate::system::{have, home, root, run_with, start, state_dir, Run};
use crate::ui::*;
use crate::{live, Res};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

pub const APP_ID: &str = "io.github.abijspy.DesktopStudio";

const fn group(name: &'static str, icon: &'static str, pages: &'static [&'static str]) -> Group {
    Group { name, icon, pages }
}
const GROUPS: Groups = &[
    group("Connections", "network-wireless-symbolic", &["Network", "Bluetooth"]),
    group("Screen and sound", "video-display-symbolic", &["Displays", "Sound", "Screenshots"]),
    group("Input", "input-keyboard-symbolic", &["Keyboard", "Mouse and touchpad", "Other pointers", "Shortcuts"]),
    group("Look", "applications-graphics-symbolic", &["Colors", "Fonts and icons", "Effects"]),
    group("Windows", "window-new-symbolic", &["Windows", "Workspaces", "Overview", "Window rules", "Panel rules"]),
    group("Bar and menus", "view-more-symbolic", &["Waybar", "Bar modules", "Dock", "Clock and weather", "Rofi", "Notifications"]),
    group("Apps", "view-app-grid-symbolic", &["Default apps", "Startup", "Terminal"]),
    group("Accounts", "avatar-default-symbolic", &["Users", "Login screen", "Privacy"]),
    group("System", "emblem-system-symbolic", &["Power", "Storage", "Updates", "Printers", "Date and time", "Language", "Accessibility", "Advanced"]),
    group("About", "help-about-symbolic", &["About"]),
];

const COLOR_NAMES: [(&str, &str); 14] = [
    ("base", "Background"), ("mantle", "Darker background"), ("surface", "Raised surface"), ("overlay", "Faint text"), ("text", "Text"),
    ("subtext", "Secondary text"), ("accent", "Accent"), ("accent2", "Second accent"), ("red", "Red"), ("orange", "Orange"),
    ("yellow", "Yellow"), ("green", "Green"), ("cyan", "Cyan"), ("blue", "Blue"),
];

pub struct App {
    pub ui: Shell,
    pub data: RefCell<Data>,
    saved: RefCell<Data>,
    built: RefCell<HashMap<String, gtk::ScrolledWindow>>,
    page: RefCell<String>,
    /// The account shown in detail on the Users page
    pub person: RefCell<String>,
    /// The bar module to select again after the page is redrawn
    held: RefCell<String>,
}

fn pages() -> impl Iterator<Item = &'static str> {
    GROUPS.iter().flat_map(|g| g.pages.iter().copied())
}
fn group_of(page: &str) -> &'static str {
    GROUPS.iter().find(|g| g.pages.contains(&page)).map(|g| g.name).unwrap_or("")
}

/// Search ignores case and hyphens, so "wifi" finds "Wi-Fi".
fn plain(text: &str) -> String {
    text.to_lowercase().replace('-', "")
}
/// (page, setting) for each match
pub fn find(text: &str) -> Vec<(&'static str, &'static str)> {
    let words: Vec<String> = text.split_whitespace().map(plain).collect();
    if words.is_empty() {
        return vec![];
    }
    let all = pages()
        .map(|p| (p, ""))
        .chain(SCHEMA.iter().map(|s| (s.page, s.label)))
        .chain(live::SEARCH.iter().flat_map(|(p, terms)| terms.iter().map(move |t| (*p, *t))));
    let fits = |text: &str| {
        let text = plain(text);
        words.iter().all(|w| text.contains(w.as_str()))
    };
    // Pages by name, then settings, then pages whose group fits
    let mut out: Vec<(usize, (&str, &str))> = all
        .filter_map(|(p, l)| match l {
            "" if fits(p) => Some((0, (p, l))),
            "" if fits(&format!("{p} {}", group_of(p))) => Some((2, (p, l))),
            _ if !l.is_empty() && fits(&format!("{l} {p}")) => Some((1, (p, l))),
            _ => None,
        })
        .collect();
    out.sort_by_key(|x| x.0);
    out.into_iter().map(|x| x.1).collect()
}

/// An app for the dock or the bar
pub fn app_link(app: &gio::AppInfo) -> settings::Link {
    let icon = app.icon().zip(gdk::Display::default()).and_then(|(icon, screen)| {
        gtk::IconTheme::for_display(&screen).lookup_by_gicon(&icon, 48, 1, gtk::TextDirection::None, gtk::IconLookupFlags::empty()).file()?.path()
    });
    settings::Link { name: app.display_name().into(), app: app.id().unwrap_or_default().into(), icon: icon.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default() }
}
/// The default browser and file manager, a terminal and the settings
pub fn usual_apps() -> Vec<settings::Link> {
    let all = gio::AppInfo::all();
    let named = |id: &str| all.iter().find(|a| a.id().is_some_and(|x| x == id)).cloned();
    let mut out: Vec<settings::Link> = vec![];
    let terminal = named(&crate::system::default_terminal()).or(named("kitty.desktop"));
    for app in [terminal, gio::AppInfo::default_for_type("inode/directory", false), gio::AppInfo::default_for_type("x-scheme-handler/https", false), named(&format!("{APP_ID}.desktop"))] {
        if let Some(app) = app.filter(|a| a.id().is_some() && !out.iter().any(|l| a.id().is_some_and(|x| x == l.app.as_str()))) {
            out.push(app_link(&app));
        }
    }
    out
}

impl App {
    fn new(app: &gtk::Application) -> Rc<App> {
        let data = settings::load();
        let me = Rc::new(App {
            ui: Shell::new(app, "Desktop Studio", GROUPS),
            saved: RefCell::new(data.clone()),
            data: RefCell::new(data),
            built: RefCell::default(),
            page: RefCell::default(),
            person: RefCell::default(),
            held: RefCell::default(),
        });
        me.ui.preview.set_label("Preview Rofi");
        let a = me.clone();
        me.ui.nav.on_page(move |page| a.show(page));
        let a = me.clone();
        me.ui.save.connect_clicked(move |_| a.save());
        let a = me.clone();
        me.ui.undo.connect_clicked(move |_| a.undo());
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
                *a2.data.borrow_mut() = a2.saved.borrow().clone();
                w.close();
            });
            glib::Propagation::Stop
        });
        // Another window or a shortcut may have changed something meanwhile
        let a = Rc::downgrade(&me);
        me.ui.window.connect_is_active_notify(move |w| {
            if let Some(a) = a.upgrade().filter(|a| w.is_active() && !a.dirty() && !a.page.borrow().is_empty()) {
                if settings::load() != *a.saved.borrow() {
                    a.reload("");
                }
            }
        });
        let a = Rc::downgrade(&me);
        follow_style(move || {
            if let Some(a) = a.upgrade().filter(|a| !a.page.borrow().is_empty()) {
                a.forget_pages();
                a.redraw();
            }
        });
        me.build_search();
        me
    }

    fn dirty(&self) -> bool {
        *self.data.borrow() != *self.saved.borrow()
    }
    pub fn refresh(&self) {
        let dirty = self.dirty();
        self.ui.save.set_sensitive(dirty);
        self.ui.undo.set_sensitive(settings::can_undo());
        self.ui.preview.set_visible(*self.page.borrow() == "Rofi");
        self.ui.status.set_text(if dirty { "Unsaved changes" } else { "" });
    }
    fn change(&self, edit: impl FnOnce(&mut Data)) {
        edit(&mut self.data.borrow_mut());
        self.refresh();
    }

    // ---------- pages, built when first opened ----------
    fn show(self: &Rc<Self>, page: &str) {
        *self.page.borrow_mut() = page.to_owned();
        let known = self.built.borrow().get(page).cloned();
        let area = known.unwrap_or_else(|| {
            let area = match page {
                "Colors" => self.colors_page(),
                "Shortcuts" => self.shortcuts_page(),
                "Bar modules" => self.modules_page(),
                _ => self.settings_page(page),
            };
            self.ui.stack.add_child(&area);
            self.built.borrow_mut().insert(page.to_owned(), area.clone());
            area
        });
        self.ui.stack.set_visible_child(&area);
        self.refresh();
    }
    fn forget_pages(&self) {
        for (_, area) in self.built.borrow_mut().drain() {
            self.ui.stack.remove(&area);
        }
    }
    /// Build the current page again, at the same scroll position.
    fn redraw(self: &Rc<Self>) {
        let page = self.page.borrow().clone();
        let old = self.built.borrow_mut().remove(&page);
        let place = old.as_ref().map(|a| a.vadjustment().value()).unwrap_or(0.0);
        self.ui.stack.set_transition_type(gtk::StackTransitionType::None);
        self.show(&page);
        if let Some(old) = old {
            self.ui.stack.remove(&old);
        }
        self.ui.stack.set_transition_type(gtk::StackTransitionType::Crossfade);
        let area = self.built.borrow().get(&page).cloned();
        glib::idle_add_local_once(move || {
            if let Some(area) = area {
                area.vadjustment().set_value(place);
            }
        });
    }
    fn redraw_soon(self: &Rc<Self>) {
        let me = self.clone();
        glib::idle_add_local_once(move || me.redraw());
    }

    // ---------- search ----------
    fn build_search(self: &Rc<Self>) {
        let field = gtk::SearchEntry::builder().placeholder_text("Search settings").search_delay(60).build();
        let results = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).build();
        results.add_css_class("nav");
        let scroll = gtk::ScrolledWindow::builder().child(&results).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).visible(false).build();
        let nav_area = self.ui.nav.list.ancestor(gtk::ScrolledWindow::static_type()).unwrap();
        self.ui.side.insert_child_after(&field, self.ui.side.first_child().as_ref());
        self.ui.side.append(&scroll);
        let hits: Rc<RefCell<Vec<(&str, &str)>>> = Rc::default();
        let (r, h) = (results.clone(), hits.clone());
        field.connect_search_changed(move |f| {
            let text = f.text();
            let searching = !text.trim().is_empty();
            nav_area.set_visible(!searching);
            scroll.set_visible(searching);
            r.remove_all();
            *h.borrow_mut() = find(&text);
            for (page, name) in h.borrow().iter() {
                let b = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
                b.append(&label(if name.is_empty() { page } else { name }, ""));
                let place = if name.is_empty() { group_of(page).to_owned() } else { format!("{} › {page}", group_of(page)) };
                if place != *page {
                    b.append(&label(&place, "hint"));
                }
                r.append(&b);
            }
            if searching && h.borrow().is_empty() {
                r.append(&gtk::ListBoxRow::builder().child(&label("Nothing found", "hint")).activatable(false).build());
            }
        });
        let (a, f) = (self.clone(), field.clone());
        let open = Rc::new(move |i: usize| {
            // Searched again, because the list lags a moment behind fast typing
            let hit = find(&f.text()).get(i).copied();
            if let Some((page, name)) = hit {
                f.set_text("");
                a.ui.go(page);
                let a = a.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || a.reveal(name));
            }
        });
        let o = open.clone();
        results.connect_row_activated(move |_, row| o(row.index() as usize));
        field.connect_activate(move |_| open(0));
        let f = field.clone();
        field.connect_stop_search(move |_| f.set_text(""));
        let keys = gtk::ShortcutController::new();
        keys.set_scope(gtk::ShortcutScope::Global);
        let action = gtk::CallbackAction::new(move |_, _| glib::Propagation::from(field.grab_focus()));
        keys.add_shortcut(gtk::Shortcut::new(gtk::ShortcutTrigger::parse_string("<Control>f"), Some(action)));
        self.ui.window.add_controller(keys);
    }
    /// Scroll to the row with this title.
    fn reveal(&self, title: &str) {
        fn seek(w: &gtk::Widget, title: &str) -> Option<gtk::Widget> {
            if w.downcast_ref::<gtk::Label>().is_some_and(|l| l.text() == title) {
                return Some(w.clone());
            }
            let mut child = w.first_child();
            while let Some(c) = child {
                if let Some(found) = seek(&c, title) {
                    return Some(found);
                }
                child = c.next_sibling();
            }
            None
        }
        let Some(area) = self.built.borrow().get(&*self.page.borrow()).cloned() else { return };
        if let Some(point) = seek(area.upcast_ref(), title).and_then(|l| l.compute_point(&area, &gtk::graphene::Point::new(0.0, 0.0))) {
            let v = area.vadjustment();
            v.set_value(v.value() + point.y() as f64 - 120.0);
        }
    }

    // ---------- plain settings ----------
    fn control(self: &Rc<Self>, s: &'static settings::Setting) -> gtk::Widget {
        let now = self.data.borrow().get(s.key).to_owned();
        let (me, key) = (self.clone(), s.key);
        let set = move |v: &str| me.change(|d| d.set(key, v));
        match s.kind {
            Kind::Bool => switch(now == "true", move |on| set(if on { "true" } else { "false" })).upcast(),
            Kind::Int(low, high) => spin(now.parse().unwrap_or(low), low, high, move |n| set(&n.to_string())).upcast(),
            Kind::Text if s.key.ends_with("_color") || s.key == "ring_idle" => self.color_or_theme(&now, set).upcast(),
            Kind::Text if s.key.starts_with("anim_") => {
                let field = entry(&now, "None", 220, set);
                let (me, f) = (self.clone(), field.clone());
                let pick = button("Choose…", move || {
                    let f = f.clone();
                    choose_file(&me.ui.window, "Choose a shader", "Shaders", &["frag", "glsl", "txt"], &home(), move |path| f.set_text(&path.to_string_lossy()));
                });
                beside(&[field.upcast_ref(), pick.upcast_ref()]).upcast()
            }
            Kind::Text => entry(&now, "", 300, set).upcast(),
            Kind::Font => font(&now, false, set).upcast(),
            Kind::Cursor => menu(&same(settings::cursor_themes()), &now, set).upcast(),
            Kind::Style => menu(&settings::styles(), &now, set).upcast(),
            Kind::Choice(all) => menu(&same(all.iter().copied()), &now, set).upcast(),
        }
    }
    fn settings_page(self: &Rc<Self>, name: &str) -> gtk::ScrolledWindow {
        let (area, column) = page(name, live::hint(name));
        live::section(self, name, &column);
        if name == "Displays" {
            self.monitors(&column);
        }
        let mut group = "";
        for s in SCHEMA.iter().filter(|s| s.page == name) {
            if s.group != group {
                if name == "Effects" && group == "Blur" {
                    self.blur_apps(&column);
                }
                column.append(&heading(s.group));
                group = s.group;
            }
            let changed = self.data.borrow().values.contains_key(s.key);
            let end: Option<(&str, Box<dyn Fn()>)> = changed.then(|| {
                let me = self.clone();
                let action: Box<dyn Fn()> = Box::new(move || {
                    me.change(|d| drop(d.values.remove(s.key)));
                    me.redraw_soon();
                });
                ("Reset", action)
            });
            column.append(&row_with(s.label, &self.control(s), Extra { hint: s.help, end, ..Default::default() }));
        }
        match name {
            "Workspaces" => self.spaces(&column),
            "Window rules" => self.rules(&column),
            "Panel rules" => self.panels(&column),
            "Startup" => self.variables(&column),
            _ => {}
        }
        if name == "Dock" {
            self.pinned(&column, true);
        }
        if name == "Startup" {
            self.startup(&column);
        }
        area
    }
    /// A color, or none for the theme's own
    fn color_or_theme(self: &Rc<Self>, now: &str, set: impl Fn(&str) + 'static) -> gtk::Box {
        let set = Rc::new(set);
        if now.is_empty() {
            let (me, s) = (self.clone(), set);
            let start = settings::active_palette().get("accent").cloned().unwrap_or("#cba6f7".into());
            return beside(&[label("From the theme", "hint").upcast_ref(), button("Choose", move || {
                s(&start);
                me.redraw_soon();
            }).upcast_ref()]);
        }
        beside(&[color(now, move |c| set(&c.to_lowercase())).upcast_ref()])
    }
    fn monitor_names(&self) -> Vec<(String, String)> {
        let mut all = vec![(String::new(), "Any monitor".to_owned())];
        all.extend(settings::monitors().into_iter().map(|m| (m.name.clone(), format!("{} {}", m.name, m.title))));
        all
    }
    fn spaces(self: &Rc<Self>, column: &gtk::Box) {
        column.append(&heading("Named workspaces"));
        column.append(&label("They are always there, also when empty, and window rules can send apps to them.", "hint"));
        let mut monitors = self.monitor_names();
        for (i, space) in self.data.borrow().spaces.iter().enumerate() {
            if !monitors.iter().any(|m| m.0 == space.monitor) {
                monitors.push((space.monitor.clone(), space.monitor.clone()));
            }
            let (a, b, c) = (self.clone(), self.clone(), self.clone());
            let name = entry(&space.name, "Name, such as chat", 200, move |t| a.change(|d| d.spaces[i].name = t.into()));
            let on = menu(&monitors, &space.monitor, move |v| b.change(|d| d.spaces[i].monitor = v.into()));
            let remove: Box<dyn Fn()> = Box::new(move || {
                c.change(|d| drop(d.spaces.remove(i)));
                c.redraw_soon();
            });
            column.append(&row_with(&format!("Workspace {}", i + 1), &beside(&[name.upcast_ref(), on.upcast_ref()]), Extra { end: Some(("Remove", remove)), ..Default::default() }));
        }
        let me = self.clone();
        column.append(&below(&[button("Add workspace", move || {
            me.change(|d| d.spaces.push(Default::default()));
            me.redraw_soon();
        }).upcast_ref()]));
    }
    fn variables(self: &Rc<Self>, column: &gtk::Box) {
        column.append(&heading("Environment variables"));
        column.append(&label("For apps started from the desktop, after a new login. An empty value removes the variable.", "hint"));
        for (i, (name, value)) in self.data.borrow().env.iter().enumerate() {
            let (a, b, c) = (self.clone(), self.clone(), self.clone());
            let k = entry(name, "NAME", 200, move |t| a.change(|d| d.env[i].0 = t.into()));
            let v = entry(value, "Value", 260, move |t| b.change(|d| d.env[i].1 = t.into()));
            let remove: Box<dyn Fn()> = Box::new(move || {
                c.change(|d| drop(d.env.remove(i)));
                c.redraw_soon();
            });
            column.append(&row_with(&(i + 1).to_string(), &beside(&[k.upcast_ref(), v.upcast_ref()]), Extra { end: Some(("Remove", remove)), ..Default::default() }));
        }
        let me = self.clone();
        column.append(&below(&[button("Add variable", move || {
            me.change(|d| d.env.push(Default::default()));
            me.redraw_soon();
        }).upcast_ref()]));
    }
    /// Apps that get see-through and blurred
    fn blur_apps(self: &Rc<Self>, column: &gtk::Box) {
        column.append(&heading("Blur for single apps"));
        column.append(&label("Blur only shows through a see-through window, so the whole window gets an opacity, including its text and pictures. Around 90 reads well.", "hint"));
        let chosen = self.data.borrow().blur_apps.clone();
        for (i, b) in chosen.iter().enumerate() {
            let (a, c, e) = (self.clone(), self.clone(), self.clone());
            let see = spin(b.opacity, 20, 100, move |n| a.change(|d| d.blur_apps[i].opacity = n));
            see.set_tooltip_text(Some("Opacity (%)"));
            let through: Vec<(String, String)> = [("wall", "Shows the wallpaper"), ("all", "Shows everything behind")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
            let all = menu(&through, if b.all { "all" } else { "wall" }, move |v| c.change(|d| d.blur_apps[i].all = v == "all"));
            let remove: Box<dyn Fn()> = Box::new(move || {
                e.change(|d| drop(d.blur_apps.remove(i)));
                e.redraw_soon();
            });
            let name = if b.name.is_empty() { &b.app } else { &b.name };
            column.append(&row_with(name, &beside(&[see.upcast_ref(), all.upcast_ref()]), Extra { hint: &b.app, end: Some(("Remove", remove)), ..Default::default() }));
        }
        // What is open now comes first: its ID is certain
        let mut apps = settings::open_windows();
        for a in &mut apps {
            a.1 = format!("{} (open)", a.0);
        }
        let mut more: Vec<(String, String)> = gio::AppInfo::all().iter().filter(|a| a.should_show()).filter_map(|a| {
            let class = a.downcast_ref::<gio::DesktopAppInfo>().and_then(|d| d.startup_wm_class()).map(String::from);
            Some((class.unwrap_or(a.id()?.trim_end_matches(".desktop").to_owned()), a.display_name().to_string()))
        }).collect();
        more.sort_by_key(|a| a.1.to_lowercase());
        apps.extend(more);
        let mut seen: Vec<String> = chosen.iter().map(|b| b.app.to_lowercase()).collect();
        apps.retain(|a| {
            let id = a.0.to_lowercase();
            !seen.contains(&id) && { seen.push(id); true }
        });
        apps.insert(0, (String::new(), "Add an app…".into()));
        let (me, names) = (self.clone(), apps.clone());
        let add = menu(&apps, "", move |v| if !v.is_empty() {
            let name = names.iter().find(|n| n.0 == v).map(|n| n.1.trim_end_matches(" (open)").to_owned()).unwrap_or_default();
            me.change(|d| d.blur_apps.push(crate::compositor::BlurApp { app: v.into(), name, ..Default::default() }));
            me.redraw_soon();
        });
        column.append(&below(&[add.upcast_ref()]));
    }
    fn panels(self: &Rc<Self>, column: &gtk::Box) {
        use crate::compositor::{Panel, HIDE, THROUGH, YES_NO};
        let pairs = |list: &[(&str, &str)]| list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
        let open = settings::open_panels();
        let panels = self.data.borrow().panels.clone();
        column.append(&label("For everything that isn't a window: bars, menus, notifications, docks and wallpapers. The bar and Rofi have easier settings under Bar and menus.", "hint"));
        for (i, r) in panels.iter().enumerate() {
            column.append(&heading(if r.name.is_empty() { "New panel rule" } else { &r.name }));
            let text = |title: &str, now: &str, hint: &str, set: fn(&mut Panel, String)| {
                let me = self.clone();
                column.append(&row(title, &entry(now, hint, 200, move |t| me.change(|d| set(&mut d.panels[i], t.to_owned()))), ""));
            };
            let pick = |title: &str, now: &str, list: Vec<(String, String)>, help: &str, set: fn(&mut Panel, String)| {
                let me = self.clone();
                column.append(&row(title, &menu(&list, now, move |v| me.change(|d| set(&mut d.panels[i], v.to_owned()))), help));
            };
            let me = self.clone();
            let name = entry(&r.name, "Name", 200, move |t| me.change(|d| d.panels[i].name = t.into()));
            let mut list = open.clone();
            list.insert(0, (String::new(), "Open panels…".into()));
            let me = self.clone();
            let choose = menu(&list, "", move |v| if !v.is_empty() {
                me.change(|d| d.panels[i].name = v.into());
                me.redraw_soon();
            });
            column.append(&row("Panel", &beside(&[name.upcast_ref(), choose.upcast_ref()]), "niri calls this the namespace."));
            text("Opacity (%)", &r.opacity, "As usual", |r, t| r.opacity = t);
            text("Corner radius", &r.radius, "As usual", |r, t| r.radius = t);
            pick("Blur behind it", &r.blur, pairs(YES_NO), "Only shows if it is see-through.", |r, t| r.blur = t);
            pick("Show through it", &r.through, pairs(THROUGH), "", |r, t| r.through = t);
            pick("Shadow", &r.shadow, pairs(YES_NO), "", |r, t| r.shadow = t);
            pick("Put it behind the workspaces", &r.backdrop, pairs(YES_NO), "For wallpapers: they then show in the overview.", |r, t| r.backdrop = t);
            pick("Sway gently", &r.sway, pairs(YES_NO), "For fun.", |r, t| r.sway = t);
            pick("Hide it", &r.hide, pairs(HIDE), "", |r, t| r.hide = t);
            let me = self.clone();
            column.append(&below(&[button("Remove this rule", move || {
                me.change(|d| drop(d.panels.remove(i)));
                me.redraw_soon();
            }).upcast_ref()]));
        }
        let me = self.clone();
        column.append(&below(&[button("Add panel rule", move || {
            me.change(|d| d.panels.push(Default::default()));
            me.redraw_soon();
        }).upcast_ref()]));
    }
    fn rules(self: &Rc<Self>, column: &gtk::Box) {
        use crate::compositor::{Rule, HIDE, ONLY, OPEN, PLACES, THROUGH, YES_NO};
        let pairs = |list: &[(&str, &str)]| list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
        let open: Vec<(String, String)> = settings::open_windows();
        let monitors = self.monitor_names();
        let rules = self.data.borrow().rules.clone();
        if rules.is_empty() {
            column.append(&label("No rules yet. Add one to open an app floating, on a certain workspace, see-through, or hidden from screen sharing.", ""));
        }
        for (i, r) in rules.iter().enumerate() {
            let name = open.iter().find(|w| w.0 == r.app).map(|w| w.1.clone()).unwrap_or(if r.app.is_empty() { r.title.clone() } else { r.app.clone() });
            let name = if name.is_empty() { format!("Rule {}", i + 1) } else { name };
            let count = [&r.open, &r.focus, &r.place, &r.workspace, &r.monitor, &r.width, &r.height, &r.min_width, &r.max_width, &r.min_height, &r.max_height, &r.opacity, &r.radius, &r.scroll, &r.blur, &r.shadow, &r.outline, &r.tabs, &r.vrr, &r.hide, &r.through, &r.grain, &r.color, &r.clip, &r.square, &r.sway].iter().filter(|t| !t.is_empty()).count();
            let inside = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).margin_top(8).build();
            let part = gtk::Expander::builder().label(match count { 0 => format!("{name}: nothing yet"), 1 => format!("{name}: 1 change"), n => format!("{name}: {n} changes") }).child(&inside).expanded(i + 1 == rules.len() && count == 0 || *self.held.borrow() == format!("rule{i}")).build();
            let me = self.clone();
            part.connect_expanded_notify(move |p| if p.is_expanded() { *me.held.borrow_mut() = format!("rule{i}") });
            let text = |title: &str, now: &str, hint: &str, help: &str, set: fn(&mut Rule, String)| {
                let me = self.clone();
                inside.append(&row(title, &entry(now, hint, 230, move |t| me.change(|d| set(&mut d.rules[i], t.to_owned()))), help));
            };
            let pick = |title: &str, now: &str, list: Vec<(String, String)>, help: &str, set: fn(&mut Rule, String)| {
                let me = self.clone();
                inside.append(&row(title, &menu(&list, now, move |v| me.change(|d| set(&mut d.rules[i], v.to_owned()))), help));
            };
            let me = self.clone();
            let id = entry(&r.app, "App ID", 230, move |t| me.change(|d| d.rules[i].app = t.into()));
            let mut windows = open.clone();
            windows.insert(0, (String::new(), "Open windows…".into()));
            let me = self.clone();
            let choose = menu(&windows, "", move |v| if !v.is_empty() {
                me.change(|d| d.rules[i].app = v.into());
                *me.held.borrow_mut() = format!("rule{i}");
                me.redraw_soon();
            });
            inside.append(&row("App", &beside(&[id.upcast_ref(), choose.upcast_ref()]), "Leave it empty to go by the title only."));
            text("Title contains", &r.title, "Any title", "", |r, t| r.title = t);
            text("But not if it contains", &r.not_title, "Nothing", "", |r, t| r.not_title = t);
            pick("When", &r.only, ONLY.iter().map(|o| (o.0.to_owned(), o.1.to_owned())).collect(), "Only for looks: opening happens before any of these.", |r, t| r.only = t);
            pick("Open it", &r.open, pairs(OPEN), "", |r, t| r.open = t);
            pick("Position when floating", &r.place, pairs(PLACES), "", |r, t| r.place = t);
            let mut spaces: Vec<(String, String)> = self.data.borrow().spaces.iter().filter(|s| !s.name.trim().is_empty()).map(|s| (s.name.clone(), s.name.clone())).collect();
            if !r.workspace.is_empty() && !spaces.iter().any(|s| s.0 == r.workspace) {
                spaces.push((r.workspace.clone(), format!("{} (missing)", r.workspace)));
            }
            spaces.insert(0, (String::new(), "As usual".into()));
            pick("On the workspace", &r.workspace, spaces, "Named ones only. Make them under Workspaces.", |r, t| r.workspace = t);
            let mut on = monitors.clone();
            if !on.iter().any(|m| m.0 == r.monitor) {
                on.push((r.monitor.clone(), r.monitor.clone()));
            }
            pick("On the monitor", &r.monitor, on, "", |r, t| r.monitor = t);
            pick("Give it the focus", &r.focus, pairs(YES_NO), "", |r, t| r.focus = t);
            text("Width (%)", &r.width, "As usual", "", |r, t| r.width = t);
            text("Height (%)", &r.height, "As usual", "", |r, t| r.height = t);
            text("Smallest width", &r.min_width, "Pixels", "", |r, t| r.min_width = t);
            text("Largest width", &r.max_width, "Pixels", "", |r, t| r.max_width = t);
            text("Smallest height", &r.min_height, "Pixels", "", |r, t| r.min_height = t);
            text("Largest height", &r.max_height, "Pixels", "", |r, t| r.max_height = t);
            text("Opacity (%)", &r.opacity, "As usual", "", |r, t| r.opacity = t);
            text("Corner radius", &r.radius, "As usual", "", |r, t| r.radius = t);
            pick("Blur behind it", &r.blur, pairs(YES_NO), "Only shows if the window is see-through.", |r, t| r.blur = t);
            pick("Show through it", &r.through, pairs(THROUGH), "", |r, t| r.through = t);
            text("Grain behind it (%)", &r.grain, "As usual", "", |r, t| r.grain = t);
            text("Color strength behind it (%)", &r.color, "As usual", "", |r, t| r.color = t);
            pick("Shadow", &r.shadow, pairs(YES_NO), "", |r, t| r.shadow = t);
            pick("Focus outline", &r.outline, pairs(YES_NO), "", |r, t| r.outline = t);
            pick("Start with tabs", &r.tabs, pairs(YES_NO), "", |r, t| r.tabs = t);
            text("Scroll speed (%)", &r.scroll, "As usual", "", |r, t| r.scroll = t);
            pick("Variable refresh rate", &r.vrr, pairs(YES_NO), "If the monitor allows it on demand.", |r, t| r.vrr = t);
            pick("Cut off at the corners", &r.clip, pairs(YES_NO), "Rounds windows that draw square corners.", |r, t| r.clip = t);
            pick("Tell it that it is tiled", &r.square, pairs(YES_NO), "Such windows leave out their own shadow and round corners.", |r, t| r.square = t);
            pick("Sway gently", &r.sway, pairs(YES_NO), "For fun.", |r, t| r.sway = t);
            pick("Hide it", &r.hide, pairs(HIDE), "Others then see a black window.", |r, t| r.hide = t);
            let me = self.clone();
            inside.append(&below(&[button("Remove this rule", move || {
                me.change(|d| drop(d.rules.remove(i)));
                me.held.borrow_mut().clear();
                me.redraw_soon();
            }).upcast_ref()]));
            column.append(&part);
        }
        let me = self.clone();
        column.append(&below(&[button("Add rule", move || {
            me.change(|d| d.rules.push(Default::default()));
            me.held.borrow_mut().clear();
            me.redraw_soon();
        }).upcast_ref()]));
    }
    fn startup(self: &Rc<Self>, column: &gtk::Box) {
        column.append(&heading("Start with the desktop"));
        for (i, command) in self.data.borrow().startup.iter().enumerate() {
            let me = self.clone();
            let field = entry(command, "Command, for example: discord --start-minimized", 420, move |t| me.change(|d| d.startup[i] = t.to_owned()));
            let me = self.clone();
            let remove: Box<dyn Fn()> = Box::new(move || {
                me.change(|d| drop(d.startup.remove(i)));
                me.redraw_soon();
            });
            column.append(&row_with(&format!("Command {}", i + 1), &field, Extra { end: Some(("Remove", remove)), ..Default::default() }));
        }
        let me = self.clone();
        let add = button("Add command", move || {
            me.change(|d| d.startup.push(String::new()));
            me.redraw_soon();
        });
        column.append(&below(&[add.upcast_ref()]));
    }

    // ---------- colors and wallpaper ----------
    fn colors_page(self: &Rc<Self>) -> gtk::ScrolledWindow {
        let (area, column) = page("Colors", "Themes and wallpapers apply right away to niri, Waybar, Rofi, notifications, kitty and the lock screen.");
        let me = self.clone();
        column.append(&row("Dark mode", &switch(!settings::light(), move |on| me.set_mode(on)), "Every theme has a dark and a light side. Mod+Shift+M switches."));
        column.append(&heading("Theme"));
        let (now, all) = (settings::current_palette(), settings::palettes());
        let themes = cards();
        for (slug, colors) in &all {
            let picture = if slug == scheme::SLUG { state_dir().join("niri-arch/wallpaper") } else { root().join(format!("wallpapers/{slug}.jpg")) };
            let picture = Some(picture).filter(|p| p.is_file());
            let dots: Vec<String> = ["base", "surface", "accent", "accent2", "red", "green", "blue"].iter().filter_map(|k| colors.get(*k).cloned()).collect();
            add_card(&themes, colors.get("name").unwrap_or(slug), slug, picture, &dots, *slug == now);
        }
        let me = self.clone();
        themes.connect_child_activated(move |_, c| me.pick_theme(&c.widget_name(), false));
        column.append(&themes);
        let me = self.clone();
        let follow = switch(now == scheme::SLUG, move |on| {
            // Off keeps the colors but stops them from changing
            if on { me.pick_theme(scheme::SLUG, true) } else { me.freeze_theme() }
        });
        column.append(&row("Colors from the wallpaper", &follow, "Makes a theme from the picture, and a new one whenever the picture changes."));

        column.append(&heading("Wallpaper"));
        let walls = cards();
        let wall = std::fs::canonicalize(state_dir().join("niri-arch/wallpaper")).ok();
        let mut found: Vec<PathBuf> = vec![];
        for folder in [home().join("Pictures/Wallpapers"), root().join("wallpapers")] {
            let mut inside: Vec<PathBuf> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).collect();
            inside.retain(|p| p.extension().is_some_and(|e| PICTURES.contains(&e.to_string_lossy().to_lowercase().as_str())));
            inside.sort();
            found.extend(inside);
        }
        for path in found.iter().take(80) {
            let name = path.file_stem().unwrap_or_default().to_string_lossy().replace(['-', '_'], " ");
            add_card(&walls, &name, &path.to_string_lossy(), Some(path.clone()), &[], wall.is_some() && std::fs::canonicalize(path).ok() == wall);
        }
        let me = self.clone();
        walls.connect_child_activated(move |_, c| me.tool(&["nr-wallpaper", "set", &c.widget_name()], |_| {}));
        column.append(&walls);
        let me = self.clone();
        let other = button("Choose another picture…", move || {
            let m = me.clone();
            choose_file(&me.ui.window, "Choose a wallpaper", "Pictures", PICTURES, &pictures_folder(), move |path| {
                m.clone().tool(&["nr-wallpaper", "set", &path.to_string_lossy()], move |_| m.redraw());
            });
        });
        column.append(&below(&[other.upcast_ref()]));
        let every = settings::setting("wall_every");
        let Kind::Choice(times) = every.kind else { unreachable!() };
        let me = self.clone();
        let time = menu(&same(times.iter().copied()), self.data.borrow().get(every.key), move |v| me.set_now(every.key, v));
        column.append(&row(every.label, &time, every.help));

        if let Some(colors) = all.get(&now) {
            column.append(&heading("Make your own theme"));
            let own = now.starts_with("my-");
            let name = entry(if own { colors.get("name").map(String::as_str).unwrap_or(&now) } else { "My theme" }, "", 240, |_| {});
            column.append(&row("Name", &name, "Starts from the current theme. Saving under a new name makes a copy. These are the dark colors; the light side is made from the two accents."));
            let values: Rc<RefCell<Vec<(String, String)>>> = Rc::default();
            let grid = gtk::Grid::builder().row_spacing(8).column_spacing(8).column_homogeneous(true).build();
            for (i, (key, title)) in COLOR_NAMES.iter().enumerate() {
                let value = colors.get(*key).cloned().unwrap_or("#000000".into());
                values.borrow_mut().push((key.to_string(), value.clone()));
                let v = values.clone();
                grid.attach(&row(title, &color(&value, move |c| v.borrow_mut()[i].1 = c.to_lowercase()), ""), i as i32 % 2, i as i32 / 2, 1, 1);
            }
            column.append(&grid);
            let me = self.clone();
            let save = button("Save and use this theme", move || match settings::save_palette(name.text().trim(), &values.borrow()) {
                Ok(slug) => me.pick_theme(&slug, true),
                Err(text) => problem(&me.ui.window, "The theme wasn't saved", &text),
            });
            column.append(&below(&[save.upcast_ref()]));
        }
        area
    }
    /// Keep today's wallpaper colors as an ordinary theme.
    fn freeze_theme(self: &Rc<Self>) {
        let all = settings::palettes();
        let colors: Vec<_> = COLOR_NAMES.iter().filter_map(|(k, _)| Some((k.to_string(), all.get(scheme::SLUG)?.get(*k)?.clone()))).collect();
        match settings::save_palette("My colors", &colors) {
            Ok(slug) => self.pick_theme(&slug, true),
            Err(text) => problem(&self.ui.window, "That didn't work", &text),
        }
    }
    /// For settings that apply right away. Unsaved changes elsewhere stay unsaved.
    fn set_now(self: &Rc<Self>, key: &'static str, value: &str) {
        let value = value.to_owned();
        self.data.borrow_mut().set(key, &value);
        self.saved.borrow_mut().set(key, &value);
        let me = self.clone();
        work(move || settings::set_one(key, &value), move |done| match done {
            Ok(()) => me.refresh(),
            Err(text) => problem(&me.ui.window, "That didn't work", &text),
        });
    }
    fn tool(self: &Rc<Self>, command: &[&str], then: impl FnOnce(&Rc<App>) + 'static) {
        self.ui.status.set_text("Working…");
        let mut command: Vec<String> = command.iter().map(|c| c.to_string()).collect();
        command[0] = root().join("bin").join(&command[0]).to_string_lossy().into_owned();
        let me = self.clone();
        work(
            move || run_with(&command, Run { seconds: 60, ..Run::default() }),
            move |done| {
                me.refresh();
                match done {
                    Ok(_) => then(&me),
                    Err(text) => problem(&me.ui.window, "That didn't work", &text),
                }
            },
        );
    }
    pub fn set_mode(self: &Rc<Self>, dark: bool) {
        self.tool(&["nr-theme", "mode", if dark { "dark" } else { "light" }], |me| {
            load_style();
            me.forget_pages();
            me.redraw();
        });
    }
    fn pick_theme(self: &Rc<Self>, slug: &str, keep_wallpaper: bool) {
        let mut command = vec!["nr-theme", "set", slug];
        if keep_wallpaper {
            command.push("--keep-wallpaper");
        }
        self.tool(&command, |me| {
            load_style();
            me.redraw();
        });
    }

    // ---------- monitors ----------
    fn screen(&self, name: &str, edit: impl FnOnce(&mut Screen)) {
        self.change(|d| {
            let screen = d.outputs.entry(name.to_owned()).or_default();
            edit(screen);
            if *screen == Screen::default() {
                d.outputs.remove(name);
            }
        });
    }
    fn monitors(self: &Rc<Self>, column: &gtk::Box) {
        let all = settings::monitors();
        if all.is_empty() {
            column.append(&label("Monitors show here while you're logged in to niri.", ""));
        }
        let count = all.len();
        for m in all {
            let mine = self.data.borrow().outputs.get(&m.name).cloned().unwrap_or_default();
            column.append(&heading(&format!("{}  {}", m.name, m.title)));
            let auto = |list: Vec<(String, String)>| [vec![(String::new(), "Automatic".to_owned())], list].concat();
            let (me, n) = (self.clone(), m.name.clone());
            column.append(&row("Resolution and refresh rate", &menu(&auto(same(m.modes.clone())), &mine.mode, move |v| me.screen(&n, |s| s.mode = v.into())), ""));
            let (me, n) = (self.clone(), m.name.clone());
            let mut scales = auto(same(["1", "1.1", "1.15", "1.2", "1.25", "1.333", "1.4", "1.5", "1.6", "1.75", "2", "2.25", "2.5", "3", "4"]));
            if !scales.iter().any(|x| x.0 == mine.scale) {
                scales.push((mine.scale.clone(), mine.scale.clone()));
            }
            column.append(&row("Scale", &menu(&scales, &mine.scale, move |v| me.screen(&n, |s| s.scale = v.into())), "Larger numbers make everything bigger."));
            let (me, n) = (self.clone(), m.name.clone());
            let turns: Vec<(String, String)> = [("", "Normal"), ("90", "90°"), ("180", "180°"), ("270", "270°"), ("flipped", "Mirrored"), ("flipped-90", "Mirrored, 90°"), ("flipped-180", "Mirrored, 180°"), ("flipped-270", "Mirrored, 270°")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
            column.append(&row("Rotation", &menu(&turns, &mine.transform, move |v| me.screen(&n, |s| s.transform = v.into())), ""));
            let (me, n) = (self.clone(), m.name.clone());
            let text = mine.position.map(|(x, y)| format!("{x}, {y}")).unwrap_or_default();
            let hint = m.now.map(|x| format!("Automatic (now {}, {})", x.0, x.1)).unwrap_or("Automatic".into());
            let place = entry(&text, &hint, 230, move |t| {
                let numbers: Vec<Result<i32, _>> = t.split([',', ' ']).filter(|p| !p.is_empty()).map(str::parse).collect();
                match numbers[..] {
                    [] => me.screen(&n, |s| s.position = None),
                    [Ok(x), Ok(y)] => me.screen(&n, |s| s.position = Some((x, y))),
                    _ => {}
                }
            });
            column.append(&row("Position", &place, "The top left corner as x, y. For example 1920, 0 puts it right of a 1920-pixel-wide monitor."));
            if m.vrr {
                let (me, n) = (self.clone(), m.name.clone());
                column.append(&row("Variable refresh rate", &switch(mine.vrr, move |on| me.screen(&n, |s| s.vrr = on)), "Turns on for windows that ask for it through a window rule."));
                let (me, n) = (self.clone(), m.name.clone());
                column.append(&row("Keep it on for everything", &switch(mine.vrr_always, move |on| me.screen(&n, |s| s.vrr_always = on)), "Some monitors flicker with this."));
            }
            let (me, n) = (self.clone(), m.name.clone());
            column.append(&row("Focus it after login", &switch(mine.focus, move |on| me.screen(&n, |s| s.focus = on)), ""));
            let more = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).margin_top(8).build();
            let part = gtk::Expander::builder().label("More for this monitor").child(&more).build();
            let text = |title: &str, now: &str, hint: &str, help: &str, set: fn(&mut Screen, String)| {
                let (me, n) = (self.clone(), m.name.clone());
                more.append(&row(title, &entry(now, hint, 260, move |t| me.screen(&n, |s| set(s, t.to_owned()))), help));
            };
            let pick = |title: &str, now: &str, list: &[(&str, &str)], set: fn(&mut Screen, String)| {
                let (me, n) = (self.clone(), m.name.clone());
                let list: Vec<(String, String)> = list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
                more.append(&row(title, &menu(&list, now, move |v| me.screen(&n, |s| set(s, v.to_owned()))), ""));
            };
            text("Gap between windows here", &mine.gaps, "Like the others", "", |s, t| s.gaps = t);
            pick("Width of new windows here", &mine.width, &[("", "Like the others"), ("one third", "one third"), ("half", "half"), ("two thirds", "two thirds"), ("full", "full")], |s, t| s.width = t);
            pick("Center the focused column here", &mine.center, &[("", "Like the others"), ("never", "never"), ("when it doesn't fit", "when it doesn't fit"), ("always", "always")], |s, t| s.center = t);
            pick("Overview from a corner here", &mine.corners, &[("", "Like the others"), ("off", "off"), ("top-left", "top left"), ("top-right", "top right"), ("bottom-left", "bottom left"), ("bottom-right", "bottom right")], |s, t| s.corners = t);
            text("Color behind the workspaces here", &mine.backdrop, "#1e1e2e", "Only shows without a wallpaper in the overview.", |s, t| s.backdrop = t);
            text("Resolution the monitor doesn't list", &mine.custom, "1920x1080@75", "Can fail, or in rare cases harm an old monitor. It goes back after 15 seconds unless you keep it.", |s, t| s.custom = t);
            text("Modeline", &mine.modeline, "From cvt or gtf", "For experts. Wins over everything above. The same warning applies.", |s, t| s.modeline = t);
            column.append(&part);
            if count > 1 {
                let (me, n) = (self.clone(), m.name.clone());
                column.append(&row("Turn this monitor off", &switch(mine.off, move |on| me.screen(&n, |s| s.off = on)), "Goes back by itself after 15 seconds unless you keep it."));
            }
        }
    }

    // ---------- shortcuts ----------
    fn shortcuts_page(self: &Rc<Self>) -> gtk::ScrolledWindow {
        let (area, column) = page("Shortcuts", "Your shortcuts replace built-in ones that use the same keys. Mod is the Super (Windows) key.");
        column.append(&heading("Your shortcuts"));
        for (i, (keys, command)) in self.data.borrow().binds.iter().enumerate() {
            let me = self.clone();
            let k = entry(keys, "Mod+G", 170, move |t| me.change(|d| d.binds[i].0 = t.into()));
            let me = self.clone();
            let c = entry(command, "Command, for example: gimp", 320, move |t| me.change(|d| d.binds[i].1 = t.into()));
            let me = self.clone();
            let remove: Box<dyn Fn()> = Box::new(move || {
                me.change(|d| drop(d.binds.remove(i)));
                me.redraw_soon();
            });
            column.append(&row_with(&(i + 1).to_string(), &beside(&[k.upcast_ref(), c.upcast_ref()]), Extra { end: Some(("Remove", remove)), ..Default::default() }));
        }
        let me = self.clone();
        let add = button("Add shortcut", move || {
            me.change(|d| d.binds.push(Default::default()));
            me.redraw_soon();
        });
        let mut actions = settings::niri_actions();
        actions.insert(0, (String::new(), "Add an action of niri…".into()));
        let me = self.clone();
        let action = menu(&actions, "", move |a| if !a.is_empty() {
            me.change(|d| d.binds.push((String::new(), format!("niri msg action {a}"))));
            me.redraw_soon();
        });
        column.append(&below(&[add.upcast_ref(), action.upcast_ref()]));

        column.append(&heading("Built-in shortcuts"));
        let search = gtk::SearchEntry::builder().placeholder_text("Search shortcuts").build();
        column.append(&search);
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).build();
        list.add_css_class("plain");
        let binds = Rc::new(settings::shipped_binds());
        for (name, keys) in binds.iter() {
            let line = gtk::Box::builder().build();
            let name = label(name, "");
            name.set_hexpand(true);
            line.append(&name);
            line.append(&value(keys, "hint"));
            list.append(&gtk::ListBoxRow::builder().child(&line).activatable(false).build());
        }
        let s = search.clone();
        list.set_filter_func(move |r| {
            let want = s.text().to_lowercase();
            binds.get(r.index() as usize).is_none_or(|(n, k)| n.to_lowercase().contains(&want) || k.to_lowercase().contains(&want))
        });
        let l = list.clone();
        search.connect_search_changed(move |_| l.invalidate_filter());
        column.append(&list);
        area
    }

    // ---------- bar modules ----------
    fn move_module(self: &Rc<Self>, module: &str, to: Option<(&str, usize)>) {
        *self.held.borrow_mut() = module.to_owned();
        self.change(|d| {
            let mut target = to;
            for (area, _, _) in AREAS {
                let mut list = d.area(area);
                if let Some(at) = list.iter().position(|m| m == module) {
                    list.remove(at);
                    if let Some((a, i)) = target {
                        if a == *area && at < i {
                            target = Some((a, i - 1));
                        }
                    }
                    d.set_area(area, list);
                }
            }
            if let Some((area, i)) = target {
                let mut list = d.area(area);
                list.insert(i.min(list.len()), module.to_owned());
                d.set_area(area, list);
            }
        });
        self.redraw_soon();
    }
    fn accepts(area: &str, module: &str) -> bool {
        MODULES.iter().any(|m| m.0 == module) && !(area.starts_with("group/") && module.starts_with("group/"))
    }
    fn drop_target(self: &Rc<Self>, on: &impl IsA<gtk::Widget>, area: &'static str, place: usize) {
        let target = gtk::DropTarget::new(glib::Type::STRING, gdk::DragAction::MOVE);
        let me = self.clone();
        target.connect_drop(move |_, value, _, _| match value.get::<String>() {
            Ok(module) if App::accepts(area, &module) => {
                me.move_module(&module, Some((area, place)));
                true
            }
            _ => false,
        });
        let w = on.clone().upcast::<gtk::Widget>();
        target.connect_enter(move |_, _, _| {
            w.add_css_class("drop");
            gdk::DragAction::MOVE
        });
        let w = on.clone().upcast::<gtk::Widget>();
        target.connect_leave(move |_| w.remove_css_class("drop"));
        on.add_controller(target);
    }
    /// The pinned apps of the dock or of the bar
    fn pinned(self: &Rc<Self>, column: &gtk::Box, dock: bool) {
        fn list(d: &mut Data, dock: bool) -> &mut Vec<settings::Link> {
            if dock { d.dock.get_or_insert_with(usual_apps) } else { &mut d.links }
        }
        column.append(&heading("Pinned apps"));
        let links = list(&mut self.data.borrow().clone(), dock).clone();
        for (i, link) in links.iter().enumerate() {
            let (a, c) = (self.clone(), self.clone());
            let up = flat("Move left", move || {
                a.change(|d| list(d, dock).swap(i, i - 1));
                a.redraw_soon();
            });
            up.set_sensitive(i > 0);
            let remove = flat("Remove", move || {
                c.change(|d| drop(list(d, dock).remove(i)));
                c.redraw_soon();
            });
            let picture = gtk::Image::builder().pixel_size(24).build();
            match gio::AppInfo::all().iter().find(|a| a.id().is_some_and(|x| x == link.app.as_str())).and_then(|a| a.icon()) {
                Some(icon) => picture.set_from_gicon(&icon),
                None => picture.set_from_file(Some(&link.icon)),
            }
            column.append(&row(&link.name, &beside(&[picture.upcast_ref(), up.upcast_ref(), remove.upcast_ref()]), ""));
        }
        let mut apps: Vec<(String, String)> = gio::AppInfo::all().iter().filter(|a| a.should_show()).filter_map(|a| Some((a.id()?.to_string(), a.display_name().to_string()))).collect();
        apps.retain(|a| !links.iter().any(|l| l.app == a.0));
        apps.sort_by_key(|a| a.1.to_lowercase());
        apps.insert(0, (String::new(), "Pin an app…".into()));
        let me = self.clone();
        let add = menu(&apps, "", move |id| {
            let Some(app) = gio::AppInfo::all().into_iter().find(|a| a.id().is_some_and(|x| x == id)) else { return };
            let link = app_link(&app);
            me.change(|d| {
                list(d, dock).push(link);
                if !dock && !d.shows("group/links") {
                    let mut left = d.area("modules-left");
                    left.insert(1.min(left.len()), "group/links".into());
                    d.set_area("modules-left", left);
                }
            });
            me.redraw_soon();
        });
        add.set_halign(gtk::Align::Start);
        column.append(&add);
    }
    fn modules_page(self: &Rc<Self>) -> gtk::ScrolledWindow {
        let (area, column) = page(
            "Bar modules",
            "Drag modules to move them. With the keyboard, Alt+Up and Alt+Down reorder and Delete removes. The groups are the rounded blocks; place them like any other module.",
        );
        column.append(&heading("Layout"));
        let line = below(&[]);
        for layout in settings::LAYOUTS {
            let me = self.clone();
            line.append(&button(layout.0, move || {
                me.change(|d| d.use_layout(layout));
                me.redraw_soon();
            }));
        }
        column.append(&line);
        self.pinned(&column, false);
        column.append(&heading("Modules"));
        let grid = gtk::Grid::builder().row_spacing(12).column_spacing(12).column_homogeneous(true).build();
        for (n, (key, title, _)) in AREAS.iter().enumerate() {
            let outer = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).build();
            outer.add_css_class("area");
            let head = gtk::Box::builder().build();
            let name = label(title, "");
            name.set_hexpand(true);
            head.append(&name);
            let free: Vec<_> = MODULES.iter().filter(|m| !self.data.borrow().shows(m.0) && App::accepts(key, m.0)).collect();
            let list = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).build();
            let pop = gtk::Popover::new();
            for m in &free {
                let (me, id, p) = (self.clone(), m.0, pop.clone());
                list.append(&flat(m.1, move || {
                    p.popdown();
                    me.move_module(id, Some((key, usize::MAX)));
                }));
            }
            if free.is_empty() {
                list.append(&label("Everything is already on the bar", "hint"));
            }
            pop.set_child(Some(&list));
            let add = gtk::MenuButton::builder().label("Add").popover(&pop).build();
            add.add_css_class("flat");
            add.update_property(&[gtk::accessible::Property::Label(&format!("Add to {title}"))]);
            head.append(&add);
            outer.append(&head);
            let well = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).height_request(if n < 3 { 330 } else { 280 }).build();
            well.add_css_class("well");
            let modules = self.data.borrow().area(key);
            let count = modules.len();
            for (i, module) in modules.into_iter().enumerate() {
                let item = gtk::Box::builder().focusable(true).build();
                item.add_css_class("module");
                item.update_property(&[gtk::accessible::Property::Label(settings::module_name(&module))]);
                let text = gtk::Label::builder().label(settings::module_name(&module)).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).build();
                item.append(&text);
                let (me, m) = (self.clone(), module.clone());
                let remove = flat("×", move || me.move_module(&m, None));
                remove.update_property(&[gtk::accessible::Property::Label(&format!("Remove {}", settings::module_name(&module)))]);
                item.append(&remove);
                let drag = gtk::DragSource::builder().actions(gdk::DragAction::MOVE).content(&gdk::ContentProvider::for_value(&module.to_value())).build();
                let w = item.clone();
                drag.connect_drag_begin(move |d, _| d.set_icon(Some(&gtk::WidgetPaintable::new(Some(&w))), 20, 14));
                item.add_controller(drag);
                let click = gtk::GestureClick::new();
                let w = item.clone();
                click.connect_released(move |_, _, _, _| { w.grab_focus(); });
                item.add_controller(click);
                if *self.held.borrow() == module {
                    let w = item.clone();
                    glib::idle_add_local_once(move || { w.grab_focus(); });
                }
                self.drop_target(&item, key, i);
                let keys = gtk::EventControllerKey::new();
                let me = self.clone();
                keys.connect_key_pressed(move |_, k, _, mods| {
                    let alt = mods.contains(gdk::ModifierType::ALT_MASK);
                    match k {
                        gdk::Key::Delete | gdk::Key::BackSpace => me.move_module(&module, None),
                        gdk::Key::Up if alt && i > 0 => me.move_module(&module, Some((key, i - 1))),
                        gdk::Key::Down if alt && i + 1 < count => me.move_module(&module, Some((key, i + 2))),
                        _ => return glib::Propagation::Proceed,
                    }
                    glib::Propagation::Stop
                });
                item.add_controller(keys);
                well.append(&item);
            }
            // The rest of the list takes modules too, at its end
            let rest = gtk::Box::builder().vexpand(true).build();
            self.drop_target(&rest, key, usize::MAX);
            well.append(&rest);
            outer.append(&well);
            grid.attach(&outer, n as i32 % 3, n as i32 / 3, 1, 1);
        }
        column.append(&grid);
        self.held.borrow_mut().clear();
        let me = self.clone();
        let reset = button("Reset all modules", move || {
            me.change(|d| d.bar.clear());
            me.redraw_soon();
        });
        column.append(&below(&[reset.upcast_ref()]));
        area
    }

    // ---------- save, undo and preview ----------
    fn reload(self: &Rc<Self>, status: &str) {
        let data = settings::load();
        *self.saved.borrow_mut() = data.clone();
        *self.data.borrow_mut() = data;
        let page = self.page.borrow().clone();
        let place = self.built.borrow().get(&page).map(|a| a.vadjustment().value()).unwrap_or(0.0);
        self.forget_pages();
        self.show(&page);
        self.ui.status.set_text(status);
        let area = self.built.borrow().get(&page).cloned();
        glib::idle_add_local_once(move || {
            if let Some(a) = area {
                a.vadjustment().set_value(place);
            }
        });
    }
    fn save(self: &Rc<Self>) {
        if !self.dirty() {
            return;
        }
        let mut data = self.data.borrow().clone();
        data.startup.retain(|c| !c.trim().is_empty());
        data.panels.retain(|r| *r != Default::default());
        data.rules.retain(|r| *r != Default::default());
        data.spaces.retain(|s| !s.name.trim().is_empty());
        data.env.retain(|e| !e.0.trim().is_empty());
        data.binds.retain(|b| !(b.0.trim().is_empty() && b.1.trim().is_empty()));
        let screens = data.outputs != self.saved.borrow().outputs;
        self.ui.save.set_sensitive(false);
        self.ui.status.set_text("Saving…");
        let me = self.clone();
        work(
            move || settings::apply(&data, true),
            move |done| match done {
                Ok(()) => {
                    me.reload("Saved");
                    if screens {
                        me.confirm_screens();
                    }
                }
                Err(text) => {
                    me.refresh();
                    problem(&me.ui.window, "Not saved", &text);
                }
            },
        );
    }
    fn undo(self: &Rc<Self>) {
        let me = self.clone();
        let go = move || {
            let m = me.clone();
            work(settings::undo, move |done| match done {
                Ok(()) => m.reload("The last save was undone"),
                Err(text) => problem(&m.ui.window, "Nothing was undone", &text),
            });
        };
        if self.dirty() {
            sure(&self.ui.window, "Undo the last save? Your unsaved changes will be lost too.", "Undo", go);
        } else {
            go();
        }
    }
    /// Goes back by itself, in case the screen turned black.
    fn confirm_screens(self: &Rc<Self>) {
        let w = gtk::Window::builder().transient_for(&self.ui.window).modal(true).title("Monitors").default_width(380).resizable(false).build();
        w.add_css_class("root");
        let b = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(14).margin_top(22).margin_bottom(22).margin_start(22).margin_end(22).build();
        b.append(&heading("Keep these monitor settings?"));
        let text = label("Going back in 15 seconds.", "");
        b.append(&text);
        let kept = Rc::new(std::cell::Cell::new(false));
        let (k, w1, w2) = (kept.clone(), w.clone(), w.clone());
        let keep = button("Keep", move || {
            k.set(true);
            w1.close();
        });
        let back = button("Go back", move || w2.close());
        back.add_css_class("primary");
        let line = beside(&[keep.upcast_ref(), back.upcast_ref()]);
        line.set_halign(gtk::Align::End);
        b.append(&line);
        w.set_child(Some(&b));
        let (me, k) = (self.clone(), kept.clone());
        let over = Rc::new(std::cell::Cell::new(false));
        let o = over.clone();
        w.connect_close_request(move |_| {
            o.set(true);
            if !k.get() {
                me.undo();
            }
            glib::Propagation::Proceed
        });
        let (weak, left) = (w.downgrade(), std::cell::Cell::new(15));
        glib::timeout_add_seconds_local(1, move || {
            left.set(left.get() - 1);
            match weak.upgrade() {
                Some(w) if !over.get() => {
                    text.set_text(&format!("Going back in {} seconds.", left.get()));
                    if left.get() <= 0 {
                        w.close();
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
                }
                _ => glib::ControlFlow::Break,
            }
        });
        w.present();
        back.grab_focus();
    }
    /// Run Rofi on a temporary copy of its config.
    fn preview(&self) -> Res<()> {
        if !have("rofi") {
            return Err("rofi is not installed.".into());
        }
        let data = self.data.borrow().clone();
        let (text, alpha) = (settings::rofi(&data)?, settings::rofi_alpha(&data)?);
        let temp = settings::TempFolder::new()?;
        let folder = temp.0.join("rofi");
        let problem = |e: std::io::Error| e.to_string();
        settings::copy_folder(&crate::system::config_dir().join("rofi"), &folder).map_err(problem)?;
        std::fs::write(folder.join("studio.rasi"), text).map_err(problem)?;
        let colors = std::fs::read_to_string(folder.join("colors.rasi")).map_err(problem)?;
        let alpha_code = regex_lite::Regex::new(r"(bg:\s+#[0-9a-fA-F]{6})[0-9a-fA-F]{2};").unwrap();
        std::fs::write(folder.join("colors.rasi"), alpha_code.replace(&colors, format!("${{1}}{alpha};")).as_bytes()).map_err(problem)?;
        let script = r#"rofi -show drun -config "$1/rofi/config.rasi" -theme "$1/rofi/launcher.rasi"; rm -rf -- "$1""#;
        start(&["sh", "-c", script, "sh", &temp.0.to_string_lossy()])?;
        std::mem::forget(temp); // the shell deletes it when Rofi closes
        Ok(())
    }
}

pub fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let quick = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--apply"] => Some(settings::apply(&settings::load(), false)),
        ["--undo"] => Some(settings::undo()),
        ["--set", change] => Some(change.split_once('=').ok_or("Write it like bar_style=islands.".to_owned()).and_then(|(k, v)| settings::set_one(k, v))),
        ["--light-side", slug] => Some(scheme::make_light(slug)),
        ["--colors-from", picture] => Some(scheme::from_picture(std::path::Path::new(picture))),
        ["--styles"] => {
            let now = settings::load().get("bar_style").to_owned();
            settings::styles().iter().for_each(|(slug, name)| println!("{slug}\t{name}\t{}", if *slug == now { "now" } else { "" }));
            return glib::ExitCode::SUCCESS;
        }
        ["--volume", step] => Some(step.parse().map_err(|_| "Write a step such as +5 or -5.".into()).and_then(crate::system::step_volume)),
        [] | ["--page", _] => None,
        ["--version"] => {
            println!("desktop-studio {}", env!("CARGO_PKG_VERSION"));
            return glib::ExitCode::SUCCESS;
        }
        _ => {
            println!(
                "Desktop Studio: all settings of the desktop in one window.\n\n  desktop-studio                open the window\n  desktop-studio --page Sound   open it on one page\n  desktop-studio --apply        write the override files again from studio.json\n  desktop-studio --undo         revert the last save\n  desktop-studio --set KEY=VALUE   change one setting, for example bar_style=islands\n  desktop-studio --styles       list the bar styles\n  desktop-studio --volume +5    louder, keeping the balance\n\nPages: {}",
                pages().collect::<Vec<_>>().join(", ")
            );
            return if args == ["--help"] { glib::ExitCode::SUCCESS } else { glib::ExitCode::FAILURE };
        }
    };
    if let Some(done) = quick {
        return match done {
            Ok(()) => glib::ExitCode::SUCCESS,
            Err(text) => {
                eprintln!("{text}");
                glib::ExitCode::FAILURE
            }
        };
    }
    // A second start only tells the first which page to show.
    let app = gtk::Application::builder().application_id(APP_ID).flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE).build();
    let window: Rc<RefCell<Option<Rc<App>>>> = Rc::default();
    app.connect_startup(|_| load_style());
    app.connect_command_line(move |app, line| {
        let args = line.arguments();
        let page = args.iter().skip_while(|a| *a != "--page").nth(1).map(|p| p.to_string_lossy().into_owned());
        let page = page.filter(|p| pages().any(|x| x == p));
        let mut slot = window.borrow_mut();
        let known = slot.as_ref().filter(|w| w.ui.window.application().is_some()).cloned();
        let first = known.is_none();
        let me = known.unwrap_or_else(|| App::new(app));
        *slot = Some(me.clone());
        drop(slot);
        match page {
            Some(page) => me.ui.go(&page),
            None if first => me.ui.go("Network"),
            None => {}
        }
        me.ui.window.present();
        if !first {
            std::thread::spawn(|| settings::focus_window(APP_ID));
        }
        glib::ExitCode::SUCCESS
    });
    app.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search() {
        assert_eq!(find("wifi")[0], ("Network", "Wi-Fi"));
        assert!(find("dark").contains(&("Fonts and icons", "Dark mode")));
        assert_eq!(find("sound")[0], ("Sound", ""));
        assert!(find("bar opac").contains(&("Waybar", "Bar opacity (%)")));
        assert!(find("zzz").is_empty() && find(" ").is_empty());
    }

    #[test]
    fn everything_has_a_page() {
        for s in SCHEMA {
            assert!(pages().any(|p| p == s.page), "{}", s.page);
        }
        for (page, _) in live::SEARCH {
            assert!(pages().any(|p| p == *page), "{page}");
        }
        let mut all: Vec<_> = pages().collect();
        all.sort();
        all.dedup();
        assert_eq!((all.len(), pages().count()), (38, 38));
        // Two settings with one name would be confusing in search results
        let mut names: Vec<_> = SCHEMA.iter().map(|s| (s.page, s.label)).collect();
        names.sort();
        let count = names.len();
        names.dedup();
        assert_eq!(names.len(), count);
    }
}
