//! What one monitor shows while the computer is locked. Laid out like the login theme's Main.qml.
use crate::look::{self, Side, Style};
use crate::pam;
use gtk::prelude::*;
use gtk::{gdk, gio, glib, gsk, pango};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;
use studio::system::{quiet, run};

const MOVE: f64 = 420.0;
const FADE: f64 = 260.0;
/// After this time without a key, the password is cleared
const IDLE: u32 = 60;

pub struct Shared {
    pub style: Style,
    pub user: String,
    pub real: String,
    /// Codes such as us, in. More than one shows the button
    pub layouts: Vec<String>,
    pub unlock: Box<dyn Fn()>,
}

pub struct Screen {
    pub window: gtk::Window,
    shared: Rc<Shared>,
    u: f64,
    size: (f64, f64),
    stage: gtk::Fixed,
    clock: gtk::Label,
    date: gtk::Label,
    hint: gtk::Label,
    panel: gtk::Box,
    controls: gtk::Box,
    entry: gtk::Entry,
    go: gtk::Button,
    message: gtk::Label,
    open: Cell<bool>,
    busy: Cell<bool>,
    /// 0 only the clock, 1 with the panel
    progress: Cell<f64>,
    fade: Cell<f64>,
    shake: Cell<f64>,
    turn: Cell<u32>,
    touched: Cell<u32>,
}

/// Line icons on a 24x24 grid, the same as in the login theme
fn icon(name: &str, size: f64) -> gtk::DrawingArea {
    let path = match name {
        "power" => "M12 3 L12 12 M6.6 6.6 A8 8 0 1 0 17.4 6.6",
        "restart" => "M20 12 A8 8 0 1 1 17.4 6.1 M20 3 L20 8 L15 8",
        "sleep" => "M20 14 A8.5 8.5 0 1 1 10 4 A6.8 6.8 0 0 0 20 14",
        "arrow" => "M5 12 L19 12 M13 6 L19 12 L13 18",
        "user" => "M12 12 A4 4 0 1 0 12 4 A4 4 0 1 0 12 12 M4.5 20 A7.5 6 0 0 1 19.5 20",
        "eye" => "M2.5 12 Q12 1.5 21.5 12 Q12 22.5 2.5 12 M12 15 A3 3 0 1 0 12 9 A3 3 0 1 0 12 15",
        "eyeOff" => "M2.5 12 Q12 1.5 21.5 12 Q12 22.5 2.5 12 M4 20 L20 4",
        _ => "M3 6 L21 6 L21 18 L3 18 Z M7 10 L7.01 10 M12 10 L12.01 10 M17 10 L17.01 10 M8 14 L16 14",
    };
    let area = gtk::DrawingArea::builder().content_width(size.round() as i32).content_height(size.round() as i32).halign(gtk::Align::Center).valign(gtk::Align::Center).build();
    let path = gsk::Path::parse(path).ok();
    area.set_draw_func(move |area, cr, w, _| {
        let Some(path) = &path else { return };
        let c = area.color();
        cr.scale(w as f64 / 24.0, w as f64 / 24.0);
        cr.set_source_rgba(c.red().into(), c.green().into(), c.blue().into(), c.alpha().into());
        cr.set_line_width(1.9);
        cr.set_line_cap(gtk::cairo::LineCap::Round);
        cr.set_line_join(gtk::cairo::LineJoin::Round);
        path.to_cairo(cr);
        let _ = cr.stroke();
    });
    area
}
fn button(name: &str, size: f64, class: &str, what: &str) -> gtk::Button {
    let b = gtk::Button::builder().child(&icon(name, size)).focus_on_click(false).valign(gtk::Align::Center).build();
    b.update_property(&[gtk::accessible::Property::Label(what)]);
    if !class.is_empty() {
        b.add_css_class(class);
    }
    b
}
fn label(class: &str) -> gtk::Label {
    gtk::Label::builder().css_classes([class]).xalign(0.0).build()
}
fn ease(t: f64) -> f64 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}
fn between(a: f64, b: f64, p: f64) -> f64 {
    a + (b - a) * p
}

