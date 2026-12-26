//! The popup of the bar: calendar, clocks, timer, alarms, weather and status.
use crate::calc;
use crate::calendar::{self, date_of, day_of, month_length, on_day, parse_date, parse_time, week_number, weekday, write_date, write_time, Day, Event, Every, Rule};
use crate::clock::{self, day_names, length, seconds, Alarm, Store, Timer};
use crate::settings::{self, Data};
use crate::system::{self, have, home, quiet, root, start};
use crate::ui::*;
use crate::weather::{self, Place, Weather};
use crate::Res;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

pub const APP_ID: &str = "io.github.abijspy.DesktopPanel";
const PAGES: [&str; 7] = ["Calendar", "Clocks", "Timer", "Alarms", "Weather", "Status", "Calculator"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const CSS: &str = r#"
.panel .heading.flush { margin-top: 0; }
.panel-tabs { background: @mantle; padding: 8px; }
.panel-tabs button.tab { padding: 5px 8px; }
.big { font-size: 46px; font-weight: 600; font-feature-settings: "tnum"; }
.mid { font-size: 20px; font-weight: 600; font-feature-settings: "tnum"; }
button.day { background: transparent; border-color: transparent; padding: 0; min-width: 40px; min-height: 40px; font-weight: 500; }
button.day:hover { background: @mantle; border-color: transparent; }
button.day:focus-visible { border-color: @overlay; }
button.day.other { color: @overlay; }
button.day.today { color: @accent; font-weight: 700; }
button.day.chosen { background: @accent; color: @base; }
.dot { font-size: 7px; color: @accent; }
button.day.chosen .dot { color: @base; }
button.pick { padding: 4px 8px; }
button.pick:checked { background: @accent; border-color: @accent; color: @base; }
entry.sum { font-size: 22px; padding: 10px 14px; }
button.key { padding: 9px 0; font-size: 15px; }
button.key.sign { color: @accent; }
button.event { background: @mantle; border-color: @mantle; border-radius: 12px; padding: 8px 12px; font-weight: 500; }
"#;

type Tick = Box<dyn Fn()>;
pub struct Panel {
    window: Win,
    tabs: gtk::Box,
    column: gtk::Box,
    area: gtk::ScrolledWindow,
    page: RefCell<String>,
    settings: Data,
    /// Labels that change with the time
    ticks: RefCell<Vec<Tick>>,
    /// Counts redraws, so late answers for an old page are dropped
    turn: Cell<u32>,
    month: Cell<(i64, i64)>,
    day: Cell<Day>,
}
type P = Rc<Panel>;

fn column(spacing: i32) -> gtk::Box {
    gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(spacing).build()
}
fn middle(text: &str, class: &str) -> gtk::Label {
    let l = label(text, class);
    l.set_xalign(0.5);
    l.set_halign(gtk::Align::Center);
    l
}
fn icon(name: &str, text: &str, action: impl Fn() + 'static) -> gtk::Button {
    let b = gtk::Button::from_icon_name(name);
    b.add_css_class("flat");
    b.set_tooltip_text(Some(text));
    b.connect_clicked(move |_| action());
    b
}
fn strong(text: &str, action: impl Fn() + 'static) -> gtk::Button {
    let b = button(text, action);
    b.add_css_class("primary");
    b
}
fn long_date(day: Day) -> String {
    let (y, m, d) = date_of(day);
    format!("{}, {d} {} {y}", DAYS[weekday(day) as usize], MONTHS[m as usize - 1])
}

impl Panel {
    fn new(app: &gtk::Application) -> P {
        let window = Win::builder().application(app).title("Calendar and status").default_width(545).default_height(680).resizable(false).build();
        window.set_decorated(false);
        window.add_css_class("root");
        let tabs = gtk::Box::builder().spacing(0).build();
        tabs.add_css_class("panel-tabs");
        let body = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).margin_top(16).margin_bottom(18).margin_start(18).margin_end(18).build();
        let area = gtk::ScrolledWindow::builder().child(&body).hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build();
        let all = column(0);
        all.add_css_class("panel");
        all.append(&tabs);
        all.append(&area);
        window.set_child(Some(&all));
        let today = calendar::now().0;
        let (y, m, _) = date_of(today);
        let me = Rc::new(Panel {
            window, tabs, column: body, area, page: RefCell::default(), settings: settings::load(), ticks: RefCell::default(), turn: Cell::new(0),
            month: Cell::new((y, m)), day: Cell::new(today),
        });
        let keys = gtk::EventControllerKey::new();
        let w = me.window.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                w.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        me.window.add_controller(keys);
        // Where the mouse sets the focus, leaving the popup by accident must not close it
        if me.settings.get("focus_mouse") != "true" {
            me.window.connect_is_active_notify(|w| {
                if !w.is_active() {
                    let w = w.clone();
                    glib::timeout_add_local_once(Duration::from_millis(200), move || {
                        let ours = gtk::Window::toplevels().iter::<gtk::Window>().flatten().any(|x| x.is_active());
                        if !ours {
                            w.close();
                        }
                    });
                }
            });
        }
        let p = Rc::downgrade(&me);
        follow_style(move || {
            add_style(CSS);
            if let Some(p) = p.upgrade() { p.draw() }
        });
        let weak = Rc::downgrade(&me);
        glib::timeout_add_local(Duration::from_millis(100), move || {
            let Some(me) = weak.upgrade().filter(|m| m.window.application().is_some()) else { return glib::ControlFlow::Break };
            me.ticks.borrow().iter().for_each(|t| t());
            glib::ControlFlow::Continue
        });
        me
    }
    fn full(&self) -> bool {
        self.settings.get("clock_24") == "true"
    }
    fn go(self: &Rc<Self>, page: &str) {
        *self.page.borrow_mut() = page.to_owned();
        clear(&self.tabs);
        for name in PAGES {
            let me = self.clone();
            let tab = button(name, move || me.go(name));
            tab.add_css_class("tab");
            if name == page {
                tab.add_css_class("current");
                tab.update_state(&[gtk::accessible::State::Selected(Some(true))]);
            }
            self.tabs.append(&tab);
        }
        let space = gtk::Box::builder().hexpand(true).build();
        self.tabs.append(&space);
        let w = self.window.clone();
        self.tabs.append(&icon("window-close-symbolic", "Close (Esc)", move || w.close()));
        self.draw();
        self.area.vadjustment().set_value(0.0);
    }
    /// Empty the page for new content.
    fn fresh(&self) -> &gtk::Box {
        self.turn.set(self.turn.get() + 1);
        self.ticks.borrow_mut().clear();
        GtkWindowExt::set_focus(&self.window, gtk::Widget::NONE);
        clear(&self.column);
        &self.column
    }
    fn draw(self: &Rc<Self>) {
        let b = self.fresh();
        match self.page.borrow().as_str() {
            "Clocks" => self.clocks(b),
            "Timer" => self.timer(b),
            "Alarms" => self.alarms(b),
            "Weather" => self.weather(b),
            "Status" => self.status(b),
            "Calculator" => self.calculator(b),
            _ => self.calendar(b),
        }
    }
    fn tick(&self, action: impl Fn() + 'static) {
        action();
        self.ticks.borrow_mut().push(Box::new(action));
    }
    /// Show a problem, or draw the page again.
    fn after(self: &Rc<Self>, result: Res<()>) {
        match result {
            Ok(()) => self.draw(),
            Err(text) => problem(&self.window, "That didn't work", &text),
        }
    }
    /// Change the stored clocks, alarms and timer.
    fn edit(self: &Rc<Self>, change: impl FnOnce(&mut Store)) {
        self.after(clock::update(change));
    }

    // ---------- calendar ----------
    fn turn_month(self: &Rc<Self>, by: i64) {
        let (y, m) = self.month.get();
        let n = y * 12 + m - 1 + by;
        self.month.set((n.div_euclid(12), n.rem_euclid(12) + 1));
        self.draw();
    }
    fn show_day(self: &Rc<Self>, day: Day) {
        let (y, m, _) = date_of(day);
        self.month.set((y, m));
        self.day.set(day);
        self.draw();
    }
    fn calendar(self: &Rc<Self>, b: &gtk::Box) {
        let events = calendar::load();
        let (today, _) = calendar::now();
        let (y, m) = self.month.get();
        let title = label(&format!("{} {y}", MONTHS[m as usize - 1]), "mid");
        title.set_hexpand(true);
        let (a, c, d) = (self.clone(), self.clone(), self.clone());
        let head = beside(&[
            title.upcast_ref(),
            flat("Today", move || d.show_day(calendar::now().0)).upcast_ref(),
            icon("go-previous-symbolic", "Previous month", move || a.turn_month(-1)).upcast_ref(),
            icon("go-next-symbolic", "Next month", move || c.turn_month(1)).upcast_ref(),
        ]);
        b.append(&head);

        let grid = gtk::Grid::builder().column_homogeneous(true).row_spacing(2).column_spacing(2).build();
        let first_weekday = match self.settings.get("week_start") { "sunday" => 6, "saturday" => 5, _ => 0 };
        let weeks = self.settings.get("week_numbers") == "true";
        let shift = i32::from(weeks);
        for i in 0..7 {
            grid.attach(&middle(&DAYS[(first_weekday + i) as usize % 7][..2], "hint"), i + shift, 0, 1, 1);
        }
        let first = day_of(y, m, 1);
        let start = first - (weekday(first) - first_weekday as i64).rem_euclid(7);
        let rows = (first + month_length(y, m) - start + 6) / 7;
        for i in 0..rows * 7 {
            let day = start + i;
            let (_, dm, dd) = date_of(day);
            let count = on_day(&events, day).len();
            let inside = column(0);
            inside.set_valign(gtk::Align::Center);
            inside.append(&middle(&dd.to_string(), ""));
            inside.append(&middle(&"●".repeat(count.min(3)), "dot"));
            let me = self.clone();
            let one = gtk::Button::builder().child(&inside).build();
            one.connect_clicked(move |_| me.show_day(day));
            one.add_css_class("day");
            for (class, on) in [("other", dm != m), ("today", day == today), ("chosen", day == self.day.get())] {
                if on {
                    one.add_css_class(class);
                }
            }
            let said = match count { 0 => String::new(), 1 => ", 1 event".into(), n => format!(", {n} events") };
            one.update_property(&[gtk::accessible::Property::Label(&format!("{}{said}", long_date(day)))]);
            grid.attach(&one, (i % 7) as i32 + shift, (i / 7) as i32 + 1, 1, 1);
            if weeks && i % 7 == 0 {
                // The week that holds this row's Thursday
                let thursday = (0..7).map(|k| day + k).find(|d| weekday(*d) == 3).unwrap_or(day);
                grid.attach(&middle(&week_number(thursday).to_string(), "hint"), 0, (i / 7) as i32 + 1, 1, 1);
            }
        }
        // The wheel turns the month
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE);
        let me = self.clone();
        wheel.connect_scroll(move |_, _, dy| {
            let me = me.clone();
            glib::idle_add_local_once(move || me.turn_month(if dy > 0.0 { 1 } else { -1 }));
            glib::Propagation::Stop
        });
        grid.add_controller(wheel);
        b.append(&grid);

        let day = self.day.get();
        let name = heading(&if day == today { "Today".to_owned() } else { long_date(day) });
        name.set_hexpand(true);
        let me = self.clone();
        let line = beside(&[name.upcast_ref(), button("Add event", move || me.event_form(None)).upcast_ref()]);
        line.set_margin_top(8);
        name.add_css_class("flush");
        b.append(&line);
        let list = on_day(&events, day);
        if list.is_empty() {
            b.append(&label("Nothing planned.", "hint"));
        }
        for x in list {
            let words = column(2);
            words.append(&label(&x.event.title, ""));
            let mut detail = x.when(day, self.full());
            if !x.event.place.is_empty() {
                detail += &format!(" · {}", x.event.place);
            }
            words.append(&label(&detail, "hint"));
            let me = self.clone();
            let one = gtk::Button::builder().child(&words).build();
            one.add_css_class("event");
            one.connect_clicked(move |_| {
                if x.event.own {
                    me.event_form(Some(x.event.clone()));
                } else {
                    inform(&me.window, &x.event.title, "This event comes from another calendar or has details this app doesn't know, so change it in the app that made it.");
                }
            });
            b.append(&one);
        }
    }
    fn event_form(self: &Rc<Self>, old: Option<Event>) {
        let b = self.fresh();
        let full = self.full();
        // Today: the next full hour, which can be tomorrow. Other days: 9 in the morning
        let (today, now) = calendar::now();
        let next = if self.day.get() == today { (now / 60 + 1) * 60 } else { 540 };
        let (first, hour) = (self.day.get() + next / 1440, next % 1440);
        let e = old.clone().unwrap_or(Event {
            uid: String::new(), title: String::new(), place: String::new(), start: first, minute: Some(hour), length: 60,
            rule: None, skip: vec![], remind: None, file: Default::default(), own: true,
        });
        b.append(&label(if old.is_some() { "Change event" } else { "New event" }, "mid"));
        let title = entry(&e.title, "What?", 250, |_| {});
        let place = entry(&e.place, "Optional", 250, |_| {});
        let date = entry(&write_date(e.start), "2026-12-31", 130, |_| {});
        let from = entry(&write_time(e.minute.unwrap_or(hour), full), "9:00", 100, |_| {});
        let until = entry(&write_time(e.minute.unwrap_or(hour) + if e.minute.is_some() { e.length } else { 60 }, full), "10:00", 100, |_| {});
        let days = spin(if e.minute.is_none() { e.length } else { 1 }, 1, 366, |_| {});
        let times = column(8);
        times.append(&row("From", &from, ""));
        times.append(&row("Until", &until, "Earlier than the start means the next day."));
        let whole = column(8);
        whole.append(&row("Number of days", &days, ""));
        times.set_visible(e.minute.is_some());
        whole.set_visible(e.minute.is_none());
        let (t, w) = (times.clone(), whole.clone());
        let all_day = switch(e.minute.is_none(), move |on| {
            t.set_visible(!on);
            w.set_visible(on);
        });
        let pairs = |list: &[(&str, &str)]| list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
        let step = |r: &Rule| format!("{}{}", match r.every { Every::Day => 'd', Every::Week => 'w', Every::Month => 'm', Every::Year => 'y' }, r.step);
        let repeat_now = e.rule.as_ref().map(step).unwrap_or("no".into());
        let repeat = Rc::new(RefCell::new(repeat_now.clone()));
        let r = repeat.clone();
        let mut choices = pairs(&[("no", "Never"), ("d1", "Every day"), ("w1", "Every week"), ("w2", "Every two weeks"), ("m1", "Every month"), ("y1", "Every year")]);
        if !choices.iter().any(|c| c.0 == repeat_now) {
            choices.push((repeat_now.clone(), "As before".into()));
        }
        let repeats = menu(&choices, &repeat_now, move |v| *r.borrow_mut() = v.into());
        let remind_now = e.remind.map(|m| m.to_string()).unwrap_or("usual".into());
        let remind = Rc::new(RefCell::new(remind_now.clone()));
        let r = remind.clone();
        let mut choices = pairs(&[("usual", "As in settings"), ("0", "At the start"), ("10", "10 minutes before"), ("30", "30 minutes before"), ("60", "1 hour before"), ("1440", "1 day before"), ("10080", "1 week before")]);
        if !choices.iter().any(|c| c.0 == remind_now) {
            choices.push((remind_now.clone(), format!("{remind_now} minutes before")));
        }
        let reminds = menu(&choices, &remind_now, move |v| *r.borrow_mut() = v.into());
        b.append(&row("Name", &title, ""));
        b.append(&row("Date", &date, "Year-month-day"));
        b.append(&row("All day", &all_day, ""));
        b.append(&times);
        b.append(&whole);
        b.append(&row("Repeat", &repeats, if e.rule.is_some() { "Changes count for every repeat." } else { "" }));
        b.append(&row("Reminder", &reminds, ""));
        b.append(&row("Place", &place, ""));

        let me = self.clone();
        let (e2, t) = (e.clone(), title.clone());
        let save = move || {
            let read = || -> Res<Event> {
                let time = |f: &gtk::Entry| parse_time(&f.text()).ok_or(format!("“{}” isn't a time. Write it like 9:30 or 21:30.", f.text()));
                let start = parse_date(&date.text()).ok_or(format!("“{}” isn't a date. Write it like {}.", date.text(), write_date(calendar::now().0)))?;
                let (minute, length) = if all_day.is_active() {
                    (None, days.value() as i64)
                } else {
                    let (a, b) = (time(&from)?, time(&until)?);
                    (Some(a), (b - a).rem_euclid(1440))
                };
                let repeat = repeat.borrow();
                let every = match repeat.chars().next() { Some('d') => Some(Every::Day), Some('w') => Some(Every::Week), Some('m') => Some(Every::Month), Some('y') => Some(Every::Year), _ => None };
                let rule = every.map(|x| Rule { step: repeat[1..].parse().unwrap_or(1), ..Rule::simple(x) });
                Ok(Event { title: t.text().trim().into(), place: place.text().trim().into(), start, minute, length, rule, remind: remind.borrow().parse().ok(), ..e2.clone() })
            };
            match read().and_then(|e| calendar::save(&e).map(|_| e.start)) {
                Ok(day) => me.show_day(day),
                Err(text) => problem(&me.window, "The event isn't saved yet", &text),
            }
        };
        let save = Rc::new(save);
        let s = save.clone();
        title.connect_activate(move |_| s());
        let me = self.clone();
        let line = below(&[strong("Save event", move || save()).upcast_ref(), button("Cancel", move || me.draw()).upcast_ref()]);
        if let Some(old) = old {
            let me = self.clone();
            line.append(&flat("Delete", move || {
                let (me2, old) = (me.clone(), old.clone());
                let what = if old.rule.is_some() { format!("Delete “{}” and all its repeats?", old.title) } else { format!("Delete “{}”?", old.title) };
                sure(&me.window, &what, "Delete", move || me2.after(calendar::delete(&old)));
            }));
        }
        b.append(&line);
        title.grab_focus();
    }

    // ---------- clocks ----------
    fn clocks(self: &Rc<Self>, b: &gtk::Box) {
        let full = self.full();
        let (now, date) = (middle("", "big"), middle("", "hint"));
        b.append(&now);
        b.append(&date);
        self.tick(move || {
            let (day, minute) = calendar::now();
            now.set_text(&write_time(minute, full));
            date.set_text(&long_date(day));
        });
        b.append(&heading("Around the world"));
        let zones = clock::load().zones;
        if zones.is_empty() {
            b.append(&label("Add the cities you care about.", "hint"));
        }
        for zone in &zones {
            let (time, words) = (gtk::Label::builder().css_classes(["mid"]).build(), label("", "hint"));
            let z = zone.clone();
            let (t, w) = (time.clone(), words.clone());
            self.tick(move || {
                if let Some((minute, text)) = clock::elsewhere(&z) {
                    t.set_text(&write_time(minute, full));
                    w.set_text(&text);
                }
            });
            let names = column(2);
            names.set_hexpand(true);
            names.set_valign(gtk::Align::Center);
            names.append(&label(&clock::city(zone), ""));
            names.append(&words);
            let card = gtk::Box::builder().spacing(10).build();
            card.add_css_class("card");
            card.append(&names);
            card.append(&time);
            let (me, z) = (self.clone(), zone.clone());
            card.append(&icon("user-trash-symbolic", &format!("Remove {}", clock::city(zone)), move || me.edit(|s| s.zones.retain(|x| *x != z))));
            b.append(&card);
        }
        let mut choices: Vec<(String, String)> = clock::zones().into_iter().filter(|z| !zones.contains(z)).map(|z| (z.clone(), format!("{} ({})", clock::city(&z), z.split('/').next().unwrap_or("")))).collect();
        choices.sort_by(|a, b| a.1.cmp(&b.1));
        choices.insert(0, (String::new(), "Add a city…".into()));
        let me = self.clone();
        let add = menu(&choices, "", move |z| {
            if !z.is_empty() {
                let (me, z) = (me.clone(), z.to_owned());
                // Later, because the menu itself goes away
                glib::idle_add_local_once(move || me.edit(|s| s.zones.push(z)));
            }
        });
        add.set_halign(gtk::Align::Start);
        add.set_margin_top(4);
        b.append(&add);
    }

    // ---------- timer ----------
    fn timer(self: &Rc<Self>, b: &gtk::Box) {
        let s = clock::load();
        if let Some(t) = s.timer {
            if !t.label.is_empty() {
                b.append(&middle(&t.label, ""));
            }
            let (left, bar) = (middle("", "big"), meter(0.0));
            bar.set_margin_bottom(8);
            b.append(&left);
            b.append(&bar);
            let (me, t2) = (Rc::downgrade(self), t.clone());
            self.tick(move || {
                let n = t2.left(seconds());
                left.set_text(&length(n));
                bar.set_fraction((n as f64 / t2.total.max(1) as f64).clamp(0.0, 1.0));
                if n == 0 && t2.paused.is_none() {
                    // The watcher clears it, so look again until it is gone
                    let me = me.clone();
                    glib::timeout_add_local_once(Duration::from_millis(900), move || {
                        if let Some(me) = me.upgrade().filter(|m| *m.page.borrow() == "Timer" && clock::load().timer.is_none()) {
                            me.draw();
                        }
                    });
                }
            });
            let (a, c, d) = (self.clone(), self.clone(), self.clone());
            let paused = t.paused.is_some();
            let line = below(&[
                strong(if paused { "Resume" } else { "Pause" }, move || {
                    a.edit(|s| {
                        if let Some(t) = &mut s.timer {
                            match t.paused.take() {
                                Some(left) => t.end = seconds() + left,
                                None => t.paused = Some(t.left(seconds())),
                            }
                        }
                    })
                })
                .upcast_ref(),
                button("1 minute more", move || {
                    c.edit(|s| {
                        if let Some(t) = &mut s.timer {
                            t.total += 60;
                            t.end += 60;
                            t.paused = t.paused.map(|p| p + 60);
                        }
                    })
                })
                .upcast_ref(),
                button("Cancel", move || d.edit(|s| s.timer = None)).upcast_ref(),
            ]);
            line.set_halign(gtk::Align::Center);
            b.append(&line);
        } else {
            b.append(&heading("Timer"));
            let name = entry("", "Optional, such as Tea", 200, |_| {});
            let begin = {
                let (me, name) = (self.clone(), name.clone());
                Rc::new(move |minutes: i64| {
                    let label = name.text().trim().to_owned();
                    me.edit(|s| s.timer = Some(Timer { end: seconds() + minutes * 60, total: minutes * 60, label, paused: None }));
                })
            };
            b.append(&row("Name", &name, ""));
            let quick = gtk::Box::builder().spacing(6).homogeneous(true).build();
            for m in [1, 5, 10, 15, 25, 60] {
                let begin = begin.clone();
                let one = button(&m.to_string(), move || begin(m));
                one.add_css_class("pick");
                one.update_property(&[gtk::accessible::Property::Label(&format!("Start {m} minutes"))]);
                quick.append(&one);
            }
            b.append(&label("Minutes. Click one to start.", "hint"));
            b.append(&quick);
            let other = spin(20, 1, 1440, |_| {});
            let o = other.clone();
            b.append(&row("Other", &beside(&[other.upcast_ref(), button("Start", move || begin(o.value() as i64)).upcast_ref()]), "Minutes"));
        }
        let title = heading("Stopwatch");
        title.set_margin_top(24);
        b.append(&title);
        let watch = s.stopwatch;
        let time = middle("", "big");
        b.append(&time);
        let ms = || glib::real_time() / 1000;
        let w = watch.clone();
        self.tick(move || {
            let all = w.before + w.since.map(|s| (ms() - s).max(0)).unwrap_or(0);
            time.set_text(&format!("{}.{}", length(all / 1000), all / 100 % 10));
        });
        let (a, c) = (self.clone(), self.clone());
        let running = watch.since.is_some();
        let line = below(&[
            strong(if running { "Stop" } else { "Start" }, move || {
                a.edit(|s| match s.stopwatch.since.take() {
                    Some(since) => s.stopwatch.before += (ms() - since).max(0),
                    None => s.stopwatch.since = Some(ms()),
                })
            })
            .upcast_ref(),
            button("Reset", move || c.edit(|s| s.stopwatch = Default::default())).upcast_ref(),
        ]);
        line.set_halign(gtk::Align::Center);
        b.append(&line);
    }

    // ---------- alarms ----------
    fn alarms(self: &Rc<Self>, b: &gtk::Box) {
        let full = self.full();
        let s = clock::load();
        for (at, name) in &s.snoozed {
            let (me, key) = (self.clone(), (*at, name.clone()));
            b.append(&row(name, &button("Cancel", move || me.edit(|s| s.snoozed.retain(|x| *x != key))), &format!("Snoozed, rings in {}", length((at - seconds()).max(0)))));
        }
        if s.alarms.is_empty() {
            b.append(&label("No alarms yet.", "hint"));
        }
        for (i, a) in s.alarms.iter().enumerate() {
            let words = column(2);
            words.set_hexpand(true);
            words.append(&label(&write_time(a.time, full), "mid"));
            words.append(&label(&[day_names(&a.days), a.label.clone()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · "), "hint"));
            let card = gtk::Box::builder().spacing(10).build();
            card.add_css_class("card");
            card.append(&words);
            let (me, was) = (self.clone(), a.clone());
            let toggle = switch(a.on, move |on| {
                let (me, was) = (me.clone(), was.clone());
                glib::idle_add_local_once(move || me.edit(|s| if let Some(a) = s.alarms.get_mut(i).filter(|a| **a == was) { a.on = on }));
            });
            toggle.update_property(&[gtk::accessible::Property::Label(&format!("Alarm at {}", write_time(a.time, full)))]);
            card.append(&toggle);
            let (me, was) = (self.clone(), a.clone());
            card.append(&icon("user-trash-symbolic", "Delete this alarm", move || me.edit(|s| if s.alarms.get(i) == Some(&was) { s.alarms.remove(i); })));
            b.append(&card);
        }
        b.append(&heading("New alarm"));
        let time = entry(&write_time(420, full), "7:00", 110, |_| {});
        let name = entry("", "Optional", 200, |_| {});
        b.append(&row("Time", &time, ""));
        b.append(&row("Name", &name, ""));
        let days = gtk::Box::builder().spacing(5).homogeneous(true).build();
        let picks: Vec<gtk::ToggleButton> = DAYS.iter().map(|d| {
            let one = gtk::ToggleButton::with_label(&d[..2]);
            one.add_css_class("pick");
            one.update_property(&[gtk::accessible::Property::Label(d)]);
            days.append(&one);
            one
        }).collect();
        b.append(&label("Repeat on. With no day chosen it rings once.", "hint"));
        b.append(&days);
        let me = self.clone();
        b.append(&below(&[strong("Add alarm", move || {
            let Some(at) = parse_time(&time.text()) else {
                return problem(&me.window, "The alarm isn't set yet", &format!("“{}” isn't a time. Write it like 7:30 or 19:30.", time.text()));
            };
            let days = picks.iter().enumerate().filter(|p| p.1.is_active()).map(|p| p.0 as i64).collect();
            let label = name.text().trim().to_owned();
            me.edit(|s| {
                s.alarms.push(Alarm { time: at, days, label, on: true });
                s.alarms.sort_by_key(|a| a.time);
            });
        }).upcast_ref()]));
        b.append(&label("Alarms ring while the computer is on. It doesn't wake up from sleep for them.", "hint"));
    }

    // ---------- weather ----------
    /// Run a slow job and draw its result, unless the page has changed.
    fn later<T: Send + 'static>(self: &Rc<Self>, job: impl FnOnce() -> Res<T> + Send + 'static, then: impl FnOnce(&P, Res<T>) + 'static) {
        let (me, turn) = (Rc::downgrade(self), self.turn.get());
        work(job, move |result| {
            if let Some(me) = me.upgrade().filter(|m| m.turn.get() == turn) {
                then(&me, result);
            }
        });
    }
    fn weather(self: &Rc<Self>, b: &gtk::Box) {
        let Some(place) = clock::load().place else { return self.choose_city(b) };
        b.append(&label("Loading…", "hint"));
        let f = self.settings.get("weather_units") == "fahrenheit";
        self.later(move || weather::weather(&place, f, seconds()), |me, result| {
            clear(&me.column);
            match result {
                Ok(w) => me.draw_weather(&w),
                Err(text) => {
                    let (a, c) = (me.clone(), me.clone());
                    me.column.append(&label(&text, ""));
                    me.column.append(&below(&[button("Try again", move || a.draw()).upcast_ref(), flat("Change city", move || c.choose_city(c.fresh())).upcast_ref()]));
                }
            }
        });
    }
    fn choose_city(self: &Rc<Self>, b: &gtk::Box) {
        b.append(&label("Weather", "mid"));
        b.append(&label("Choose your city. It is only used to ask Open-Meteo for the forecast.", "hint"));
        let field = entry("", "City", 250, |_| {});
        field.set_hexpand(true);
        let list = column(6);
        let find = {
            let (me, field, list) = (self.clone(), field.clone(), list.clone());
            Rc::new(move || {
                clear(&list);
                list.append(&label("Searching…", "hint"));
                let (name, list) = (field.text().to_string(), list.clone());
                me.later(move || weather::search(&name), move |me, found| {
                    clear(&list);
                    match found {
                        Err(text) => list.append(&label(&text, "")),
                        Ok(places) => places.into_iter().for_each(|p: Place| {
                            let me = me.clone();
                            let one = button(&p.name.clone(), move || {
                                let p = p.clone();
                                me.edit(|s| s.place = Some(p));
                            });
                            if let Some(l) = one.child().and_downcast::<gtk::Label>() {
                                l.set_xalign(0.0);
                                l.set_ellipsize(gtk::pango::EllipsizeMode::End);
                            }
                            list.append(&one);
                        }),
                    }
                });
            })
        };
        let f = find.clone();
        field.connect_activate(move |_| f());
        b.append(&beside(&[field.upcast_ref(), strong("Search", move || find()).upcast_ref()]));
        b.append(&list);
        field.grab_focus();
    }
    fn draw_weather(self: &Rc<Self>, w: &Weather) {
        let b = &self.column;
        let deg = clock::degrees;
        let picture = |code, light, size| gtk::Image::builder().icon_name(weather::icon(code, light).0).pixel_size(size).build();
        b.append(&middle(&w.place, ""));
        let now = beside(&[picture(w.code, w.light, 52).upcast_ref(), label(&deg(w.temp), "big").upcast_ref()]);
        now.set_spacing(16);
        now.set_halign(gtk::Align::Center);
        b.append(&now);
        b.append(&middle(&format!("{}. Feels like {}.", weather::words(w.code), deg(w.feels)), ""));
        let mut facts = vec![format!("Humidity {}%", w.humidity), format!("Wind {}", w.wind)];
        if let Some(d) = w.days.first() {
            let time = |t: &str| parse_time(t).map(|m| write_time(m, self.full())).unwrap_or_default();
            facts.push(format!("Sun {} to {}", time(&d.sunrise), time(&d.sunset)));
        }
        b.append(&middle(&facts.join("  ·  "), "hint"));

        let hours = gtk::Box::builder().homogeneous(true).margin_top(10).build();
        hours.add_css_class("card");
        for h in w.hours.iter().step_by(3).take(7) {
            let one = column(5);
            one.append(&middle(&if self.full() { format!("{:02}", h.minute / 60) } else { write_time(h.minute, false).replace(":00", "") }, "hint"));
            one.append(&picture(h.code, h.light, 20));
            one.append(&middle(&deg(h.temp), ""));
            one.append(&middle(&h.rain.filter(|r| *r >= 10).map(|r| format!("{r}%")).unwrap_or(" ".into()), "hint"));
            hours.append(&one);
        }
        b.append(&hours);
        let days = gtk::Grid::builder().row_spacing(9).column_spacing(12).build();
        days.add_css_class("card");
        let today = w.days.first().map(|d| d.day);
        for (i, d) in w.days.iter().enumerate() {
            let i = i as i32;
            let name = label(if Some(d.day) == today { "Today" } else { DAYS[weekday(d.day) as usize] }, "");
            name.set_hexpand(true);
            days.attach(&name, 0, i, 1, 1);
            days.attach(&label(&d.rain.filter(|r| *r >= 10).map(|r| format!("{r}% rain")).unwrap_or_default(), "hint"), 1, i, 1, 1);
            days.attach(&picture(d.code, true, 18), 2, i, 1, 1);
            for (k, t, class) in [(3, d.low, "hint"), (4, d.high, "")] {
                let l = label(&deg(t), class);
                l.set_xalign(1.0);
                l.set_width_chars(4);
                days.attach(&l, k, i, 1, 1);
            }
        }
        b.append(&days);
        let me = self.clone();
        let age = (seconds() - w.at) / 60;
        let source = label(&format!("Data by Open-Meteo.com, {}", if age < 1 { "just now".into() } else { format!("{age} min ago") }), "hint");
        source.set_hexpand(true);
        b.append(&beside(&[source.upcast_ref(), flat("Change city", move || me.choose_city(me.fresh())).upcast_ref()]));
    }

    // ---------- calculator ----------
    fn calculator(self: &Rc<Self>, b: &gtk::Box) {
        let sums = clock::load().sums;
        let ans = sums.first().and_then(|s| calc::work_out(&s.1, 0.0).ok()).unwrap_or(0.0);
        let field = entry("", "2 + 3 × 4", 300, |_| {});
        field.set_hexpand(true);
        field.add_css_class("sum");
        let result = label("", "mid");
        result.set_xalign(1.0);
        result.set_selectable(true);
        result.set_can_focus(false);
        result.set_height_request(30);
        let r = result.clone();
        field.connect_changed(move |f| {
            let text = f.text();
            // No complaints while someone is still typing
            r.set_text(&if text.trim().is_empty() { String::new() } else { calc::work_out(&text, ans).map(|n| format!("= {}", calc::show(n))).unwrap_or_default() });
        });
        b.append(&field);
        b.append(&result);
        let equals = {
            let (me, field, result) = (self.clone(), field.clone(), result.clone());
            Rc::new(move || {
                let text = field.text().trim().to_owned();
                match calc::work_out(&text, ans) {
                    Err(text) => result.set_text(&text),
                    Ok(n) => {
                        let n = calc::show(n);
                        if text != n {
                            let (text, n) = (text, n.clone());
                            let _ = clock::update(|s| {
                                s.sums.insert(0, (text, n));
                                s.sums.truncate(20);
                            });
                        }
                        me.draw();
                        me.put_sum(&n);
                    }
                }
            })
        };
        let e = equals.clone();
        field.connect_activate(move |_| e());
        let keys = gtk::Grid::builder().row_spacing(6).column_spacing(6).column_homogeneous(true).margin_top(6).build();
        let rows = [["7", "8", "9", "÷", "("], ["4", "5", "6", "×", ")"], ["1", "2", "3", "−", "^"], ["0", ".", "%", "+", "√"], ["C", "⌫", "ans", "Copy", "="]];
        for (y, row) in rows.iter().enumerate() {
            for (x, key) in row.iter().enumerate() {
                let (f, r, e, key) = (field.clone(), result.clone(), equals.clone(), *key);
                let one = button(key, move || {
                    let mut at = f.position();
                    match key {
                        "C" => f.set_text(""),
                        "⌫" => {
                            f.delete_text((at - 1).max(0), at);
                        }
                        "=" => return e(),
                        "Copy" => {
                            let text = r.text();
                            f.clipboard().set_text(text.strip_prefix("= ").unwrap_or(&f.text()));
                            return;
                        }
                        key => {
                            f.insert_text(key, &mut at);
                            f.set_position(at);
                        }
                    }
                    f.grab_focus_without_selecting();
                });
                one.add_css_class("key");
                one.set_focus_on_click(false);
                if key == "=" {
                    one.add_css_class("primary");
                } else if !key.chars().all(|c| c.is_ascii_digit() || c == '.') {
                    one.add_css_class("sign");
                }
                let said = match key { "C" => "Clear", "⌫" => "Delete", "√" => "Square root", "ans" => "Last result", k => k };
                one.update_property(&[gtk::accessible::Property::Label(said)]);
                keys.attach(&one, x as i32, y as i32, 1, 1);
            }
        }
        b.append(&keys);
        b.append(&label("Also: sin, cos, tan (in degrees), ln, log, abs, round, pi, e and 5!", "hint"));
        if !sums.is_empty() {
            let me = self.clone();
            let name = heading("Before");
            name.add_css_class("flush");
            name.set_hexpand(true);
            b.append(&beside(&[name.upcast_ref(), flat("Clear", move || me.edit(|s| s.sums.clear())).upcast_ref()]));
        }
        for (sum, result) in sums {
            let words = gtk::Box::builder().spacing(10).build();
            let l = label(&sum, "hint");
            l.set_hexpand(true);
            words.append(&l);
            words.append(&gtk::Label::new(Some(&result)));
            let me = self.clone();
            let one = gtk::Button::builder().child(&words).tooltip_text("Use this result").build();
            one.add_css_class("event");
            one.connect_clicked(move |_| me.put_sum(&result));
            b.append(&one);
        }
        field.grab_focus();
    }
    /// Put text into the calculator's field, ready to go on.
    fn put_sum(&self, text: &str) {
        if let Some(field) = self.column.first_child().and_downcast::<gtk::Entry>() {
            let text = text.replace("×10^", "*10^");
            field.set_text(&text);
            field.grab_focus_without_selecting();
            field.set_position(-1);
        }
    }

    // ---------- status ----------
    fn status(self: &Rc<Self>, b: &gtk::Box) {
        b.append(&label("Loading…", "hint"));
        self.later(|| Ok(State::read()), |me, s| {
            clear(&me.column);
            if let Ok(s) = s {
                me.draw_status(&s);
            }
            me.watch_load();
        });
    }
    /// Keeps the meters moving while the page is open.
    fn watch_load(self: &Rc<Self>) {
        let b = column(8);
        let rows: Vec<(gtk::Label, gtk::ProgressBar)> = ["Processor", "Memory"].iter().map(|name| {
            let (text, bar) = (gtk::Label::builder().xalign(1.0).build(), meter(0.0));
            bar.set_width_request(110);
            b.append(&row(name, &beside(&[text.upcast_ref(), bar.upcast_ref()]), ""));
            (text, bar)
        }).collect();
        b.prepend(&heading("Computer"));
        self.column.append(&b);
        fn next(me: &P, rows: Vec<(gtk::Label, gtk::ProgressBar)>) {
            me.later(system::load, |me, l| {
                if let Ok(l) = l {
                    rows[0].0.set_text(&format!("{}{}%", l.heat.map(|h| format!("{h}° · ")).unwrap_or_default(), l.cpu));
                    rows[0].1.set_fraction(l.cpu as f64 / 100.0);
                    rows[1].0.set_text(&l.memory_text);
                    rows[1].1.set_fraction(l.memory as f64 / 100.0);
                }
                let (weak, turn) = (Rc::downgrade(me), me.turn.get());
                glib::timeout_add_local_once(Duration::from_secs(2), move || {
                    if let Some(me) = weak.upgrade().filter(|m| m.turn.get() == turn && m.window.application().is_some()) {
                        next(&me, rows);
                    }
                });
            });
        }
        next(self, rows);
    }
    /// Change something in the background, then read everything again.
    fn act(self: &Rc<Self>, job: impl FnOnce() -> Res<()> + Send + 'static) {
        self.later(job, |me, result| me.after(result));
    }
    fn draw_status(self: &Rc<Self>, s: &State) {
        let b = &self.column;
        for x in &s.batteries {
            let mut facts = vec![match x.status.as_str() { "Not charging" | "Full" => "Plugged in".to_owned(), other => other.to_owned() }];
            facts.extend(x.time());
            facts.extend(x.watts.map(|w| format!("{w:.1} W")));
            let bar = meter(x.percent as f64 / 100.0);
            bar.set_width_request(110);
            b.append(&row("Battery", &beside(&[gtk::Label::new(Some(&format!("{}%", x.percent))).upcast_ref(), bar.upcast_ref()]), &facts.join(" · ")));
        }
        if !s.profiles.is_empty() {
            let me = self.clone();
            let names: Vec<_> = s.profiles.iter().map(|p| (p.clone(), match p.as_str() { "power-saver" => "Save power".into(), "performance" => "Performance".into(), "balanced" => "Balanced".into(), other => other.to_owned() })).collect();
            b.append(&row("Power mode", &menu(&names, &s.profile, move |p| {
                let p = p.to_owned();
                me.act(move || system::set_profile(&p));
            }), ""));
        }
        let soft = |me: &P| {
            let w = me.window.clone();
            move |r: Res<()>| if let Err(text) = r { problem(&w, "That didn't work", &text) }
        };
        let narrow = |parts: (gtk::Box, gtk::Scale)| {
            parts.1.set_width_request(170);
            parts.0
        };
        if let Some(v) = &s.volume {
            let (me, v2) = (self.clone(), v.clone());
            let bar = narrow(slider_with(v.percent.min(100), 0, 100, |n| format!("{n}%"), move |n| {
                let v = v2.clone();
                work(move || system::set_volume("sink", &v.id, &v.channels, n, v.balance), soft(&me));
            }));
            let (me, id) = (self.clone(), v.id.clone());
            let mute = switch(!v.mute, move |on| {
                let id = id.clone();
                work(move || system::set_mute("sink", &id, !on), soft(&me));
            });
            mute.set_tooltip_text(Some("Sound on or off"));
            b.append(&row("Volume", &beside(&[bar.upcast_ref(), mute.upcast_ref()]), ""));
        }
        if let Some(n) = s.brightness {
            let me = self.clone();
            b.append(&row("Brightness", &narrow(slider_with(n, 1, 100, |n| format!("{n}%"), move |n| work(move || system::set_brightness(n), soft(&me)))), ""));
        }
        let open = |page: &'static str| {
            let me = self.clone();
            flat("Settings", move || {
                match start(&[home().join(".local/bin/desktop-studio").as_os_str(), "--page".as_ref(), page.as_ref()]) {
                    Ok(()) => me.window.close(),
                    Err(text) => problem(&me.window, "That didn't work", &text),
                }
            })
        };
        if let Some(net) = &s.network {
            let me = self.clone();
            let parts = beside(&[open("Network").upcast_ref()]);
            if net.wifi {
                parts.append(&switch(net.on, move |on| me.act(move || system::set_wifi(on))));
            }
            b.append(&row(if net.wifi { "Wi-Fi" } else { "Network" }, &parts, &net.text));
        }
        if let Some((on, text)) = &s.bluetooth {
            let me = self.clone();
            let toggle = switch(*on, move |on| me.act(move || system::bt(&["power", if on { "on" } else { "off" }])));
            b.append(&row("Bluetooth", &beside(&[open("Bluetooth").upcast_ref(), toggle.upcast_ref()]), text));
        }
        let me = self.clone();
        b.append(&row("Dark mode", &switch(!settings::light(), move |on| {
            me.later(move || system::done(system::run(&[root().join("bin/nr-theme").as_os_str(), "mode".as_ref(), if on { "dark" } else { "light" }.as_ref()])), |me, result| {
                if result.is_err() { me.after(result) }
            });
        }), ""));
        let me = self.clone();
        b.append(&row("Game mode", &switch(s.game, move |_| me.act(|| system::done(system::run(&[root().join("bin/nr-game").as_os_str(), "toggle".as_ref()])))), "No effects, notifications or screen lock."));
        if let Some(on) = s.silent {
            let me = self.clone();
            b.append(&row("Do not disturb", &switch(on, move |_| me.act(|| system::done(system::run(&[root().join("bin/nr-dnd").as_os_str(), "toggle".as_ref()])))), ""));
        }
    }
}

