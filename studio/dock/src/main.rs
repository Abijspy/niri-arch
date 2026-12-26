//! The dock: pinned and open apps at an edge of every monitor.
mod niri;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use niri::{State, Window};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;
use studio::desktop::{app_link, usual_apps};
use studio::settings::{self, Data, Link};
use studio::system::{root, start, state_dir};
use studio::ui::{add_style, clear, flat, load_style};

const APP_ID: &str = "io.github.abijspy.DesktopDock";
/// Distance from the edge of the screen
const GAP: i32 = 8;
/// What stays on the screen of a hidden dock, to feel the pointer
const STRIP: i32 = 2;

/// One icon on the dock
#[derive(Clone)]
struct Item {
    name: String,
    icon: gio::Icon,
    /// Desktop file
    app: String,
    pinned: bool,
    windows: Vec<Window>,
}
impl Item {
    /// What can be seen of it
    fn look(&self) -> (String, bool, usize, bool) {
        (self.app.clone() + &self.name, self.pinned, self.windows.len(), self.windows.iter().any(|w| w.focused))
    }
}

/// Which of the desktop files (id, window class) belongs to a window?
fn app_of(window: &str, apps: &[(String, String)]) -> Option<usize> {
    let want = window.to_lowercase();
    if want.is_empty() {
        return None;
    }
    let base = |id: &str| id.strip_suffix(".desktop").unwrap_or(id).to_lowercase();
    let last = |id: &str| id.rsplit('.').next().unwrap_or(id).to_owned();
    apps.iter().position(|a| base(&a.0) == want)
        .or_else(|| apps.iter().position(|a| a.1.to_lowercase() == want))
        // org.gnome.Nautilus is also known as nautilus, and the other way round
        .or_else(|| apps.iter().position(|a| last(&base(&a.0)) == last(&want)))
}

struct Bar {
    window: gtk::ApplicationWindow,
    line: gtk::Box,
    monitor: String,
    /// Length of the screen edge
    room: i32,
    hover: Cell<bool>,
    out: Cell<bool>,
    /// Counts slides, so a new one ends the one before
    turn: Cell<u32>,
}
struct Dock {
    app: gtk::Application,
    settings: RefCell<Data>,
    state: RefCell<State>,
    bars: RefCell<Vec<Rc<Bar>>>,
    looks: RefCell<Vec<(String, bool, usize, bool)>>,
    /// An open menu: nothing may be redrawn or hidden under it
    menu: Cell<bool>,
    waiting: Cell<bool>,
}
type D = Rc<Dock>;
thread_local!(static DOCK: RefCell<Option<D>> = const { RefCell::new(None) });

impl Dock {
    fn get(&self, key: &str) -> String {
        self.settings.borrow().get(key).to_owned()
    }
    fn size(&self) -> i32 {
        self.get("dock_size").parse().unwrap_or(40)
    }
    fn edge(&self) -> Edge {
        match self.get("dock_edge").as_str() { "left" => Edge::Left, "right" => Edge::Right, _ => Edge::Bottom }
    }
    fn pins(&self) -> Vec<Link> {
        self.settings.borrow().dock.clone().unwrap_or_else(usual_apps)
    }

    fn items(&self) -> Vec<Item> {
        let all = gio::AppInfo::all();
        let class = |a: &gio::AppInfo| a.downcast_ref::<gio::DesktopAppInfo>().and_then(|d| d.startup_wm_class()).map(String::from).unwrap_or_default();
        let names: Vec<(String, String)> = all.iter().map(|a| (a.id().unwrap_or_default().into(), class(a))).collect();
        let unknown = || gio::ThemedIcon::new("application-x-executable").upcast::<gio::Icon>();
        let mut out: Vec<Item> = self.pins().into_iter().filter_map(|l| {
            let app = all.iter().find(|a| a.id().is_some_and(|x| x == l.app.as_str()))?; // skip what was uninstalled
            Some(Item { name: app.display_name().into(), icon: app.icon().unwrap_or_else(unknown), app: l.app, pinned: true, windows: vec![] })
        }).collect();
        for w in &self.state.borrow().windows {
            // The dock's friends that aren't apps
            if w.app.ends_with(".DesktopPanel") || w.app.ends_with(".DesktopPanel.Ring") {
                continue;
            }
            let app = app_of(&w.app, &names).map(|i| &all[i]);
            let id = app.and_then(|a| a.id()).map(String::from).unwrap_or_default();
            let name = app.map(|a| a.display_name().to_string()).unwrap_or(if w.app.is_empty() { w.title.clone() } else { w.app.clone() });
            match out.iter_mut().find(|i| if id.is_empty() { i.app.is_empty() && i.name == name } else { i.app == id }) {
                Some(item) => item.windows.push(w.clone()),
                None if self.get("dock_running") == "true" => out.push(Item { name, icon: app.and_then(|a| a.icon()).unwrap_or_else(unknown), app: id, pinned: false, windows: vec![w.clone()] }),
                None => {}
            }
        }
        out
    }