impl Screen {
    /// Fill the window for a monitor of this size
    pub fn new(window: gtk::Window, number: usize, monitor: &gdk::Monitor, shared: &Rc<Shared>) -> Rc<Screen> {
        let style = &shared.style;
        let area = monitor.geometry();
        let (w, h) = (area.width().max(1), area.height().max(1));
        let u = (w as f64 / 1920.0).min(h as f64 / 1080.0).max(0.7) * style.scale;
        let name = format!("lock{number}");
        window.set_widget_name(&name);
        let css = gtk::CssProvider::new();
        css.load_from_string(&style.css(&name, u));
        gtk::style_context_add_provider_for_display(&RootExt::display(&window), &css, gtk::STYLE_PROVIDER_PRIORITY_USER + 2);

        let scale = monitor.scale().max(1.0);
        let (sharp, blurred) = look::pictures(style, (w as f64 * scale).round() as i32, (h as f64 * scale).round() as i32);
        let picture = |t: Option<gdk::Texture>, class: &str| gtk::Picture::builder().paintable(&t.map(|t| t.upcast::<gdk::Paintable>()).unwrap_or_else(|| gdk::Paintable::new_empty(1, 1))).content_fit(gtk::ContentFit::Cover).can_shrink(true).css_classes([class]).hexpand(true).vexpand(true).build();
        let layers = gtk::Overlay::builder().child(&picture(sharp, "sharp")).build();
        if blurred.is_some() {
            layers.add_overlay(&picture(blurred, "blur"));
        }
        layers.add_overlay(&gtk::Box::builder().css_classes(["dim"]).build());
        let stage = gtk::Fixed::new();
        layers.add_overlay(&stage);
        window.set_child(Some(&layers));

        // Clock
        let (clock, date, hint) = (label("clock"), label("date"), label("hint"));
        hint.set_text("Press any key to unlock");
        for l in [&clock, &date, &hint] {
            stage.put(l, 0.0, 0.0);
        }

        // Panel
        let gap = (14.0 * u).round() as i32;
        let panel = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(gap).css_classes(["panel"]).width_request((430.0 * u).round() as i32).build();
        if style.avatar {
            let size = (104.0 * u).round() as i32;
            let face = gtk::Box::builder().css_classes(["face"]).overflow(gtk::Overflow::Hidden).halign(gtk::Align::Start).valign(gtk::Align::Start).width_request(size).height_request(size).build();
            match look::face(&shared.user) {
                Some(t) => face.append(&gtk::Picture::builder().paintable(&t).content_fit(gtk::ContentFit::Cover).can_shrink(true).width_request(size).height_request(size).build()),
                None => {
                    let i = icon("user", 52.0 * u);
                    i.set_hexpand(true);
                    face.append(&i);
                }
            }
            panel.append(&face);
        }
        let names = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing((2.0 * u).round() as i32).build();
        if !style.greeting.is_empty() {
            let l = label("greeting");
            l.set_text(&style.greeting);
            names.append(&l);
        }
        let who = label("name");
        who.set_text(&shared.real);
        who.set_ellipsize(pango::EllipsizeMode::End);
        names.append(&who);
        panel.append(&names);

        // The buffer keeps the password out of memory that could be written to disk
        let entry = gtk::Entry::builder().buffer(&gtk::PasswordEntryBuffer::new()).visibility(false).invisible_char('●' as u32).input_purpose(gtk::InputPurpose::Password).placeholder_text("Password").hexpand(true).build();
        entry.update_property(&[gtk::accessible::Property::Label("Password")]);
        let peek = button("eye", 17.0 * u, "peek", "Show password");
        peek.set_visible(false);
        let go = button("arrow", 20.0 * u, "go", "Unlock");
        go.set_halign(gtk::Align::End);
        peek.set_halign(gtk::Align::End);
        let field = gtk::Overlay::builder().child(&entry).build();
        field.add_overlay(&go);
        field.add_overlay(&peek);
        panel.append(&field);
        let message = label("message");
        message.set_wrap(true);
        message.set_wrap_mode(pango::WrapMode::WordChar);
        message.set_natural_wrap_mode(gtk::NaturalWrapMode::None);
        // Long messages must not make the panel wider
        message.set_max_width_chars(1);
        message.set_hexpand(true);
        message.set_accessible_role(gtk::AccessibleRole::Alert);
        panel.append(&message);
        stage.put(&panel, 0.0, 0.0);

        // Corner
        let controls = gtk::Box::builder().spacing((2.0 * u).round() as i32).css_classes(["controls"]).build();
        stage.put(&controls, 0.0, 0.0);

        let screen = Rc::new(Screen {
            window, shared: shared.clone(), u, size: (w as f64, h as f64), stage, clock, date, hint, panel, controls, entry, go, message,
            open: Cell::new(false), busy: Cell::new(false), progress: Cell::new(0.0), fade: Cell::new(0.0), shake: Cell::new(0.0), turn: Cell::new(0), touched: Cell::new(0),
        });
        screen.corner();
        screen.connect(&peek);
        screen.tick();
        screen.place();
        if !style.clock_first {
            screen.reveal();
        }
        screen
    }

