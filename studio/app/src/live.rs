//! Pages of Desktop Studio that show and change the running system.
//!
//! Reading happens in the background, so a slow tool never freezes the window.
//! Changes here apply right away; everything with a Save button is in desktop.rs.
use crate::desktop::App;
use crate::system::*;
use crate::ui::*;
use crate::Res;
use gtk::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub fn hint(page: &str) -> &'static str {
    match page {
        "Network" | "Bluetooth" | "Sound" | "Accessibility" => "Changes apply right away.",
        "Displays" => "Brightness applies right away. After saving monitor changes you have 15 seconds to confirm, or the old settings come back.",
        "Fonts and icons" => "These apply right away to apps made with GTK. Some apps need to be reopened.",
        "Advanced" => "Only for solving problems. Leave everything off if nothing is wrong, because some of these cause trouble of their own.",
        "Power" => "Power mode applies right away. The settings below it need Save.",
        "Default apps" => "Which app opens each kind of file. Applies right away, also to the shortcuts for terminal, files and browser.",
        "Users" => "Changes ask for an administrator password.",
        "Date and time" => "Changes apply right away and may ask for an administrator password.",
        "Language" => "Changes ask for an administrator password and show after you log in again.",
        "Waybar" => "Changes to the bar show as soon as you save.",
        "Rofi" => "Preview opens the launcher with your unsaved changes.",
        _ => "",
    }
}

/// Words for the search box, for settings that are not in settings::SCHEMA
pub const SEARCH: &[(&str, &[&str])] = &[
    ("Network", &["Wi-Fi", "Ethernet", "VPN", "Join a hidden network", "IP address", "Advanced connections"]),
    ("Bluetooth", &["Pair a device", "Headphones"]),
    ("Sound", &["Volume", "Balance", "Speakers and output", "Microphone and input", "App volume", "Headset profile"]),
    ("Displays", &["Brightness", "Resolution and refresh rate", "Scale", "Rotation", "Position", "Variable refresh rate"]),
    ("Screenshots", &["Camera button", "Copy text from a picture (OCR)"]),
    ("Clock and weather", &["Calendar", "Weather city", "Alarms and timer", "World clocks", "Calculator"]),
    ("Printers", &["Printing service", "Default printer", "Add a printer"]),
    ("Dock", &["Pinned apps on the dock"]),
    ("Overview", &["Blur in overview", "Backdrop"]),
    ("Colors", &["Light mode", "Theme", "Wallpaper", "Make your own theme"]),
    ("Fonts and icons", &["Dark mode", "App theme", "Icon theme", "Interface font", "Document font", "Monospace font", "Text smoothing"]),
    ("Bar modules", &["Arrange the bar", "Battery on the bar", "Tray icons"]),
    ("Notifications", &["Do not disturb"]),
    ("Power", &["Battery", "Power mode", "Closing the lid"]),
    ("Workspaces", &["Named workspaces"]),
    ("Window rules", &["Float an app", "App on a workspace", "Hide a window from screen sharing", "Window opacity", "Window size and position", "Blur an app"]),
    ("Panel rules", &["Layer rules", "Namespace"]),
    ("Effects", &["Blur for single apps", "Transparent apps"]),
    ("Advanced", &["Debug options", "Troubleshooting"]),
    ("Displays", &["Custom resolution", "Modeline", "Turn a monitor off", "Focus a monitor after login"]),
    ("Startup", &["Environment variables", "Startup apps", "Start with the desktop"]),
    ("Shortcuts", &["Keyboard shortcuts"]),
    ("Default apps", &["Web browser", "File manager", "Terminal", "Email", "Text files", "PDF files", "Pictures", "Videos", "Music", "Archives", "Documents", "Spreadsheets", "Presentations", "E-books", "Calendar", "Torrents", "Other file types", "Open with"]),
    ("Users", &["Password", "Picture", "Full name", "Add a user", "Account type", "Administrator", "Remove an account", "Block an account", "Groups and permissions", "Shell", "Sign out a user"]),
    ("Date and time", &["Time zone", "Set the time automatically"]),
    ("Language", &["Formats", "Add a language", "Keyboard layout of the login screen"]),
    ("Storage", &["Disk space", "Trash", "Old package files", "USB drives"]),
    ("Updates", &["Update the system", "Update niri-arch", "New version"]),
    ("Privacy", &["Firewall", "Recent files list", "Clear clipboard history"]),
    ("Accessibility", &["Larger text", "Reduce motion in apps", "High contrast", "Screen reader"]),
    ("Login screen", &["SDDM", "Automatic login", "Login theme"]),
    ("About", &["Distribution", "Version", "Computer name", "Kernel", "Packages", "Processor", "Memory", "Graphics", "Model"]),
];

pub type Refresh = Rc<dyn Fn()>;
type Draw<T> = fn(&Rc<App>, &gtk::Box, &T, &Refresh);

struct Live<T> {
    app: Rc<App>,
    // Weak, because the widgets inside hold on to this
    place: glib::WeakRef<gtk::Box>,
    fetch: fn() -> Res<T>,
    draw: Draw<T>,
    last: RefCell<Option<Res<T>>>,
    busy: Cell<bool>,
}
impl<T: PartialEq + Send + 'static> Live<T> {
    fn reload(self: &Rc<Self>) {
        if self.busy.replace(true) {
            return;
        }
        let me = self.clone();
        work(self.fetch, move |new| {
            me.busy.set(false);
            let Some(place) = me.place.upgrade() else { return };
            if me.last.borrow().as_ref() == Some(&new) || (me.last.borrow().is_some() && me.held(&place)) {
                return;
            }
            // Redrawing must not move the page: keep the height, and take the focus out
            // first, or GTK scrolls to whatever gets it next.
            let scroll = place.ancestor(gtk::ScrolledWindow::static_type()).and_downcast::<gtk::ScrolledWindow>().map(|w| w.vadjustment());
            let before = scroll.as_ref().map(|s| s.value()).unwrap_or(0.0);
            let window = &me.app.ui.window;
            if gtk::prelude::GtkWindowExt::focus(window).is_some_and(|f| f.is_ancestor(&place)) {
                gtk::prelude::GtkWindowExt::set_focus(window, gtk::Widget::NONE);
            }
            place.set_height_request(place.height());
            clear(&place);
            match &new {
                Ok(data) => {
                    let again = me.clone();
                    let refresh: Refresh = Rc::new(move || {
                        *again.last.borrow_mut() = None;
                        again.reload();
                    });
                    (me.draw)(&me.app, &place, data, &refresh);
                }
                Err(text) => place.append(&label(text, "")),
            }
            *me.last.borrow_mut() = Some(new);
            glib::timeout_add_local_once(std::time::Duration::from_millis(60), move || {
                place.set_height_request(-1);
                if let Some(scroll) = scroll.filter(|s| before > 0.0 && s.value() != before) {
                    scroll.set_value(before);
                }
            });
        });
    }
    /// Someone is using a control in here, so don't redraw under their hands.
    fn held(&self, place: &gtk::Box) -> bool {
        let focus = gtk::prelude::GtkWindowExt::focus(&self.app.ui.window);
        let menu_open = focus.is_some_and(|f| f.is_ancestor(place) && f.ancestor(gtk::Popover::static_type()).is_some());
        just_touched() || menu_open
    }
}