    // ---------- drawing ----------
    fn style(&self) {
        load_style();
        let see = self.get("dock_opacity").parse::<f64>().unwrap_or(92.0) / 100.0;
        add_style(&format!(
            "window.dock {{ background: transparent; }}\n\
             .dock-line {{ background: alpha(@base, {see}); border: 1px solid alpha(@overlay, 0.35); border-radius: 18px; padding: 6px; }}\n\
             .dock button.app {{ background: transparent; border: none; box-shadow: none; border-radius: 12px; padding: 5px; min-width: 0; min-height: 0; }}\n\
             .dock button.app:hover {{ background: @surface; }}\n\
             .dock button.app.focused {{ background: alpha(@accent, 0.20); }}\n\
             .dock .mark {{ background: @overlay; border-radius: 3px; min-width: 4px; min-height: 4px; }}\n\
             .dock .focused .mark {{ background: @accent; }}\n\
             .dock .gap {{ background: alpha(@overlay, 0.45); min-width: 1px; min-height: 1px; }}\n\
             popover.dock-menu contents {{ background: @base; border: 1px solid @surface; border-radius: 12px; padding: 6px; }}\n"
        ));
    }
    /// New windows for all monitors
    fn build(self: &Rc<Self>) {
        self.menu.set(false);
        for bar in self.bars.borrow_mut().drain(..) {
            bar.window.destroy();
        }
        self.style();
        if self.get("dock") == "off" {
            self.app.quit();
            return;
        }
        let edge = self.edge();
        let monitors = gdk::Display::default().map(|d| d.monitors()).into_iter().flat_map(|l| l.iter::<gdk::Monitor>().flatten().collect::<Vec<_>>());
        for monitor in monitors {
            let window = gtk::ApplicationWindow::builder().application(&self.app).title("Dock").build();
            window.set_decorated(false);
            window.add_css_class("dock");
            window.init_layer_shell();
            window.set_namespace(Some("desktop-dock"));
            window.set_layer(Layer::Top);
            window.set_keyboard_mode(KeyboardMode::None);
            window.set_monitor(Some(&monitor));
            window.set_anchor(edge, true);
            window.set_margin(edge, GAP);
            let space = monitor.geometry();
            let upright = edge != Edge::Bottom;
            let line = gtk::Box::builder().spacing(3).orientation(if upright { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal }).build();
            line.add_css_class("dock-line");
            window.set_child(Some(&line));
            let bar = Rc::new(Bar { window, line, monitor: monitor.connector().unwrap_or_default().into(), room: if upright { space.height() } else { space.width() }, hover: Cell::new(false), out: Cell::new(true), turn: Cell::new(0) });
            let motion = gtk::EventControllerMotion::new();
            let (me, b) = (self.clone(), Rc::downgrade(&bar));
            motion.connect_enter(move |_, _, _| if let Some(b) = b.upgrade() {
                b.hover.set(true);
                me.place(&b);
            });
            let (me, b) = (self.clone(), Rc::downgrade(&bar));
            motion.connect_leave(move |_| if let Some(b) = b.upgrade() {
                b.hover.set(false);
                let (me, b) = (me.clone(), Rc::downgrade(&b));
                glib::timeout_add_local_once(Duration::from_millis(450), move || if let Some(b) = b.upgrade() { me.place(&b) });
            });
            bar.window.add_controller(motion);
            self.bars.borrow_mut().push(bar);
        }
        self.looks.borrow_mut().clear();
        self.draw(true);
        for bar in self.bars.borrow().iter() {
            if self.get("dock") == "always" {
                bar.window.auto_exclusive_zone_enable();
            }
            bar.window.present();
            self.place(bar);
        }
    }
    fn draw(self: &Rc<Self>, force: bool) {
        if self.menu.get() {
            self.waiting.set(true);
            return;
        }
        let items = self.items();
        let looks: Vec<_> = items.iter().map(Item::look).collect();
        if !force && *self.looks.borrow() == looks {
            return;
        }
        *self.looks.borrow_mut() = looks;
        for bar in self.bars.borrow().iter() {
            clear(&bar.line);
            // Smaller icons rather than a dock longer than the screen
            let count = items.len() as i32 + 1;
            let size = self.size().min((bar.room - 60) / count.max(1) - 16).max(16);
            if self.get("dock_apps") == "true" {
                let apps = gtk::Button::builder().child(&gtk::Image::builder().icon_name("view-app-grid-symbolic").pixel_size(size * 3 / 5).margin_start(size / 5).margin_end(size / 5).margin_top(size / 5).margin_bottom(size / 5).build()).tooltip_text("Apps").valign(gtk::Align::Start).build();
                apps.add_css_class("app");
                apps.connect_clicked(|_| drop(start(&["rofi", "-show", "drun"])));
                bar.line.append(&apps);
            }
            let mut pinned = true;
            for item in &items {
                if pinned && !item.pinned {
                    pinned = false;
                    if bar.line.first_child().is_some() {
                        let gap = gtk::Box::builder().margin_start(4).margin_end(4).margin_top(4).margin_bottom(4).build();
                        gap.add_css_class("gap");
                        bar.line.append(&gap);
                    }
                }
                bar.line.append(&self.button(item, size));
            }
            // An empty dock would be an odd little pill
            bar.line.set_visible(bar.line.first_child().is_some());
        }
    }
    fn button(self: &Rc<Self>, item: &Item, size: i32) -> gtk::Button {
        let inside = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(3).build();
        inside.append(&gtk::Image::builder().gicon(&item.icon).pixel_size(size).build());
        let marks = gtk::Box::builder().spacing(3).halign(gtk::Align::Center).height_request(4).build();
        for _ in 0..item.windows.len().min(3) {
            let mark = gtk::Box::builder().build();
            mark.add_css_class("mark");
            marks.append(&mark);
        }
        inside.append(&marks);
        let b = gtk::Button::builder().child(&inside).tooltip_text(&item.name).build();
        b.add_css_class("app");
        if item.windows.iter().any(|w| w.focused) {
            b.add_css_class("focused");
        }
        let said = match item.windows.len() { 0 => item.name.clone(), 1 => format!("{}, 1 window", item.name), n => format!("{}, {n} windows", item.name) };
        b.update_property(&[gtk::accessible::Property::Label(&said)]);
        let (me, look) = (self.clone(), (item.app.clone(), item.name.clone()));
        // The windows may have changed since this was drawn
        let now = move || me.items().into_iter().find(|i| (&i.app, &i.name) == (&look.0, &look.1));
        let n = now.clone();
        b.connect_clicked(move |_| if let Some(item) = n() {
            match next_window(&item.windows) {
                Some(id) => niri::focus(id),
                None => launch(&item.app),
            }
        });
        let other = gtk::GestureClick::builder().button(0).build();
        let me = self.clone();
        let w = b.downgrade();
        other.connect_pressed(move |g, _, _, _| {
            let (Some(b), Some(item)) = (w.upgrade(), now()) else { return };
            match g.current_button() {
                2 => launch(&item.app),
                3 => me.open_menu(&b, &item),
                _ => {}
            }
        });
        b.add_controller(other);
        b
    }
    fn open_menu(self: &Rc<Self>, on: &gtk::Button, item: &Item) {
        let list = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).build();
        let side = match self.edge() { Edge::Left => gtk::PositionType::Right, Edge::Right => gtk::PositionType::Left, _ => gtk::PositionType::Top };
        let pop = gtk::Popover::builder().child(&list).position(side).has_arrow(false).build();
        pop.add_css_class("dock-menu");
        let add = |text: &str, action: Box<dyn Fn()>| {
            let p = pop.downgrade();
            let b = flat(text, move || {
                if let Some(p) = p.upgrade() { p.popdown() }
                action();
            });
            if let Some(l) = b.child().and_downcast::<gtk::Label>() {
                l.set_xalign(0.0);
                l.set_max_width_chars(36);
                l.set_ellipsize(gtk::pango::EllipsizeMode::End);
            }
            list.append(&b);
        };
        for w in &item.windows {
            let id = w.id;
            add(if w.title.is_empty() { &item.name } else { &w.title }, Box::new(move || niri::focus(id)));
        }
        if !item.windows.is_empty() {
            list.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        }
        if !item.app.is_empty() {
            let app = item.app.clone();
            add(if item.windows.is_empty() { "Open" } else { "New window" }, Box::new(move || launch(&app)));
            let (me, app, pinned) = (self.clone(), item.app.clone(), item.pinned);
            add(if pinned { "Unpin" } else { "Pin to the dock" }, Box::new(move || me.pin(&app, !pinned)));
        }
        if !item.windows.is_empty() {
            let ids: Vec<u64> = item.windows.iter().map(|w| w.id).collect();
            add(if ids.len() == 1 { "Close" } else { "Close all" }, Box::new(move || ids.iter().for_each(|id| niri::close(*id))));
        }
        add("Dock settings", Box::new(|| drop(start(&[studio::system::home().join(".local/bin/desktop-studio").as_os_str(), "--page".as_ref(), "Dock".as_ref()]))));
        pop.set_parent(on);
        self.menu.set(true);
        let me = self.clone();
        pop.connect_closed(move |p| {
            // After the click has done its work
            let (me, p) = (me.clone(), p.clone());
            glib::idle_add_local_once(move || {
                p.unparent();
                me.menu.set(false);
                if me.waiting.take() {
                    me.draw(false);
                }
                me.bars.borrow().iter().for_each(|b| me.place(b));
            });
        });
        pop.popup();
    }
    fn pin(self: &Rc<Self>, id: &str, on: bool) {
        let mut pins = self.pins();
        pins.retain(|l| l.app != id);
        if on {
            if let Some(app) = gio::AppInfo::all().iter().find(|a| a.id().is_some_and(|x| x == id)) {
                pins.push(app_link(app));
            }
        }
        // The file watcher then draws it
        std::thread::spawn(move || {
            let mut data = settings::load();
            data.dock = Some(pins);
            settings::apply(&data, true)
        });
    }

    // ---------- hiding ----------
    fn place(self: &Rc<Self>, bar: &Rc<Bar>) {
        let state = self.state.borrow();
        let show = self.get("dock") == "always" || bar.hover.get() || self.menu.get() || state.overview || state.empty(&bar.monitor);
        if show == bar.out.get() {
            return;
        }
        bar.out.set(show);
        let edge = self.edge();
        let thick = if edge == Edge::Bottom { bar.window.height() } else { bar.window.width() };
        let (from, to) = (bar.window.margin(edge), if show { GAP } else { STRIP - thick });
        let turn = bar.turn.get() + 1;
        bar.turn.set(turn);
        bar.line.set_opacity(1.0);
        let (bar, begin) = (Rc::downgrade(bar), glib::monotonic_time());
        glib::timeout_add_local(Duration::from_millis(12), move || {
            let Some(bar) = bar.upgrade().filter(|b| b.turn.get() == turn) else { return glib::ControlFlow::Break };
            let t = ((glib::monotonic_time() - begin) as f64 / 170_000.0).min(1.0);
            let eased = 1.0 - (1.0 - t).powi(3);
            bar.window.set_margin(edge, from + ((to - from) as f64 * eased).round() as i32);
            if t < 1.0 {
                return glib::ControlFlow::Continue;
            }
            // The strip that stays must not be seen
            bar.line.set_opacity(if show { 1.0 } else { 0.0 });
            glib::ControlFlow::Break
        });
    }
}