    fn corner(self: &Rc<Self>) {
        let style = &self.shared.style;
        let size = 19.0 * self.u;
        if style.layout && self.shared.layouts.len() > 1 {
            let b = button("keyboard", size, "worded", "Keyboard layout");
            let line = gtk::Box::builder().spacing((9.0 * self.u).round() as i32).build();
            let code = gtk::Label::new(None);
            line.append(&icon("keyboard", size));
            line.append(&code);
            b.set_child(Some(&line));
            let codes = self.shared.layouts.clone();
            let show = move || {
                let now: serde_json::Value = serde_json::from_str(&quiet(&["niri", "msg", "--json", "keyboard-layouts"])).unwrap_or_default();
                code.set_text(&codes.get(now["current_idx"].as_u64().unwrap_or(0) as usize).cloned().unwrap_or_default());
            };
            show();
            b.connect_clicked(move |_| {
                quiet(&["niri", "msg", "action", "switch-layout", "next"]);
                show();
            });
            self.controls.append(&b);
        }
        if style.power {
            for (name, what, command) in [("sleep", "Sleep", "suspend"), ("restart", "Restart", "reboot"), ("power", "Shut down", "poweroff")] {
                let b = button(name, size, "", what);
                let me = Rc::downgrade(self);
                let sure = Rc::new(Cell::new(false));
                let turn = Rc::new(Cell::new(0));
                b.connect_clicked(move |b| {
                    let Some(me) = me.upgrade() else { return };
                    // Work may still be open behind the lock screen, so these two ask once more
                    if command != "suspend" && !sure.get() {
                        sure.set(true);
                        b.add_css_class("worded");
                        b.set_child(Some(&gtk::Label::new(Some(&format!("{what}? Click again")))));
                        me.place();
                    } else {
                        let result = run(&["systemctl", "--no-ask-password", command]);
                        if let Err(e) = result {
                            me.say(&e, true);
                        }
                        sure.set(false);
                    }
                    // Forget the first click after a while
                    turn.set(turn.get() + 1);
                    let (mine, turn, b, me, sure) = (turn.get(), turn.clone(), b.clone(), Rc::downgrade(&me), sure.clone());
                    glib::timeout_add_local_once(Duration::from_secs(4), move || if turn.get() == mine {
                        sure.set(false);
                        b.remove_css_class("worded");
                        b.set_child(Some(&icon(name, size)));
                        if let Some(me) = me.upgrade() { me.place() }
                    });
                });
                self.controls.append(&b);
            }
        }
        self.controls.set_visible(self.controls.first_child().is_some());
    }