struct Net {
    wifi: bool,
    on: bool,
    text: String,
}
/// What the status page shows. Parts the computer doesn't have are left out.
struct State {
    batteries: Vec<system::Battery>,
    profile: String,
    profiles: Vec<String>,
    volume: Option<system::Volume>,
    brightness: Option<i32>,
    network: Option<Net>,
    bluetooth: Option<(bool, String)>,
    silent: Option<bool>,
    game: bool,
}
impl State {
    fn read() -> State {
        std::thread::scope(|t| {
            let sound = t.spawn(|| system::sound().ok().and_then(|s| s.outputs.into_iter().find(|o| o.id == s.output)));
            let power = t.spawn(|| system::power().ok());
            let network = t.spawn(|| {
                let n = system::network(false).ok().filter(|n| !n.devices.is_empty())?;
                let mut names: Vec<String> = n.nets.iter().filter(|x| x.active).map(|x| x.ssid.clone()).collect();
                if n.devices.iter().any(|d| d.kind == "ethernet" && d.state == "connected") {
                    names.push("Cable connected".into());
                }
                Some(Net { wifi: n.has_wifi, on: n.wifi_on, text: if names.is_empty() { "Not connected".into() } else { names.join(", ") } })
            });
            let bluetooth = t.spawn(|| {
                let b = system::bluetooth().ok().filter(|b| b.present)?;
                let names: Vec<String> = b.devices.iter().filter(|d| d.connected).map(|d| d.name.clone() + &d.battery.map(|p| format!(" {p}%")).unwrap_or_default()).collect();
                Some((b.on, if names.is_empty() { "Nothing connected".into() } else { names.join(", ") }))
            });
            let brightness = t.spawn(|| system::brightness().ok().flatten());
            let silent = have("makoctl").then(|| quiet(&["makoctl", "mode"]).split_whitespace().any(|m| m == "do-not-disturb"));
            let power = power.join().ok().flatten();
            State {
                batteries: power.as_ref().map(|p| p.batteries.clone()).unwrap_or_default(),
                profile: power.as_ref().map(|p| p.profile.clone()).unwrap_or_default(),
                profiles: power.and_then(|p| p.profiles).unwrap_or_default(),
                volume: sound.join().ok().flatten(),
                brightness: brightness.join().ok().flatten(),
                network: network.join().ok().flatten(),
                bluetooth: bluetooth.join().ok().flatten(),
                silent,
                game: system::state_dir().join("niri-arch/game").is_file(),
            }
        })
    }
}