/// The window a click goes to: the next one if the app has the focus already
fn next_window(windows: &[Window]) -> Option<u64> {
    let at = windows.iter().position(|w| w.focused).map(|i| (i + 1) % windows.len()).unwrap_or(windows.len().saturating_sub(1));
    windows.get(at).map(|w| w.id)
}
fn launch(app: &str) {
    if !app.is_empty() {
        let _ = start(&["gtk-launch", app]);
    }
}
fn with_dock(action: impl FnOnce(&D)) {
    let dock = DOCK.with_borrow(|d| d.clone());
    if let Some(d) = dock {
        action(&d);
    }
}

fn main() -> glib::ExitCode {
    match std::env::args().nth(1).as_deref() {
        None => {}
        Some("--version") => {
            println!("desktop-dock {}", env!("CARGO_PKG_VERSION"));
            return glib::ExitCode::SUCCESS;
        }
        _ => {
            println!("The dock. It has no options: change it in Desktop Studio > Dock.");
            return glib::ExitCode::SUCCESS;
        }
    }
    let app = gtk::Application::builder().application_id(APP_ID).build();
    let hold: Rc<RefCell<Option<gio::ApplicationHoldGuard>>> = Rc::default();
    app.connect_activate(move |app| {
        if DOCK.with_borrow(|d| d.is_some()) {
            return; // a second start
        }
        if !gtk4_layer_shell::is_supported() {
            eprintln!("The dock needs a Wayland desktop with layer shell, such as niri.");
            return;
        }
        *hold.borrow_mut() = Some(app.hold()); // also while no monitor is on
        let dock = Rc::new(Dock { app: app.clone(), settings: RefCell::new(settings::load()), state: RefCell::default(), bars: RefCell::default(), looks: RefCell::default(), menu: Cell::new(false), waiting: Cell::new(false) });
        DOCK.set(Some(dock.clone()));
        dock.build();
        std::thread::spawn(|| {
            niri::follow(|state| glib::MainContext::default().invoke(move || with_dock(|d| {
                *d.state.borrow_mut() = state;
                d.draw(false);
                d.bars.borrow().iter().for_each(|b| d.place(b));
            })));
            // niri has ended, and so has the session
            glib::MainContext::default().invoke(|| with_dock(|d| d.app.quit()));
        });
        // Settings, theme, new apps and monitors: build it again, once things are quiet
        let turn = Rc::new(Cell::new(0));
        let again = move || {
            turn.set(turn.get() + 1);
            let (turn, mine) = (turn.clone(), turn.get());
            glib::timeout_add_local_once(Duration::from_millis(350), move || if turn.get() == mine {
                with_dock(|d| {
                    *d.settings.borrow_mut() = settings::load();
                    d.build();
                });
            });
        };
        for (folder, names) in [(root(), &["studio.json"][..]), (&state_dir().join("niri-arch"), &["theme", "mode"])] {
            if let Ok(watch) = gio::File::for_path(folder).monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE) {
                let again = again.clone();
                watch.connect_changed(move |_, file, other, _| {
                    let hit = |f: &gio::File| f.basename().is_some_and(|n| names.iter().any(|x| n.as_os_str() == *x));
                    if hit(file) || other.is_some_and(hit) {
                        again();
                    }
                });
                std::mem::forget(watch); // for as long as the dock runs
            }
        }
        let a = again.clone();
        let apps = gio::AppInfoMonitor::get();
        apps.connect_changed(move |_| a());
        std::mem::forget(apps);
        if let Some(display) = gdk::Display::default() {
            let monitors = display.monitors();
            monitors.connect_items_changed(move |_, _, _, _| again());
            std::mem::forget(monitors);
        }
    });
    app.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finding_the_app() {
        let apps: Vec<(String, String)> = [("kitty.desktop", ""), ("org.gnome.Nautilus.desktop", ""), ("code.desktop", "Code - OSS"), ("firefox.desktop", "firefox")].iter().map(|a| (a.0.into(), a.1.into())).collect();
        for (window, want) in [("kitty", Some(0)), ("org.gnome.Nautilus", Some(1)), ("nautilus", Some(1)), ("code - oss", Some(2)), ("Firefox", Some(3)), ("org.mozilla.firefox", Some(3)), ("", None), ("other", None)] {
            assert_eq!(app_of(window, &apps), want, "{window}");
        }
    }

    #[test]
    fn clicking_goes_round() {
        let w = |id, focused| Window { id, app: "a".into(), title: "t".into(), focused, workspace: None };
        assert_eq!(next_window(&[]), None);
        assert_eq!(next_window(&[w(1, false), w(2, false)]), Some(2));
        assert_eq!(next_window(&[w(1, true), w(2, false)]), Some(2));
        assert_eq!(next_window(&[w(1, false), w(2, true)]), Some(1));
    }
}