fn live<T: PartialEq + Send + 'static>(app: &Rc<App>, column: &gtk::Box, every: u32, fetch: fn() -> Res<T>, draw: Draw<T>) {
    let place = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).build();
    place.append(&label("Loading…", "hint"));
    column.append(&place);
    let l = Rc::new(Live { app: app.clone(), place: place.downgrade(), fetch, draw, last: RefCell::new(None), busy: Cell::new(false) });
    l.reload();
    if every > 0 {
        glib::timeout_add_seconds_local(every, move || match l.place.upgrade() {
            Some(place) => {
                if place.is_mapped() && !l.held(&place) {
                    l.reload();
                }
                glib::ControlFlow::Continue
            }
            None => glib::ControlFlow::Break,
        });
    }
}

/// Run a change in the background, report problems and refresh the section.
fn act(app: &Rc<App>, refresh: Option<&Refresh>, doing: &str, done: &'static str, job: impl FnOnce() -> Res<()> + Send + 'static) {
    app.ui.status.set_text(doing);
    let (app, refresh) = (app.clone(), refresh.cloned());
    work(job, move |result| {
        app.ui.status.set_text(if result.is_ok() { done } else { "" });
        if let Err(text) = result {
            problem(&app.ui.window, "That didn't work", &text);
        }
        if let Some(refresh) = refresh {
            refresh();
        }
    });
}
const ASKING: &str = "Waiting for the password…";

/// Quick changes such as slider steps. Problems only show in the status line.
fn soft(app: &Rc<App>, job: impl FnOnce() -> Res<()> + Send + 'static) {
    let app = app.clone();
    work(job, move |result| {
        if let Err(text) = result {
            app.ui.status.set_text(text.lines().next().unwrap_or(""));
        }
    });
}
fn begin(app: &Rc<App>, started: Res<()>) {
    if let Err(text) = started {
        problem(&app.ui.window, "That didn't start", &text);
    }
}
/// Offer to install what a page needs.
fn need(app: &Rc<App>, b: &gtk::Box, text: &str, packages: &'static str) {
    b.append(&label(text, ""));
    let a = app.clone();
    b.append(&below(&[button(&format!("Install {packages}"), move || begin(&a, terminal(&format!("sudo pacman -S --needed {packages}")))).upcast_ref()]));
}

pub fn section(app: &Rc<App>, page: &str, column: &gtk::Box) {
    match page {
        "Network" => live(app, column, 10, || network(false), draw_network),
        "Bluetooth" => live(app, column, 6, bluetooth, draw_bluetooth),
        "Sound" => live(app, column, 3, sound, draw_sound),
        "Displays" => live(app, column, 5, brightness, draw_brightness),
        "Printers" => live(app, column, 0, printers, draw_printers),
        "Fonts and icons" => live(app, column, 0, look, draw_look),
        "Notifications" => live(app, column, 5, read_dnd, draw_dnd),
        "Power" => live(app, column, 20, power, draw_power),
        "Startup" => live(app, column, 0, autostart, draw_autostart),
        "Default apps" => live(app, column, 0, default_apps, draw_apps),
        "Users" => live(app, column, 0, accounts, draw_people),
        "Date and time" => live(app, column, 0, clock, draw_clock),
        "Language" => live(app, column, 0, language, draw_language),
        "Storage" => live(app, column, 15, storage, draw_storage),
        "Updates" => {
            live(app, column, 0, || release(false), draw_release);
            live(app, column, 0, updates, draw_updates);
        }
        "Privacy" => live(app, column, 0, privacy, draw_privacy),
        "Accessibility" => live(app, column, 0, accessibility, draw_access),
        "About" => live(app, column, 0, about, draw_about),
        "Login screen" => login(app, column),
        "Clock and weather" => popup(app, column),
        _ => {}
    }
}

// ---------- connections ----------
fn draw_network(app: &Rc<App>, b: &gtk::Box, d: &Network, r: &Refresh) {
    if d.has_wifi {
        let (a, r2) = (app.clone(), r.clone());
        b.append(&row("Wi-Fi", &switch(d.wifi_on, move |on| act(&a, Some(&r2), "Working…", "", move || set_wifi(on))), ""));
    }
    for net in &d.nets {
        let uuid = d.saved.iter().find(|s| s.kind == "802-11-wireless" && s.name == net.ssid).map(|s| s.uuid.clone());
        let first = if net.active { "Connected, " } else if net.known { "Saved, " } else { "" };
        let facts = format!("{first}Signal {}%, {}", net.signal, if net.security.is_empty() { "Open, no password" } else { &net.security });
        let line = gtk::Box::builder().spacing(8).build();
        if let Some(id) = uuid.clone() {
            let (a, r2, name) = (app.clone(), r.clone(), net.ssid.clone());
            line.append(&button("Forget", move || {
                let (a2, r3, id) = (a.clone(), r2.clone(), id.clone());
                sure(&a.ui.window, &format!("Forget “{name}”? You will need its password to join again."), "Forget", move || act(&a2, Some(&r3), "", "", move || forget(&id)));
            }));
        }
        let (a, r2, n) = (app.clone(), r.clone(), net.clone());
        match uuid.clone().filter(|_| net.active) {
            Some(id) => line.append(&button("Disconnect", move || {
                let id = id.clone();
                act(&a, Some(&r2), "Working…", "", move || connection_up(&id, false));
            })),
            None => line.append(&button("Connect", move || join(&a, &r2, &n, uuid.clone()))),
        }
        b.append(&row(&net.ssid, &line, &facts));
    }
    if d.has_wifi && d.wifi_on {
        let (a, r2) = (app.clone(), r.clone());
        let search = button("Search again", move || {
            let r3 = r2.clone();
            act(&a, Some(&r3), "Searching…", "", || network(true).map(|_| ()));
        });
        let (a, r2) = (app.clone(), r.clone());
        let hidden = button("Join a hidden network…", move || {
            let (a2, r3) = (a.clone(), r2.clone());
            ask(&a.ui.window, "Hidden network", "Network name", "", false, move |name| {
                if name.is_empty() {
                    return;
                }
                let a3 = a2.clone();
                ask(&a2.ui.window, "Hidden network", "Password. Leave it empty if there is none.", "", true, move |password| {
                    act(&a3, Some(&r3), &format!("Connecting to {name}…"), "Connected", move || join_wifi(&name, "WPA2", &password, true));
                });
            });
        });
        b.append(&below(&[search.upcast_ref(), hidden.upcast_ref()]));
    }
    let details = |device: &str| {
        let (a, device) = (app.clone(), device.to_owned());
        button("Details", move || {
            let (a, d1, d2) = (a.clone(), device.clone(), device.clone());
            work(move || network_details(&d1), move |rows| match rows {
                Ok(rows) if rows.is_empty() => inform(&a.ui.window, &d2, "Not connected"),
                Ok(rows) => inform(&a.ui.window, &d2, &rows.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("\n")),
                Err(text) => problem(&a.ui.window, "No details", &text),
            });
        })
    };
    for device in d.devices.iter().filter(|x| x.kind == "wifi" && x.state == "connected") {
        b.append(&row("Wi-Fi connection", &details(&device.name), "Address, router and DNS"));
    }
    if d.devices.iter().any(|x| x.kind == "ethernet") {
        b.append(&heading("Wired"));
    }
    for device in d.devices.iter().filter(|x| x.kind == "ethernet") {
        let mut state = device.state.clone();
        if let Some(first) = state.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        b.append(&row(&device.name, &details(&device.name), &state));
    }
    b.append(&heading("VPN"));
    for vpn in d.saved.iter().filter(|s| s.kind == "vpn" || s.kind == "wireguard") {
        let (a, r2, v) = (app.clone(), r.clone(), vpn.clone());
        let remove = button("Remove", move || {
            let (a2, r3, id) = (a.clone(), r2.clone(), v.uuid.clone());
            sure(&a.ui.window, &format!("Remove the VPN “{}”?", v.name), "Remove", move || act(&a2, Some(&r3), "", "", move || forget(&id)));
        });
        let (a, r2, id) = (app.clone(), r.clone(), vpn.uuid.clone());
        let on = switch(vpn.active, move |on| {
            let id = id.clone();
            act(&a, Some(&r2), "Working…", "", move || connection_up(&id, on));
        });
        b.append(&row(&vpn.name, &beside(&[remove.upcast_ref(), on.upcast_ref()]), ""));
    }
    let (a, r2) = (app.clone(), r.clone());
    let import = button("Import a VPN file…", move || {
        let (a2, r3) = (a.clone(), r2.clone());
        choose_file(&a.ui.window, "Choose a VPN file", "VPN files", &["conf", "ovpn"], &home(), move |path| {
            act(&a2, Some(&r3), "Importing…", "Imported", move || import_vpn(&path.to_string_lossy()));
        });
    });
    let a = app.clone();
    let more = button("Advanced connections…", move || begin(&a, start(&["nm-connection-editor"])));
    b.append(&below(&[import.upcast_ref(), more.upcast_ref()]));
}