// ---------- the ringing window ----------
fn ring(text: String) -> glib::ExitCode {
    let app = gtk::Application::builder().application_id(format!("{APP_ID}.Ring")).flags(gio::ApplicationFlags::NON_UNIQUE).build();
    let sound: Rc<RefCell<Option<std::process::Child>>> = Rc::default();
    let playing = sound.clone();
    app.connect_startup(|_| load_style());
    app.connect_activate(move |app| {
        let window = Win::builder().application(app).title("Alarm").default_width(360).resizable(false).build();
        window.set_decorated(false);
        window.add_css_class("root");
        let b = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(10).margin_top(26).margin_bottom(24).margin_start(24).margin_end(24).build();
        let bell = gtk::Image::builder().icon_name("alarm-symbolic").pixel_size(44).build();
        b.append(&bell);
        let title = middle(&text, "mid");
        title.set_justify(gtk::Justification::Center);
        b.append(&title);
        b.append(&middle(&write_time(calendar::now().1, settings::load().get("clock_24") == "true"), "hint"));
        let (w1, w2, name) = (window.clone(), window.clone(), text.clone());
        let stop = strong("Stop", move || w1.close());
        let snooze = button("10 more minutes", move || {
            let _ = clock::update(|s| s.snoozed.push((seconds() + 600, name.clone())));
            w2.close();
        });
        let line = beside(&[snooze.upcast_ref(), stop.upcast_ref()]);
        line.set_halign(gtk::Align::Center);
        line.set_margin_top(10);
        b.append(&line);
        window.set_child(Some(&b));
        window.present();
        stop.grab_focus();
        // Repeat the sound for two minutes. The window stays until someone answers.
        let (sound, ends) = (playing.clone(), seconds() + 120);
        let weak = window.downgrade();
        glib::timeout_add_local(Duration::from_millis(400), move || {
            if weak.upgrade().is_none_or(|w| w.application().is_none()) || seconds() > ends {
                return glib::ControlFlow::Break;
            }
            let mut child = sound.borrow_mut();
            let over = child.as_mut().is_none_or(|c| c.try_wait().map(|s| s.is_some()).unwrap_or(true));
            if over {
                *child = clock::sound("alarm-clock-elapsed");
                if child.is_none() {
                    if let Some(d) = gdk::Display::default() {
                        d.beep();
                    }
                }
            }
            glib::ControlFlow::Continue
        });
    });
    let code = app.run_with_args::<&str>(&[]);
    if let Some(mut child) = sound.borrow_mut().take() {
        let _ = child.kill();
        let _ = child.wait();
    }
    code
}