    fn connect(self: &Rc<Self>, peek: &gtk::Button) {
        let me = Rc::downgrade(self);
        let entry = self.entry.clone();
        let see = move |b: &gtk::Button, on: bool| {
            entry.set_visibility(on);
            b.set_child(Some(&icon(if on { "eyeOff" } else { "eye" }, b.width().max(1) as f64 * 0.45)));
            b.update_property(&[gtk::accessible::Property::Label(if on { "Hide password" } else { "Show password" })]);
        };
        let see2 = see.clone();
        peek.connect_clicked(move |b| if let Some(me) = me.upgrade() { see(b, !gtk::prelude::EntryExt::is_visible(&me.entry)) });
        let (me, eye) = (Rc::downgrade(self), peek.clone());
        self.entry.connect_changed(move |e| {
            let empty = e.text_length() == 0;
            eye.set_visible(!empty);
            if empty && gtk::prelude::EntryExt::is_visible(e) {
                see2(&eye, false);
            }
            if let Some(me) = me.upgrade() {
                me.touched.set(0);
                if !empty && !me.busy.get() {
                    me.say("", false);
                }
            }
        });
        let me = Rc::downgrade(self);
        self.entry.connect_activate(move |_| if let Some(me) = me.upgrade() { me.submit() });
        let me = Rc::downgrade(self);
        self.go.connect_clicked(move |_| if let Some(me) = me.upgrade() { me.submit() });

        let keys = gtk::EventControllerKey::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
        let me = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, state| me.upgrade().map_or(glib::Propagation::Proceed, |me| me.key(key, state)));
        self.window.add_controller(keys);
        let menu = gtk::GestureClick::builder().button(3).propagation_phase(gtk::PropagationPhase::Capture).build();
        menu.connect_pressed(|g, _, _, _| { g.set_state(gtk::EventSequenceState::Claimed); });
        self.window.add_controller(menu);
        let click = gtk::GestureClick::new();
        let me = Rc::downgrade(self);
        click.connect_pressed(move |_, _, _, _| if let Some(me) = me.upgrade() { me.reveal() });
        self.window.add_controller(click);