fn join(app: &Rc<App>, r: &Refresh, net: &Net, uuid: Option<String>) {
    let doing = format!("Connecting to {}…", net.ssid);
    if let Some(id) = uuid {
        return act(app, Some(r), &doing, "Connected", move || connection_up(&id, true));
    }
    if net.security.contains("802.1X") {
        return problem(
            &app.ui.window,
            "This network needs a user name",
            "Networks with personal logins, common at schools and companies, are set up in Advanced connections.",
        );
    }
    let (ssid, security) = (net.ssid.clone(), net.security.clone());
    if security.is_empty() || security.contains("OWE") {
        return act(app, Some(r), &doing, "Connected", move || join_wifi(&ssid, "", "", false));
    }
    let (a, r) = (app.clone(), r.clone());
    ask(&app.ui.window, "Wi-Fi password", &format!("Password for {}", net.ssid), "", true, move |password| {
        if !password.is_empty() {
            act(&a, Some(&r), &doing, "Connected", move || join_wifi(&ssid, &security, &password, false));
        }
    });
}

fn draw_bluetooth(app: &Rc<App>, b: &gtk::Box, d: &Bluetooth, r: &Refresh) {
    if !have("bluetoothctl") {
        return need(app, b, "The Bluetooth tools aren't installed.", "bluez bluez-utils");
    }
    if !d.present {
        b.append(&label(if d.service { "No Bluetooth adapter was found." } else { "The Bluetooth service is off." }, ""));
        if !d.service {
            let (a, r2) = (app.clone(), r.clone());
            b.append(&below(&[button("Turn it on", move || act(&a, Some(&r2), "Working…", "", || set_service("bluetooth", true))).upcast_ref()]));
        }
        return;
    }
    let toggle = |what: &'static str, now: bool| {
        let (a, r2) = (app.clone(), r.clone());
        switch(now, move |on| act(&a, Some(&r2), "Working…", "", move || bt(&[what, if on { "on" } else { "off" }])))
    };
    b.append(&row("Bluetooth", &toggle("power", d.on), ""));
    if !d.on {
        return;
    }
    b.append(&row("Visible to other devices", &toggle("discoverable", d.visible), "Turns itself off after a few minutes."));
    for (title, paired) in [("Your devices", true), ("Nearby", false)] {
        let list: Vec<&BtDevice> = d.devices.iter().filter(|x| x.paired == paired).collect();
        if !list.is_empty() {
            b.append(&heading(title));
        }
        for x in list {
            let mut facts = vec![];
            if x.connected {
                facts.push("Connected".to_owned());
            }
            if let Some(p) = x.battery {
                facts.push(format!("Battery {p}%"));
            }
            let (a, r2, mac, name) = (app.clone(), r.clone(), x.mac.clone(), x.name.clone());
            let control: gtk::Widget = if paired {
                let connected = x.connected;
                let (a3, r3, mac3) = (app.clone(), r.clone(), x.mac.clone());
                let remove = button("Remove", move || {
                    let (a2, r3, mac) = (a.clone(), r2.clone(), mac.clone());
                    sure(&a.ui.window, &format!("Remove “{name}”? You will need to pair it again."), "Remove", move || act(&a2, Some(&r3), "", "", move || bt(&["remove", &mac])));
                });
                let toggle = button(if connected { "Disconnect" } else { "Connect" }, move || {
                    let mac = mac3.clone();
                    act(&a3, Some(&r3), "Working…", "", move || bt(&[if connected { "disconnect" } else { "connect" }, &mac]));
                });
                beside(&[remove.upcast_ref(), toggle.upcast_ref()]).upcast()
            } else {
                button("Pair", move || {
                    let mac = mac.clone();
                    act(&a, Some(&r2), &format!("Pairing with {name}…"), "Paired", move || bt_pair(&mac));
                })
                .upcast()
            };
            b.append(&row(&x.name, &control, &facts.join(", ")));
        }
    }
    let (a, r2) = (app.clone(), r.clone());
    let scan = button("Search for devices", move || act(&a, Some(&r2), "Searching for 8 seconds…", "", bt_scan));
    let a = app.clone();
    let pin = button("Device asks for a PIN…", move || begin(&a, start(&["blueman-manager"])));
    b.append(&below(&[scan.upcast_ref(), pin.upcast_ref()]));
}