pub fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--watch"] => Some(clock::watch()),
        ["--bar", what] => Some(clock::bar(what)),
        ["--ring", text] => return ring(text.to_owned()),
        [] | ["--page", _] => None,
        ["--version"] => {
            println!("desktop-panel {}", env!("CARGO_PKG_VERSION"));
            return glib::ExitCode::SUCCESS;
        }
        _ => {
            println!(
                "The popup of the bar.\n\n  desktop-panel                  open it, or close it if it is open\n  desktop-panel --page Timer     open it on one page\n  desktop-panel --watch          ring alarms and timers and show reminders (runs in the background)\n  desktop-panel --bar next       timer or next event, for Waybar\n  desktop-panel --bar weather    weather, for Waybar\n\nPages: {}",
                PAGES.join(", ")
            );
            return if args == ["--help"] { glib::ExitCode::SUCCESS } else { glib::ExitCode::FAILURE };
        }
    };
    if let Some(done) = done {
        return match done {
            Ok(()) => glib::ExitCode::SUCCESS,
            Err(text) => {
                eprintln!("{text}");
                glib::ExitCode::FAILURE
            }
        };
    }
    let app = gtk::Application::builder().application_id(APP_ID).flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE).build();
    let open: Rc<RefCell<Option<P>>> = Rc::default();
    app.connect_startup(|_| {
        load_style();
        add_style(CSS);
        // Alarms need the watcher. If one runs already, this one ends by itself.
        if let Ok(me) = std::env::current_exe() {
            let _ = start(&[me.as_os_str(), "--watch".as_ref()]);
        }
    });
    app.connect_command_line(move |app, line| {
        let args = line.arguments();
        let page = args.iter().skip_while(|a| *a != "--page").nth(1).map(|p| p.to_string_lossy().into_owned()).filter(|p| PAGES.contains(&p.as_str())).unwrap_or("Calendar".into());
        let known = open.borrow().as_ref().filter(|p| p.window.application().is_some()).cloned();
        match known {
            // A second click on the same thing closes it
            Some(p) if *p.page.borrow() == page => p.window.close(),
            Some(p) => p.go(&page),
            None => {
                let p = Panel::new(app);
                p.go(&page);
                p.window.present();
                *open.borrow_mut() = Some(p);
            }
        }
        glib::ExitCode::SUCCESS
    });
    app.run()
}