        if let Some(board) = RootExt::display(&self.window).default_seat().and_then(|s| s.keyboard()) {
            let me = Rc::downgrade(self);
            board.connect_caps_lock_state_notify(move |_| if let Some(me) = me.upgrade() { me.say(&me.message_now(), me.message.has_css_class("bad")) });
        }
        let me = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_secs(1), move || {
            let Some(me) = me.upgrade() else { return glib::ControlFlow::Break };
            me.tick();
            me.touched.set(me.touched.get() + 1);
            if me.touched.get() >= IDLE && me.open.get() && !me.busy.get() {
                me.close();
            }
            glib::ControlFlow::Continue
        });
    }

    fn key(&self, key: gdk::Key, state: gdk::ModifierType) -> glib::Propagation {
        use gdk::Key as K;
        self.touched.set(0);
        // Menus are windows of their own, and a locked screen has no place for them
        if matches!(key, K::Menu | K::F10) || (state.contains(gdk::ModifierType::CONTROL_MASK) && matches!(key, K::period | K::semicolon)) {
            return glib::Propagation::Stop;
        }
        if key == K::Escape {
            self.close();
            return glib::Propagation::Stop;
        }
        let typed = key.to_unicode().filter(|c| !c.is_control() && *c != ' ' && !state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SUPER_MASK));
        let modifier = matches!(key, K::Shift_L | K::Shift_R | K::Control_L | K::Control_R | K::Alt_L | K::Alt_R | K::Super_L | K::Super_R | K::Meta_L | K::Meta_R | K::Caps_Lock | K::Num_Lock | K::ISO_Level3_Shift);
        if modifier || (self.open.get() && self.entry.focus_child().is_some()) {
            return glib::Propagation::Proceed;
        }
        let was = self.open.get();
        if was && typed.is_none() {
            return glib::Propagation::Proceed; // Tab and Return on a button
        }
        self.reveal();
        // The first letter already belongs to the password
        if let Some(c) = typed.filter(|_| !self.busy.get()) {
            let mut end = -1;
            self.entry.insert_text(&c.to_string(), &mut end);
            self.entry.set_position(-1);
        }
        glib::Propagation::Stop
    }

    fn reveal(&self) {
        self.touched.set(0);
        if !self.open.replace(true) {
            self.window.add_css_class("open");
            self.controls.set_can_target(true);
            self.panel.set_can_target(true);
            self.entry.set_can_focus(true);
            self.animate();
        }
        self.entry.grab_focus_without_selecting();
    }
    /// Back to the clock, without what was typed
    pub fn close(&self) {
        if self.busy.get() {
            return;
        }
        self.entry.set_text("");
        self.say("", false);
        if self.shared.style.clock_first && self.open.replace(false) {
            self.window.remove_css_class("open");
            self.controls.set_can_target(false);
            self.panel.set_can_target(false);
            GtkWindowExt::set_focus(&self.window, gtk::Widget::NONE);
            self.animate();
        }
    }

    fn message_now(&self) -> String {
        if self.message.has_css_class("plain") { String::new() } else { self.message.text().into() }
    }
    fn say(&self, text: &str, bad: bool) {
        let caps = RootExt::display(&self.window).default_seat().and_then(|s| s.keyboard()).is_some_and(|k| k.is_caps_locked());
        let (text, bad) = if text.is_empty() && caps { ("Caps Lock is on", false) } else { (text, bad) };
        self.message.set_text(text);
        for (class, on) in [("bad", bad), ("plain", !bad)] {
            if on { self.message.add_css_class(class) } else { self.message.remove_css_class(class) }
        }
        self.place();
    }

    fn submit(self: &Rc<Self>) {
        let password = self.entry.text();
        if self.busy.get() || password.is_empty() {
            return;
        }
        self.busy.set(true);
        self.entry.set_sensitive(false);
        self.go.set_sensitive(false);
        self.say("Checking…", false);
        let (me, user, password) = (self.clone(), self.shared.user.clone(), password.to_string());
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || pam::check(&user, password)).await.unwrap_or_else(|_| Err("The password couldn't be checked. Try again.".into()));
            me.busy.set(false);
            match result {
                Ok(()) => (me.shared.unlock)(),
                Err(why) => {
                    me.entry.set_text("");
                    me.entry.set_sensitive(true);
                    me.go.set_sensitive(true);
                    me.say(&why, true);
                    me.entry.grab_focus_without_selecting();
                    me.shaking();
                }
            }
        });
    }

    fn tick(&self) {
        let Ok(now) = glib::DateTime::now_local() else { return };
        let (clock, date) = (look::when(&self.shared.style.clock, &now), look::when(&self.shared.style.date, &now));
        if self.clock.text() != clock || self.date.text() != date {
            self.clock.set_text(&clock);
            self.date.set_text(&date);
            self.place();
        }
    }

    fn frames(self: &Screen, length: f64, step: impl Fn(&Screen, f64) + 'static) -> Option<()> {
        let me = SCREENS.with_borrow(|all| all.iter().find(|s| std::ptr::eq(Rc::as_ptr(s), self)).map(Rc::downgrade))?;
        let first = Cell::new(None);
        self.stage.add_tick_callback(move |_, clock| {
            let Some(me) = me.upgrade() else { return glib::ControlFlow::Break };
            let now = clock.frame_time() as f64 / 1000.0;
            let start = first.get().unwrap_or(now);
            first.set(Some(start));
            step(&me, now - start);
            me.place();
            if now - start >= length { glib::ControlFlow::Break } else { glib::ControlFlow::Continue }
        });
        Some(())
    }
    fn animate(&self) {
        let turn = self.turn.get() + 1;
        self.turn.set(turn);
        let to = if self.open.get() { 1.0 } else { 0.0 };
        let (from, fade) = (self.progress.get(), self.fade.get());
        let moving = gtk::Settings::default().is_none_or(|s| s.is_gtk_enable_animations());
        let started = moving && self.frames(MOVE, move |me, t| if me.turn.get() == turn {
            me.progress.set(between(from, to, ease(t / MOVE)));
            me.fade.set(between(fade, to, (t / FADE).min(1.0)));
        }).is_some();
        if !started {
            self.progress.set(to);
            self.fade.set(to);
            self.place();
        }
    }
    fn shaking(&self) {
        let u = self.u;
        if !gtk::Settings::default().is_none_or(|s| s.is_gtk_enable_animations()) {
            return;
        }
        self.frames(260.0, move |me, t| {
            let stops = [(0.0, 0.0), (50.0, -12.0), (130.0, 12.0), (200.0, -6.0), (260.0, 0.0)];
            let x = stops.windows(2).find(|s| t < s[1].0).map_or(0.0, |s| between(s[0].1, s[1].1, (t - s[0].0) / (s[1].0 - s[0].0)));
            me.shake.set(x * u);
        });
    }

    fn place(&self) {
        let (u, (w, h), p) = (self.u, self.size, self.progress.get());
        let side = self.shared.style.side;
        let natural = |x: &gtk::Widget| x.preferred_size().1;
        // The clock gets smaller only above a panel in the middle
        let shrink = if side == Side::Center { p } else { 0.0 };
        let font = |l: &gtk::Label, size: f64, bold: bool| {
            let list = pango::AttrList::new();
            list.insert(pango::AttrSize::new_size_absolute((size * u * pango::SCALE as f64) as i32));
            if bold {
                list.insert(pango::AttrInt::new_weight(pango::Weight::Semibold));
                list.insert(pango::AttrInt::new_letter_spacing((-4.0 * u * pango::SCALE as f64) as i32));
                list.insert(pango::AttrFontFeatures::new("tnum"));
            }
            if l.attributes().as_ref() != Some(&list) {
                l.set_attributes(Some(&list));
            }
        };
        font(&self.clock, between(148.0, 84.0, shrink), true);
        font(&self.date, between(27.0, 19.0, shrink), false);
        let (cs, ds) = (natural(self.clock.upcast_ref()), natural(self.date.upcast_ref()));
        let (cw, dw) = (cs.width() as f64, ds.width() as f64);
        let (bw, bh) = (cw.max(dw), cs.height() as f64 + ds.height() as f64 - 6.0 * u);

        let (pw, ph) = { let s = natural(self.panel.upcast_ref()); (s.width() as f64, s.height() as f64) };
        let px = match side { Side::Left => 110.0 * u, Side::Center => (w - pw) / 2.0, Side::Right => w - pw - 110.0 * u };
        let py = (h - ph) / 2.0 + if side == Side::Center { 50.0 * u } else { 0.0 };
        self.stage.move_(&self.panel, px + self.shake.get(), py + between(26.0 * u, 0.0, p));
        self.panel.set_opacity(self.fade.get());

        let middle = ((w - bw) / 2.0, h * 0.24);
        let (end, align) = match side {
            Side::Left => ((w - bw - 110.0 * u, h - bh - 110.0 * u), 1.0),
            Side::Center => (((w - bw) / 2.0, ((py - bh) / 2.0).max(24.0 * u)), 0.5),
            Side::Right => ((110.0 * u, h - bh - 110.0 * u), 0.0),
        };
        let (x, y, align) = (between(middle.0, end.0, p), between(middle.1, end.1, p), between(0.5, align, p));
        self.stage.move_(&self.clock, x + (bw - cw) * align, y);
        self.stage.move_(&self.date, x + (bw - dw) * align, y + cs.height() as f64 - 6.0 * u);

        let hint = natural(self.hint.upcast_ref());
        self.stage.move_(&self.hint, (w - hint.width() as f64) / 2.0, h - 64.0 * u - hint.height() as f64);
        let bar = natural(self.controls.upcast_ref());
        self.stage.move_(&self.controls, w - 32.0 * u - bar.width() as f64, 32.0 * u);
        self.controls.set_opacity(self.fade.get());
    }
}

thread_local!(pub static SCREENS: RefCell<Vec<Rc<Screen>>> = RefCell::default());