// ---------- devices ----------
fn volume_row(app: &Rc<App>, b: &gtk::Box, name: &str, kind: &'static str, v: &Volume, r: &Refresh) {
    // Volume and balance as they are now, shared by both sliders
    let state = Rc::new(Cell::new((v.percent, v.balance)));
    let send = {
        let (a, v, state) = (app.clone(), v.clone(), state.clone());
        Rc::new(move || {
            let ((percent, balance), id, channels) = (state.get(), v.id.clone(), v.channels.clone());
            soft(&a, move || set_volume(kind, &id, &channels, percent, balance));
        })
    };
    let (s2, go) = (state.clone(), send.clone());
    let level = slider(v.percent, 0, v.percent.max(100), move |p| {
        s2.set((p, s2.get().1));
        go();
    });
    let (a, r2, id, muted) = (app.clone(), r.clone(), v.id.clone(), v.mute);
    let mute = button(if muted { "Unmute" } else { "Mute" }, move || {
        let id = id.clone();
        act(&a, Some(&r2), "", "", move || set_mute(kind, &id, !muted));
    });
    b.append(&row(name, &beside(&[level.upcast_ref(), mute.upcast_ref()]), ""));
    if kind == "sink-input" || !v.stereo() {
        return;
    }
    let words = |b: i32| match b { 0 => "Center".to_owned(), b if b < 0 => format!("L {}%", -b), b => format!("R {b}%") };
    let (slide, scale) = slider_with(v.balance, -100, 100, words, move |b| {
        state.set((state.get().0, b));
        send();
    });
    scale.set_has_origin(false);
    scale.add_mark(0.0, gtk::PositionType::Bottom, None);
    let center = button("Center", move || scale.set_value(0.0));
    b.append(&row("Balance", &beside(&[slide.upcast_ref(), center.upcast_ref()]), "How much comes from the left or right side."));
}
fn draw_sound(app: &Rc<App>, b: &gtk::Box, d: &Sound, r: &Refresh) {
    for (title, kind, list, now) in [("Output", "sink", &d.outputs, &d.output), ("Input", "source", &d.inputs, &d.input)] {
        b.append(&heading(title));
        let Some(current) = list.iter().find(|v| v.id == *now).or(list.first()) else {
            b.append(&label("No device found.", ""));
            continue;
        };
        let names: Vec<(String, String)> = list.iter().map(|v| (v.id.clone(), v.name.clone())).collect();
        let (a, r2) = (app.clone(), r.clone());
        let device = menu(&names, now, move |id| {
            let id = id.to_owned();
            act(&a, Some(&r2), "", "", move || set_default_sound(kind, &id));
        });
        b.append(&row(if kind == "sink" { "Output device" } else { "Input device" }, &device, ""));
        volume_row(app, b, "Volume", kind, current, r);
    }
    if !d.apps.is_empty() {
        b.append(&heading("Apps playing sound"));
    }
    for v in &d.apps {
        volume_row(app, b, &v.name, "sink-input", v, r);
    }
    let cards: Vec<&Card> = d.cards.iter().filter(|c| c.profiles.len() > 1).collect();
    if !cards.is_empty() {
        b.append(&heading("Device profiles"));
    }
    for c in cards {
        let (a, r2, id) = (app.clone(), r.clone(), c.id.clone());
        let choose = menu(&c.profiles, &c.active, move |p| {
            let (id, p) = (id.clone(), p.to_owned());
            act(&a, Some(&r2), "", "", move || done(run(&["pactl", "set-card-profile", &id, &p])));
        });
        b.append(&row(&c.name, &choose, "For Bluetooth headsets, choose between better sound and using the microphone."));
    }
}
fn draw_brightness(app: &Rc<App>, b: &gtk::Box, d: &Option<i32>, _: &Refresh) {
    if let Some(now) = d {
        let a = app.clone();
        b.append(&row("Brightness", &slider(*now, 1, 100, move |p| soft(&a, move || set_brightness(p))), ""));
    }
}
fn draw_printers(app: &Rc<App>, b: &gtk::Box, d: &Printers, r: &Refresh) {
    if !d.installed {
        return need(app, b, "Printing isn't set up yet.", "cups system-config-printer");
    }
    let (a, r2) = (app.clone(), r.clone());
    b.append(&row("Printing service", &switch(d.on, move |on| act(&a, Some(&r2), "Working…", "", move || set_service("cups.service", on))), "Turn it off if you never print."));
    if !d.on {
        return;
    }
    if d.list.is_empty() {
        b.append(&label("No printers yet. Many network printers appear on their own a minute after the service starts.", ""));
    } else {
        let names: Vec<(String, String)> = d.list.iter().map(|n| (n.clone(), n.replace('_', " "))).collect();
        let (a, r2) = (app.clone(), r.clone());
        b.append(&row("Default printer", &menu(&names, &d.default, move |n| {
            let n = n.to_owned();
            act(&a, Some(&r2), "", "Saved", move || done(run(&["lpoptions", "-d", &n])));
        }), ""));
    }
    if d.jobs > 0 {
        let (a, r2) = (app.clone(), r.clone());
        b.append(&row(&format!("{} waiting to print", d.jobs), &button("Cancel all", move || act(&a, Some(&r2), "", "", || done(run(&["cancel", "-a"])))), ""));
    }
    let a = app.clone();
    b.append(&below(&[button("Add or manage printers…", move || {
        begin(&a, if have("system-config-printer") { start(&["system-config-printer"]) } else { start(&["xdg-open", "http://localhost:631/admin"]) })
    }).upcast_ref()]));
}

// ---------- look ----------
fn put(app: &Rc<App>, r: Option<&Refresh>, schema: &'static str, key: &'static str, value: impl Into<String>) {
    let value = value.into();
    act(app, r, "", "Saved", move || gset(schema, key, &value));
}
fn draw_look(app: &Rc<App>, b: &gtk::Box, d: &Option<Look>, _: &Refresh) {
    let Some(d) = d else { return need(app, b, "The settings store for apps isn't installed.", "gsettings-desktop-schemas") };
    let now = |key: &str| d.values.get(key).cloned().unwrap_or_default();
    let choose = |key: &'static str, names: Vec<(String, String)>| {
        let a = app.clone();
        menu(&names, &now(key), move |v| put(&a, None, FACE, key, v))
    };
    let pairs = |list: &[(&str, &str)]| list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
    b.append(&heading("Apps"));
    let a = app.clone();
    b.append(&row("Dark mode", &switch(!crate::settings::light(), move |on| a.set_mode(on)), "For the whole desktop, not only apps. Mod+Shift+M switches too."));
    b.append(&row("App theme", &choose("gtk-theme", same(d.themes.clone())), "Older GTK apps only. Newer ones follow dark mode."));
    b.append(&row("Icon theme", &choose("icon-theme", same(d.icons.clone())), ""));
    b.append(&heading("Fonts"));
    for (key, name) in [("font-name", "Interface font"), ("document-font-name", "Document font"), ("monospace-font-name", "Monospace font")] {
        let a = app.clone();
        b.append(&row(name, &font(&now(key), true, move |v| put(&a, None, FACE, key, v)), &now(key)));
    }
    b.append(&row("Text smoothing", &choose("font-antialiasing", pairs(&[("none", "Off"), ("grayscale", "Standard"), ("rgba", "Subpixel, for LCD screens")])), ""));
    b.append(&row("Font hinting", &choose("font-hinting", pairs(&[("none", "Off"), ("slight", "Slight"), ("medium", "Medium"), ("full", "Full")])), "How strongly letters snap to pixels."));
}
fn read_dnd() -> Res<Option<bool>> {
    Ok(have("makoctl").then(|| quiet(&["makoctl", "mode"]).split_whitespace().any(|m| m == "do-not-disturb")))
}
fn draw_dnd(app: &Rc<App>, b: &gtk::Box, d: &Option<bool>, r: &Refresh) {
    let Some(on) = d else { return };
    let (a, r2) = (app.clone(), r.clone());
    b.append(&row("Do not disturb", &switch(*on, move |_| {
        let tool = root().join("bin/nr-dnd");
        act(&a, Some(&r2), "", "", move || done(run_with(&[tool.as_os_str(), "toggle".as_ref()], Run { ok: &[0, 1], ..Run::default() })));
    }), "Applies right away."));
    let a = app.clone();
    b.append(&below(&[button("Send a test notification", move || begin(&a, start(&["notify-send", "Test notification", "This is how notifications look."]))).upcast_ref()]));
}

// ---------- system ----------
fn draw_power(app: &Rc<App>, b: &gtk::Box, d: &Power, r: &Refresh) {
    for x in &d.batteries {
        let mut facts = vec![x.status.clone()];
        facts.extend(x.time());
        facts.extend(x.watts.map(|w| format!("{w:.1} W")));
        facts.extend(x.health.map(|h| format!("Health {h}%")));
        facts.extend(x.cycles.map(|c| format!("{c} charge cycles")));
        b.append(&row(&format!("Battery {}%", x.percent), &meter(x.percent as f64 / 100.0), &facts.join(", ")));
    }
    match &d.profiles {
        Some(list) if !list.is_empty() => {
            let name = |p: &str| match p { "power-saver" => "Power saver", "balanced" => "Balanced", "performance" => "Performance", o => o }.to_owned();
            let names: Vec<(String, String)> = list.iter().rev().map(|p| (p.clone(), name(p))).collect();
            let (a, r2) = (app.clone(), r.clone());
            b.append(&row("Power mode", &menu(&names, &d.profile, move |p| {
                let p = p.to_owned();
                act(&a, Some(&r2), "", "", move || set_profile(&p));
            }), ""));
        }
        Some(_) => {
            b.append(&label("The power mode service is installed but not running.", ""));
            let (a, r2) = (app.clone(), r.clone());
            b.append(&below(&[button("Turn it on", move || act(&a, Some(&r2), "Working…", "", || set_service("power-profiles-daemon", true))).upcast_ref()]));
        }
        None if !have("tlp") && !have("tuned-adm") => need(app, b, "Power modes need a small service.", "power-profiles-daemon"),
        None => {}
    }
    let actions: Vec<(String, String)> = LID_ACTIONS.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    for (i, name) in ["Closing the lid on battery", "Closing the lid when plugged in"].iter().enumerate() {
        if let Some((_, now)) = d.lid.get(i) {
            let (a, r2, all) = (app.clone(), r.clone(), d.lid.clone());
            b.append(&row(name, &menu(&actions, now, move |v| {
                let mut all = all.clone();
                all[i].1 = v.to_owned();
                act(&a, Some(&r2), ASKING, "Saved", move || set_lid(&all));
            }), "Asks for an administrator password."));
        }
    }
}
fn draw_autostart(app: &Rc<App>, b: &gtk::Box, d: &Vec<StartupApp>, _: &Refresh) {
    b.append(&heading("Apps that start by themselves"));
    if d.is_empty() {
        b.append(&label("No installed app asks to start at login.", ""));
    }
    for x in d {
        let (a, x2) = (app.clone(), x.clone());
        b.append(&row(&x.name, &switch(x.on, move |on| {
            let x = x2.clone();
            act(&a, None, "", "Applies at the next login", move || set_autostart(&x, on));
        }), ""));
    }
}
fn draw_apps(app: &Rc<App>, b: &gtk::Box, d: &Vec<AppKind>, _: &Refresh) {
    for (i, k) in d.iter().enumerate() {
        match i {
            0 => b.append(&heading("Main apps")),
            4 => b.append(&heading("Files")),
            _ => {}
        }
        if k.apps.is_empty() {
            b.append(&row(k.kind, &value("No app installed", "hint"), ""));
            continue;
        }
        let (a, kind) = (app.clone(), k.kind);
        b.append(&row(kind, &menu(&k.apps, &k.now, move |id| {
            let id = id.to_owned();
            act(&a, None, "", "Saved", move || set_default_app(kind, &id));
        }), ""));
    }
    b.append(&heading("Other file types"));
    let result = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).build();
    let field = entry("", "svg", 120, |_| {});
    let (a, f, place) = (app.clone(), field.clone(), result.clone());
    let look = Rc::new(move || {
        let ending = f.text().to_string();
        let (a, place) = (a.clone(), place.clone());
        work(move || apps_for(&ending).map(|found| (ending, found)), move |found| {
            clear(&place);
            match found {
                Ok((ending, (mime, now, apps))) => {
                    let (a, m) = (a.clone(), mime.clone());
                    let choose = menu(&apps, &now, move |id| {
                        if !id.is_empty() {
                            let (m, id) = (m.clone(), id.to_owned());
                            act(&a, None, "", "Saved", move || set_app_for(&m, &id));
                        }
                    });
                    place.append(&row(&format!("Open .{} files with", ending.trim().trim_start_matches(['*', '.'])), &choose, &mime));
                }
                Err(text) => place.append(&label(&text, "")),
            }
        });
    });
    let l = look.clone();
    field.connect_activate(move |_| l());
    let find = button("Find", move || look());
    b.append(&row("File ending", &beside(&[field.upcast_ref(), find.upcast_ref()]), "Type an ending such as svg or blend, then choose its app."));
    b.append(&result);
}

fn draw_people(app: &Rc<App>, b: &gtk::Box, d: &Accounts, r: &Refresh) {
    b.append(&heading("Accounts on this computer"));
    let mut chosen = app.person.borrow().clone();
    if !d.people.iter().any(|p| p.name == chosen) {
        chosen = d.people.first().map(|p| p.name.clone()).unwrap_or_default();
    }
    for p in &d.people {
        let mut facts = vec![if p.admin { "Administrator" } else { "Standard user" }];
        if p.me {
            facts.push("You");
        } else if p.online {
            facts.push("Logged in");
        }
        let (a, r2, name) = (app.clone(), r.clone(), p.name.clone());
        let manage = button(if p.name == chosen { "Shown below" } else { "Manage" }, move || {
            *a.person.borrow_mut() = name.clone();
            r2();
        });
        manage.set_sensitive(p.name != chosen);
        let title = if p.full.is_empty() || p.full == p.name { p.name.clone() } else { format!("{} ({})", p.full, p.name) };
        b.append(&row(&title, &manage, &facts.join(", ")));
    }
    let a = app.clone();
    let add = button("Add a user…", move || {
        let a2 = a.clone();
        ask(&a.ui.window, "Add a user", "User name, in small letters", "", false, move |name| {
            if name.is_empty() {
                return;
            }
            let (a3, title) = (a2.clone(), format!("Should {name} be an administrator?"));
            dialog(&a2.ui.window, &title, "Administrators can install software and change system settings.", &["Cancel", "Administrator", "Standard user"], 2, move |i| {
                if i > 0 {
                    begin(&a3, add_person(&name, i == 1));
                }
            });
        });
    });
    let r2 = r.clone();
    b.append(&below(&[add.upcast_ref(), button("Refresh", move || r2()).upcast_ref()]));
    if let Some(p) = d.people.iter().find(|p| p.name == chosen) {
        draw_person(app, b, d, p, r);
    }
}

fn draw_person(app: &Rc<App>, b: &gtk::Box, d: &Accounts, p: &Person, r: &Refresh) {
    b.append(&heading(&format!("Manage {}", p.name)));
    // A button that runs one change of this account
    let does = |text: &str, doing: &'static str, after: &'static str, job: fn(&str) -> Res<()>| {
        let (a, r2, name) = (app.clone(), r.clone(), p.name.clone());
        button(text, move || {
            let name = name.clone();
            act(&a, Some(&r2), doing, after, move || job(&name));
        })
    };
    let (a, r2, p2) = (app.clone(), r.clone(), p.clone());
    let rename = button("Change…", move || {
        let (a2, r3, name, old) = (a.clone(), r2.clone(), p2.name.clone(), p2.full.clone());
        ask(&a.ui.window, "Full name", &format!("Full name for {name}"), &p2.full, false, move |full| {
            if full != old {
                act(&a2, Some(&r3), ASKING, "Saved", move || set_full_name(&name, full.trim()));
            }
        });
    });
    b.append(&row("Full name", &rename, if p.full.is_empty() { "Not set" } else { &p.full }));
    let (a, name, me) = (app.clone(), p.name.clone(), p.me);
    b.append(&row("Picture", &button("Choose…", move || choose_picture(&a, &name, me)), "Shown on the login screen."));

    let (a, name, me) = (app.clone(), p.name.clone(), p.me);
    let password = button("Change…", move || begin(&a, change_password(&name, me)));
    if p.me {
        b.append(&row("Password", &password, "Opens a terminal that asks for it."));
    } else {
        let expire = does("Ask at next login", ASKING, "They will choose a new one at the next login", expire_password);
        b.append(&row("Password", &beside(&[expire.upcast_ref(), password.upcast_ref()]), "Set a new one, or let them choose one when they log in."));
    }

    let (a, r2, name) = (app.clone(), r.clone(), p.name.clone());
    let kinds = [("user", "Standard user"), ("admin", "Administrator")].map(|(a, b)| (a.to_owned(), b.to_owned()));
    let kind = menu(&kinds, if p.admin { "admin" } else { "user" }, move |v| {
        let (name, on) = (name.clone(), v == "admin");
        act(&a, Some(&r2), ASKING, "Applies at the next login", move || set_admin(&name, on));
    });
    kind.set_sensitive(p.id != 0);
    b.append(&row("Account type", &kind, "Administrators can install software and manage other accounts."));

    let (a, r2, name) = (app.clone(), r.clone(), p.name.clone());
    let shells: Vec<(String, String)> = d.shells.iter().map(|s| (s.clone(), s.rsplit('/').next().unwrap_or(s).to_owned())).collect();
    // The same shell may be written as /bin/bash or /usr/bin/bash
    let same_name = d.shells.iter().find(|s| s.rsplit('/').next() == p.shell.rsplit('/').next()).unwrap_or(&p.shell);
    b.append(&row("Shell", &menu(&shells, same_name, move |v| {
        let (name, v) = (name.clone(), v.to_owned());
        act(&a, Some(&r2), ASKING, "Applies at the next login", move || set_shell(&name, &v));
    }), "The program that runs in terminals. Install fish or zsh to see them here."));

    let a = app.clone();
    let auto = button("Open SDDM Studio", move || begin(&a, start(&["sddm-studio"])));
    b.append(&row("Automatic login", &auto, "Under Login. Skips the password when the computer starts."));
    b.append(&row("Home folder", &value(&p.home, "hint"), &format!("User ID {}", p.id)));

    if !d.groups.is_empty() {
        b.append(&heading("Groups and permissions"));
    }
    for (group, about) in &d.groups {
        let (a, r2, name, g) = (app.clone(), r.clone(), p.name.clone(), group.clone());
        b.append(&row(group, &switch(p.groups.contains(group), move |on| {
            let (name, g) = (name.clone(), g.clone());
            act(&a, Some(&r2), ASKING, "Applies at the next login", move || set_group(&name, &g, on));
        }), about));
    }
    if p.me {
        return;
    }

    b.append(&heading("Access"));
    if p.online {
        let (a, r2, name) = (app.clone(), r.clone(), p.name.clone());
        b.append(&row("Logged in now", &button("Sign out…", move || {
            let (a2, r3, n) = (a.clone(), r2.clone(), name.clone());
            sure(&a.ui.window, &format!("Sign {name} out? Their open programs close and unsaved work is lost."), "Sign out", move || act(&a2, Some(&r3), ASKING, "Signed out", move || sign_out(&n)));
        }), ""));
    }
    let block = does("Block", ASKING, "The account can't log in any more", |n| set_blocked(n, true));
    let allow = does("Allow", ASKING, "The account can log in again", |n| set_blocked(n, false));
    b.append(&row("Logging in", &beside(&[block.upcast_ref(), allow.upcast_ref()]), "Blocking keeps the account and its files, but nobody can log in to it."));
    let (a, r2, name) = (app.clone(), r.clone(), p.name.clone());
    b.append(&row("Remove this account", &button("Remove…", move || {
        let (a2, r3, n) = (a.clone(), r2.clone(), name.clone());
        dialog(&a.ui.window, &format!("Remove the account {name}?"), &format!("Deleting the files erases everything in the home folder of {name}. This can't be undone."),
            &["Cancel", "Remove and delete files", "Remove, keep files"], 2, move |i| {
                if i > 0 {
                    act(&a2, Some(&r3), ASKING, "The account was removed", move || remove_person(&n, i == 1));
                }
            });
    }), ""));
}
fn choose_picture(app: &Rc<App>, name: &str, me: bool) {
    let (a, name) = (app.clone(), name.to_owned());
    choose_file(&app.ui.window, "Choose a picture", "Pictures", PICTURES, &pictures_folder(), move |path| {
        act(&a, None, ASKING, "The picture was changed", move || {
            if me {
                std::fs::copy(&path, home().join(".face")).map_err(|e| e.to_string())?;
            }
            // The login screen can't read home folders, so it gets a copy.
            if crate::sddm::helper_installed() {
                crate::sddm::call_helper(&[crate::sddm::face_request(&name, &path)?])?;
            } else if !me {
                return Err("This needs SDDM Studio, which isn't installed.".into());
            }
            Ok(())
        });
    });
}
fn draw_clock(app: &Rc<App>, b: &gtk::Box, d: &Clock, r: &Refresh) {
    let (a, r2) = (app.clone(), r.clone());
    b.append(&row("Set the time automatically", &switch(d.auto, move |on| act(&a, Some(&r2), "Working…", "", move || set_auto_time(on))), ""));
    if !d.auto {
        let (a, r2) = (app.clone(), r.clone());
        b.append(&row("Time", &button("Set…", move || {
            let (a2, r3) = (a.clone(), r2.clone());
            ask(&a.ui.window, "Set the time", "Date and time, like 2026-12-25 21:30", "", false, move |text| act(&a2, Some(&r3), "Working…", "Saved", move || set_time(text.trim())));
        }), ""));
    }
    let (a, r2) = (app.clone(), r.clone());
    b.append(&row("Time zone", &menu(&same(d.zones.clone()), &d.zone, move |z| {
        let z = z.to_owned();
        act(&a, Some(&r2), "Working…", "Saved", move || set_zone(&z));
    }), "Open the list and type a city."));
    let a = app.clone();
    b.append(&row("Clock format on the bar", &button("Open Waybar settings", move || a.ui.go("Waybar")), ""));
}
fn draw_language(app: &Rc<App>, b: &gtk::Box, d: &Language, r: &Refresh) {
    if d.ready.is_empty() {
        b.append(&label("No languages are set up yet. Add one below.", ""));
    } else {
        let formats = if d.formats.is_empty() { d.lang.clone() } else { d.formats.clone() };
        let (a, r2, f) = (app.clone(), r.clone(), d.formats.clone());
        b.append(&row("Language", &menu(&same(d.ready.clone()), &d.lang, move |l| {
            let (l, f) = (l.to_owned(), f.clone());
            act(&a, Some(&r2), "Working…", "Log in again to see it", move || set_language(&l, &f));
        }), ""));
        let (a, r2, l) = (app.clone(), r.clone(), d.lang.clone());
        b.append(&row("Formats", &menu(&same(d.ready.clone()), &formats, move |f| {
            let (l, f) = (if l.is_empty() { f.to_owned() } else { l.clone() }, f.to_owned());
            act(&a, Some(&r2), "Working…", "Log in again to see it", move || set_language(&l, &f));
        }), "Dates, numbers, money and paper size."));
    }
    if !d.available.is_empty() {
        let (a, r2) = (app.clone(), r.clone());
        b.append(&row("Add a language", &menu(&same(d.available.clone()), "", move |l| {
            if !l.is_empty() {
                let l = l.to_owned();
                act(&a, Some(&r2), "Building the language…", "The language was added", move || add_language(&l));
            }
        }), "Open the list and type a code, for example hi_IN or ta_IN."));
    }
    let field = entry(&d.layout, "us", 140, |_| {});
    let (a, r2, f, v) = (app.clone(), r.clone(), field.clone(), d.variant.clone());
    let apply = button("Apply", move || {
        let (l, v) = (f.text().trim().to_owned(), v.clone());
        act(&a, Some(&r2), "Working…", "Saved", move || set_system_layout(&l, &v));
    });
    b.append(&row("Keyboard layout of the login screen", &beside(&[field.upcast_ref(), apply.upcast_ref()]), "Codes such as us or us,in. The desktop has its own setting under Keyboard."));
}
fn draw_storage(app: &Rc<App>, b: &gtk::Box, d: &Storage, r: &Refresh) {
    for x in &d.drives {
        let mounted = !x.mounts.is_empty();
        let space = if x.total > 0 { format!("{} free of {}", human(x.total.saturating_sub(x.used)), human(x.total)) } else { human(x.size) };
        let place = x.mounts.iter().min_by_key(|m| m.len()).cloned();
        let facts = format!("{}, {}, {space}", place.as_deref().unwrap_or("Not mounted"), x.fs);
        let line = gtk::Box::builder().spacing(10).build();
        if x.total > 0 {
            line.append(&meter(x.used as f64 / x.total as f64));
        }
        if let Some(place) = place {
            let a = app.clone();
            line.append(&button("Open", move || begin(&a, start(&["xdg-open", &place]))));
        }
        if x.removable {
            let (a, r2, path) = (app.clone(), r.clone(), x.path.clone());
            let (text, verb, after) = if mounted { ("Eject", "unmount", "Safe to remove") } else { ("Mount", "mount", "Mounted") };
            line.append(&button(text, move || {
                let path = path.clone();
                act(&a, Some(&r2), "Working…", after, move || done(run_long(&["udisksctl", verb, "-b", &path])));
            }));
        }
        b.append(&row(&x.name, &line, &facts));
    }
    b.append(&heading("Free up space"));
    let (a, r2) = (app.clone(), r.clone());
    b.append(&row("Trash", &button("Empty…", move || {
        let (a2, r3) = (a.clone(), r2.clone());
        sure(&a.ui.window, "Delete everything in the trash? This can't be undone.", "Delete", move || act(&a2, Some(&r3), "Working…", "The trash is empty", || done(run_long(&["gio", "trash", "--empty"]))));
    }), &human(d.trash)));
    if have("paccache") {
        let (a, r2) = (app.clone(), r.clone());
        b.append(&row("Old package files", &button("Clean", move || act(&a, Some(&r2), ASKING, "Cleaned", || done(run_long(&["pkexec", "paccache", "-r"])))),
            &format!("{}. Keeps the last three versions of each package, so you can still go back.", human(d.packages))));
    }
}
fn draw_release(app: &Rc<App>, b: &gtk::Box, d: &Option<String>, r: &Refresh) {
    let tool = root().join("bin/nr-upgrade").display().to_string();
    let line = gtk::Box::builder().spacing(8).build();
    let have = env!("CARGO_PKG_VERSION");
    let (a, notes) = (app.clone(), tool.clone());
    line.append(&button("What's new", move || begin(&a, start(&[notes.as_str(), "notes"]))));
    let Some(new) = d else {
        let (a, r2) = (app.clone(), r.clone());
        line.append(&button("Check now", move || act(&a, Some(&r2), "Checking…", "Checked", || release(true).map(|_| ()))));
        b.append(&row(&format!("niri-arch {have}"), &line, "No newer version found."));
        return;
    };
    let a = app.clone();
    let update = button("Update…", move || begin(&a, terminal(&format!("'{}' install", tool.replace('\'', "'\\''")))));
    update.add_css_class("primary");
    line.append(&update);
    b.append(&row(&format!("niri-arch {new} is available"), &line, &format!("You have {have}. Your settings stay.")));
}
fn draw_updates(app: &Rc<App>, b: &gtk::Box, d: &Updates, r: &Refresh) {
    let n = d.list.len();
    let line = gtk::Box::builder().spacing(8).build();
    let (a, r2) = (app.clone(), r.clone());
    line.append(&button("Check again", move || {
        a.ui.status.set_text("Checking…");
        let (a2, r3) = (a.clone(), r2.clone());
        act(&a2, Some(&r3), "Checking…", "", || Ok(()));
    }));
    if n > 0 {
        let (a, command) = (app.clone(), d.command.clone());
        let update = button("Update now", move || begin(&a, terminal(&command)));
        update.add_css_class("primary");
        line.append(&update);
    }
    let title = match n { 0 => "All packages are up to date".into(), 1 => "1 package update available".into(), _ => format!("{n} package updates available") };
    b.append(&row(&title, &line, &if d.last.is_empty() { String::new() } else { format!("Last updated {}", d.last) }));
    if n > 0 {
        b.append(&label("Read archlinux.org/news before a large update. It lists the few that need manual steps.", "hint"));
    }
    for (name, old, new) in d.list.iter().take(200) {
        b.append(&row(name, &value(&format!("{old}  →  {new}"), "hint"), ""));
    }
}
fn draw_privacy(app: &Rc<App>, b: &gtk::Box, d: &Privacy, r: &Refresh) {
    if let Some(on) = d.recent {
        let a = app.clone();
        b.append(&row("Remember recent files", &switch(on, move |on| put(&a, None, PRIVACY, "remember-recent-files", on.to_string())), ""));
    }
    let a = app.clone();
    b.append(&row("Recent files list", &button("Clear", move || act(&a, None, "", "Cleared", clear_recent)), ""));
    if let Some(n) = d.clips {
        let (a, r2) = (app.clone(), r.clone());
        b.append(&row("Clipboard history", &button("Clear…", move || {
            let (a2, r3) = (a.clone(), r2.clone());
            sure(&a.ui.window, "Delete the whole clipboard history?", "Delete", move || act(&a2, Some(&r3), "", "Cleared", || done(run(&["cliphist", "wipe"]))));
        }), &format!("{n} entries")));
    }
    let (a, r2) = (app.clone(), r.clone());
    match d.firewall {
        Some(on) => b.append(&row("Firewall", &switch(on, move |on| act(&a, Some(&r2), ASKING, "Saved", move || set_firewall(on))), "Blocks incoming connections that you haven't allowed.")),
        None => b.append(&row("Firewall", &button("Install ufw", move || begin(&a, terminal("sudo pacman -S --needed ufw"))), "Not installed.")),
    }
}
fn draw_access(app: &Rc<App>, b: &gtk::Box, d: &Option<Access>, r: &Refresh) {
    let Some(d) = d else { return need(app, b, "The settings store for apps isn't installed.", "gsettings-desktop-schemas") };
    let a = app.clone();
    b.append(&row("Larger text", &slider((d.scale * 100.0).round() as i32, 80, 200, move |p| soft(&a, move || gset(FACE, "text-scaling-factor", &format!("{:.2}", p as f64 / 100.0)))), "In apps made with GTK."));
    let toggle = |now: bool, schema: &'static str, key: &'static str, flip: bool| {
        let a = app.clone();
        switch(now != flip, move |on| put(&a, None, schema, key, (on != flip).to_string()))
    };
    b.append(&row("Reduce motion in apps", &toggle(d.motion, FACE, "enable-animations", true), "Desktop animations are under Effects."));
    if let Some(on) = d.contrast {
        b.append(&row("High contrast", &toggle(on, A11Y, "high-contrast", false), ""));
    }
    b.append(&row("Always show scroll bars", &toggle(d.thin_bars, FACE, "overlay-scrolling", true), ""));
    let (a, r2) = (app.clone(), r.clone());
    if d.orca {
        b.append(&row("Screen reader", &switch(d.reader, move |on| act(&a, Some(&r2), "", "", move || set_reader(on))), "Reads the screen aloud with Orca."));
    } else {
        b.append(&row("Screen reader", &button("Install Orca", move || begin(&a, terminal("sudo pacman -S --needed orca"))), "Reads the screen aloud."));
    }
    for (name, text, page) in [("Larger cursor", "Open cursor settings", "Mouse and touchpad"), ("Slower key repeat", "Open keyboard settings", "Keyboard")] {
        let a = app.clone();
        b.append(&row(name, &button(text, move || a.ui.go(page)), ""));
    }
}
fn popup(app: &Rc<App>, b: &gtk::Box) {
    let open = |page: &'static str| {
        let a = app.clone();
        button("Open", move || begin(&a, start(&[home().join(".local/bin/desktop-panel").as_os_str(), "--page".as_ref(), page.as_ref()])))
    };
    b.append(&row("Weather city", &open("Weather"), "Until you choose one, no weather is fetched."));
    b.append(&row("Calendar", &open("Calendar"), "Clicking the clock on the bar opens it too."));
    b.append(&row("Alarms and timer", &open("Alarms"), ""));
}
fn login(app: &Rc<App>, b: &gtk::Box) {
    if have("sddm-studio") {
        b.append(&label("The login screen has its own app, because its settings belong to the whole computer.", ""));
        let a = app.clone();
        b.append(&below(&[button("Open SDDM Studio", move || begin(&a, start(&["sddm-studio"]))).upcast_ref()]));
    } else {
        b.append(&label("SDDM Studio isn't installed. Run install.sh without --no-sddm to add it.", ""));
    }
}
fn draw_about(app: &Rc<App>, b: &gtk::Box, d: &About, r: &Refresh) {
    let head = gtk::Box::builder().spacing(20).build();
    head.add_css_class("card");
    let icons = gtk::IconTheme::for_display(&gtk::prelude::WidgetExt::display(b));
    let known = d.logos.iter().find(|l| icons.has_icon(l));
    head.append(&gtk::Image::builder().icon_name(known.map(String::as_str).unwrap_or("computer-symbolic")).pixel_size(72).margin_top(12).margin_bottom(12).build());
    let words = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).valign(gtk::Align::Center).hexpand(true).build();
    words.append(&label(&d.distro, "name"));
    if !d.tagline.is_empty() {
        words.append(&label(&d.tagline, "hint"));
    }
    let links = gtk::Box::builder().spacing(4).margin_top(4).build();
    for (title, address) in &d.links {
        let (a, address) = (app.clone(), address.clone());
        let link = flat(title, move || begin(&a, start(&["xdg-open", &address])));
        links.append(&link);
    }
    words.append(&links);
    head.append(&words);
    b.append(&head);

    let (a, r2, host) = (app.clone(), r.clone(), d.host.clone());
    let change = button("Change…", move || {
        let (a2, r3, old) = (a.clone(), r2.clone(), host.clone());
        ask(&a.ui.window, "Computer name", "New name, with letters, digits and hyphens", &host, false, move |name| {
            if name != old {
                act(&a2, Some(&r3), "Working…", "Saved", move || set_host(name.trim()));
            }
        });
    });
    b.append(&row("Computer name", &beside(&[value(&d.host, "").upcast_ref(), change.upcast_ref()]), "How this computer appears on the network."));
    let mut all = String::new();
    for (title, rows) in &d.sections {
        b.append(&heading(title));
        for (name, text) in rows {
            b.append(&row(name, &value(text, ""), ""));
            all += &format!("{name}: {}\n", text.replace('\n', ", "));
        }
    }
    let a = app.clone();
    b.append(&below(&[button("Copy all of this", move || {
        a.ui.window.clipboard().set_text(&all);
        a.ui.status.set_text("Copied");
    }).upcast_ref()]));
}
