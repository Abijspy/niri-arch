//! Look and shared widgets of both apps.
use crate::settings::{self, active_palette, is_color, Palette};
use crate::Res;
use gtk::prelude::*;
use gtk::{gdk, gdk_pixbuf, gio, glib, pango};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

const FALLBACK: [(&str, &str); 9] = [
    ("base", "#1e1e2e"), ("mantle", "#181825"), ("surface", "#313244"), ("overlay", "#6c7086"), ("text", "#cdd6f4"),
    ("subtext", "#a6adc8"), ("accent", "#cba6f7"), ("red", "#f38ba8"), ("yellow", "#f9e2af"),
];

const CSS: &str = r#"
window, .root { background: @base; color: @text; font-family: Inter, sans-serif; font-size: 14px; }
.side, .foot { background: @mantle; }
.side { padding: 16px 12px 12px 12px; }
.foot { padding: 12px 20px; }
.brand { font-size: 16px; font-weight: 600; padding: 2px 10px 10px 10px; }
.page-title { font-size: 24px; font-weight: 600; }
.heading { font-size: 15px; font-weight: 600; margin-top: 14px; }
.hint { color: @subtext; font-size: 12px; }
.danger { color: @yellow; font-size: 12px; }
.card { background: @mantle; border-radius: 12px; padding: 10px 12px 10px 16px; min-height: 36px; }
.warn { border: 1px solid @yellow; }

list, listbox, flowbox { background: transparent; color: @text; }
.nav > row { border-radius: 9px; padding: 10px 12px; margin: 1px 0; color: @subtext; background: transparent; outline-color: @accent; }
.nav > row.activatable:hover { background: @base; }
.nav > row:selected { background: @surface; color: @text; }
.nav > row:selected image { color: @accent; }
.tabs { background: @mantle; padding: 10px 24px; }
button.tab { background: transparent; border-color: transparent; color: @subtext; padding: 5px 13px; }
button.tab:hover { background: @base; border-color: transparent; color: @text; }
button.tab:focus-visible { border-color: @accent; }
button.tab.current { background: @surface; color: @text; }
.name { font-size: 22px; font-weight: 600; }
.plain { background: @mantle; border-radius: 12px; padding: 6px; }
.plain > row { padding: 5px 10px; background: transparent; border-radius: 8px; }

button, menubutton > button, dropdown > button, colorbutton > button, fontbutton > button {
    background: @surface; background-image: none; color: @text; border: 2px solid @surface; border-radius: 9px;
    padding: 5px 14px; min-height: 20px; box-shadow: none; text-shadow: none; font-weight: 500; outline: none; }
dropdown > button, dropdown { min-height: 20px; }
menubutton { background: transparent; }
button:hover, dropdown > button:hover { border-color: @overlay; }
button:focus-visible, dropdown:focus-visible > button, menubutton:focus-visible > button { border-color: @accent; }
button:disabled { color: @overlay; }
button.primary { background: @accent; border-color: @accent; color: @base; font-weight: 600; }
button.primary:hover { border-color: @text; }
button.primary:disabled { background: @surface; border-color: @surface; color: @overlay; }
button.flat { background: transparent; border-color: transparent; color: @subtext; padding: 3px 9px; }
button.flat:hover { color: @text; }
button.flat:focus-visible { border-color: @accent; }
menubutton.flat > button { background: transparent; border-color: transparent; color: @subtext; padding: 3px 9px; }
colorbutton > button { padding: 4px; }
colorbutton > button > colorswatch { border-radius: 6px; min-width: 24px; min-height: 18px; }

entry, spinbutton { background: @surface; color: @text; border: 2px solid @surface; border-radius: 9px; box-shadow: none; outline: none; min-height: 32px; }
entry { padding: 0 10px; }
spinbutton > text { padding: 0 4px 0 10px; min-width: 40px; }
spinbutton > button { background: transparent; border: none; border-radius: 6px; padding: 0 8px; color: @subtext; }
spinbutton > button:hover { color: @text; }
entry:focus-within, spinbutton:focus-within, popover entry:focus-within { border-color: @accent; outline: none; }
entry > text > placeholder { color: @subtext; opacity: .75; }
entry image { color: @subtext; }
selection, entry selection { background: @accent; color: @base; }

switch { background: @surface; border: none; border-radius: 14px; min-height: 24px; outline-offset: 2px; outline-color: @accent; }
switch:checked { background: @accent; }
switch > slider { background: @text; border: none; border-radius: 12px; min-width: 20px; min-height: 20px; margin: 2px; box-shadow: none; }
switch:checked > slider { background: @base; }
switch > image { color: transparent; }

scale { padding: 6px 0; }
scale > trough { background: @surface; border-radius: 4px; min-height: 6px; outline: none; border: none; }
scale > marks { color: @overlay; }
scale > trough > highlight { margin: 0; background: @accent; border-radius: 4px; border: none; }
scale > trough > slider { background: @text; border: none; box-shadow: none; min-width: 16px; min-height: 16px; margin: -6px; border-radius: 9px; }
scale:focus-visible > trough > slider { background: @accent; }
progressbar > trough { background: @surface; border: none; border-radius: 4px; min-height: 8px; }
progressbar > trough > progress { margin: 0; background: @accent; border: none; border-radius: 4px; min-height: 8px; }

popover > contents { background: @surface; color: @text; border: none; border-radius: 12px; padding: 6px; box-shadow: 0 6px 20px rgba(0,0,0,.35); }
popover > arrow { background: @surface; border: none; }
popover listview { background: transparent; color: @text; }
popover listview > row { border-radius: 8px; padding: 6px 10px; }
popover listview > row:hover { background: @base; }
popover listview > row:selected { background: @base; color: @accent; }
popover entry { background: @base; border-color: @base; margin-bottom: 6px; }
tooltip { background: @surface; color: @text; border-radius: 8px; border: none; }

flowboxchild { border-radius: 14px; padding: 9px; border: 2px solid transparent; outline: none; }
flowboxchild:hover { background: @mantle; }
flowboxchild:focus-visible { border-color: @overlay; }
flowboxchild:selected { background: @mantle; border-color: @accent; color: @text; }
.thumb { background: @surface; border-radius: 10px; }
.area { background: @mantle; border-radius: 12px; padding: 10px; }
.well { background: @base; border-radius: 9px; padding: 5px; }
.module { background: @surface; border-radius: 8px; padding: 3px 4px 3px 10px; border: 2px solid transparent; outline: none; }
.module:focus { border-color: @accent; }
.module.drop { border-color: @accent2; }
.module button { padding: 0 7px; min-height: 22px; }

scrollbar { background: transparent; border: none; }
scrollbar slider { background: @surface; border-radius: 5px; min-width: 6px; min-height: 40px; border: 2px solid transparent; }
scrollbar slider:hover { background: @overlay; }
headerbar { background: @mantle; color: @text; box-shadow: none; border: none; }
"#;

thread_local! {
    static STYLE: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
    static MORE: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
    static TOUCHED: Cell<Option<Instant>> = const { Cell::new(None) };
}

pub fn style_text(palette: &Palette) -> String {
    let get = |key: &str, fallback: &str| palette.get(key).filter(|c| is_color(c)).cloned().unwrap_or(fallback.to_owned());
    let mut colors: Vec<(&str, String)> = FALLBACK.iter().map(|(k, v)| (*k, get(k, v))).collect();
    colors.push(("accent2", get("accent2", "#f5c2e7")));
    colors.iter().map(|(k, v)| format!("@define-color {k} {v};\n")).collect::<String>() + CSS
}

/// Follow the desktop palette chosen with nr-theme, if there is one.
pub fn load_style() {
    let palette = active_palette();
    let Some(display) = gdk::Display::default() else { return };
    let new = gtk::CssProvider::new();
    new.load_from_string(&style_text(&palette));
    STYLE.with_borrow_mut(|old| {
        if let Some(old) = old.take() {
            gtk::style_context_remove_provider_for_display(&display, &old);
        }
        // Above the person's own gtk.css, which is written for other apps
        gtk::style_context_add_provider_for_display(&display, &new, gtk::STYLE_PROVIDER_PRIORITY_USER + 1);
        *old = Some(new);
    });
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(!settings::light());
    }
}

/// Take on the new colors when the theme or light mode changes elsewhere, then call `again`.
pub fn follow_style(again: impl Fn() + 'static) {
    let folder = crate::system::state_dir().join("niri-arch");
    let Ok(watch) = gio::File::for_path(folder).monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE) else { return };
    let last = RefCell::new(active_palette());
    watch.connect_changed(move |_, _, _, _| {
        let now = active_palette();
        if last.replace(now.clone()) != now {
            load_style();
            again();
        }
    });
    std::mem::forget(watch); // for as long as the app runs
}
/// More rules in the same colors, for one app. Call after load_style.
pub fn add_style(css: &str) {
    let palette = active_palette();
    let Some(display) = gdk::Display::default() else { return };
    let text = style_text(&palette);
    let colors: String = text.lines().take_while(|l| l.starts_with("@define-color")).map(|l| format!("{l}\n")).collect();
    let new = gtk::CssProvider::new();
    new.load_from_string(&(colors + css));
    MORE.with_borrow_mut(|old| {
        if let Some(old) = old.take() {
            gtk::style_context_remove_provider_for_display(&display, &old);
        }
        gtk::style_context_add_provider_for_display(&display, &new, gtk::STYLE_PROVIDER_PRIORITY_USER + 2);
        *old = Some(new);
    });
}

// ---------- background work ----------
/// Run something slow in a thread and handle the result in the window.
pub fn work<T: Send + 'static>(job: impl FnOnce() -> Res<T> + Send + 'static, then: impl FnOnce(Res<T>) + 'static) {
    glib::spawn_future_local(async move {
        let result = gio::spawn_blocking(job).await;
        then(result.unwrap_or_else(|_| Err("Something went wrong inside the app.".into())));
    });
}

/// True for a moment after a slider moved, so a refresh doesn't pull it away.
pub fn just_touched() -> bool {
    TOUCHED.get().is_some_and(|t| t.elapsed() < Duration::from_secs(2))
}

// ---------- text ----------
pub fn label(text: &str, class: &str) -> gtk::Label {
    let l = gtk::Label::builder().label(text).xalign(0.0).wrap(true).wrap_mode(pango::WrapMode::WordChar).build();
    if !class.is_empty() {
        l.add_css_class(class);
    }
    l
}
/// A short value at the end of a row. Stays on one line and can be copied.
pub fn value(text: &str, class: &str) -> gtk::Label {
    let l = gtk::Label::builder().label(text).xalign(1.0).selectable(true).ellipsize(pango::EllipsizeMode::End).max_width_chars(58).build();
    if !class.is_empty() {
        l.add_css_class(class);
    }
    l
}
pub fn heading(text: &str) -> gtk::Label {
    label(text, "heading")
}

// ---------- rows ----------
pub struct Extra<'a> {
    pub hint: &'a str,
    pub origin: &'a str,
    pub danger: bool,
    /// Text and action of a button at the end
    pub end: Option<(&'a str, Box<dyn Fn()>)>,
}
impl Default for Extra<'_> {
    fn default() -> Self {
        Extra { hint: "", origin: "", danger: false, end: None }
    }
}

pub fn row(name: &str, control: &impl IsA<gtk::Widget>, hint: &str) -> gtk::Box {
    row_with(name, control, Extra { hint, ..Default::default() })
}
pub fn row_with(name: &str, control: &impl IsA<gtk::Widget>, extra: Extra) -> gtk::Box {
    let card = gtk::Box::builder().spacing(10).build();
    card.add_css_class("card");
    let words = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).hexpand(true).valign(gtk::Align::Center).build();
    let title = label(name, "");
    title.set_widget_name("row-title");
    title.set_mnemonic_widget(Some(control));
    words.append(&title);
    if !extra.hint.is_empty() {
        words.append(&label(extra.hint, if extra.danger { "danger" } else { "hint" }));
    }
    if !extra.origin.is_empty() {
        words.append(&label(extra.origin, "hint"));
    }
    card.append(&words);
    control.set_valign(gtk::Align::Center);
    control.upcast_ref::<gtk::Widget>().update_property(&[gtk::accessible::Property::Label(name)]);
    card.append(control);
    if let Some((text, action)) = extra.end {
        let b = flat(text, action);
        b.update_property(&[gtk::accessible::Property::Label(&format!("{text} {name}"))]);
        b.set_valign(gtk::Align::Center);
        card.append(&b);
    }
    card
}

// ---------- controls ----------
pub fn button(text: &str, action: impl Fn() + 'static) -> gtk::Button {
    let b = gtk::Button::with_label(text);
    b.connect_clicked(move |_| action());
    b
}
pub fn flat(text: &str, action: impl Fn() + 'static) -> gtk::Button {
    let b = button(text, action);
    b.add_css_class("flat");
    b
}
/// Several controls side by side.
pub fn beside(parts: &[&gtk::Widget]) -> gtk::Box {
    let b = gtk::Box::builder().spacing(8).build();
    for p in parts {
        p.set_valign(gtk::Align::Center);
        b.append(*p);
    }
    b
}
/// Buttons under a list of rows
pub fn below(parts: &[&gtk::Widget]) -> gtk::Box {
    let b = beside(parts);
    b.set_halign(gtk::Align::Start);
    b.set_margin_top(4);
    b
}
pub fn switch(on: bool, change: impl Fn(bool) + 'static) -> gtk::Switch {
    let s = gtk::Switch::builder().active(on).valign(gtk::Align::Center).build();
    s.connect_active_notify(move |s| change(s.is_active()));
    s
}
/// Scrolling the page must not change values under the pointer.
fn no_scroll(widget: &impl IsA<gtk::Widget>) {
    let all = widget.observe_controllers();
    let found: Vec<gtk::EventControllerScroll> = (0..all.n_items()).filter_map(|i| all.item(i).and_downcast()).collect();
    for c in found {
        widget.remove_controller(&c);
    }
}
pub fn spin(value: i64, low: i64, high: i64, change: impl Fn(i64) + 'static) -> gtk::SpinButton {
    let s = gtk::SpinButton::with_range(low as f64, high as f64, 1.0);
    s.set_numeric(true);
    s.set_value(value as f64);
    s.set_width_chars(high.to_string().len().max(4) as i32);
    no_scroll(&s);
    s.connect_value_changed(move |s| change(s.value() as i64));
    s
}
pub fn entry(text: &str, hint: &str, width: i32, change: impl Fn(&str) + 'static) -> gtk::Entry {
    let e = gtk::Entry::builder().text(text).placeholder_text(hint).width_request(width).valign(gtk::Align::Center).build();
    e.connect_changed(move |e| change(&e.text()));
    e
}
/// A drop-down of (value, label). Long lists get a search box.
pub fn menu(names: &[(String, String)], current: &str, change: impl Fn(&str) + 'static) -> gtk::DropDown {
    let mut names = names.to_vec();
    if !names.iter().any(|n| n.0 == current) {
        names.insert(0, (current.into(), if current.is_empty() { "Choose…".into() } else { current.into() }));
    }
    let labels: Vec<&str> = names.iter().map(|n| n.1.as_str()).collect();
    let text = gtk::PropertyExpression::new(gtk::StringObject::static_type(), gtk::Expression::NONE, "string");
    let d = gtk::DropDown::new(Some(gtk::StringList::new(&labels)), Some(text));
    if names.len() > 12 {
        d.set_enable_search(true);
        d.set_search_match_mode(gtk::StringFilterMatchMode::Substring);
    }
    d.set_selected(names.iter().position(|n| n.0 == current).unwrap_or(0) as u32);
    let longest = names.iter().map(|n| n.1.chars().count()).max().unwrap_or(0);
    d.set_width_request(if longest > 24 { 280 } else { 170 });
    d.connect_selected_notify(move |d| {
        if let Some((value, _)) = names.get(d.selected() as usize) {
            change(value);
        }
    });
    d
}
pub fn same(names: impl IntoIterator<Item = impl Into<String>>) -> Vec<(String, String)> {
    names.into_iter().map(|n| n.into()).map(|n: String| (n.clone(), n)).collect()
}
/// Choose a font. The value is "Name", or "Name 11" with sizes.
pub fn font(value: &str, sizes: bool, change: impl Fn(&str) + 'static) -> gtk::FontDialogButton {
    let b = gtk::FontDialogButton::new(Some(gtk::FontDialog::new()));
    b.set_level(if sizes { gtk::FontLevel::Font } else { gtk::FontLevel::Family });
    let mut desc = if sizes { pango::FontDescription::from_string(value) } else { pango::FontDescription::new() };
    if !sizes {
        desc.set_family(value);
    }
    b.set_font_desc(&desc);
    b.connect_font_desc_notify(move |b| {
        if let Some(desc) = b.font_desc() {
            change(&if sizes { desc.to_string() } else { desc.family().unwrap_or_default().to_string() });
        }
    });
    b
}
/// A color button with the code next to it.
pub fn color(value: &str, change: impl Fn(&str) + 'static) -> gtk::Box {
    let hex = |c: &gdk::RGBA| {
        let part = |v: f32| (v * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", part(c.red()), part(c.green()), part(c.blue()))
    };
    let dialog = gtk::ColorDialog::builder().with_alpha(false).build();
    let b = gtk::ColorDialogButton::new(Some(dialog));
    if let Ok(rgba) = gdk::RGBA::parse(value) {
        b.set_rgba(&rgba);
    }
    let text = gtk::Entry::builder().text(value).width_chars(9).max_width_chars(9).build();
    let (b2, change) = (b.clone(), Rc::new(change));
    let change2 = change.clone();
    text.connect_changed(move |e| {
        let t = e.text();
        if is_color(&t) || (t.len() == 9 && gdk::RGBA::parse(t.as_str()).is_ok()) {
            if hex(&b2.rgba()) != t.to_lowercase() {
                b2.set_rgba(&gdk::RGBA::parse(t.as_str()).unwrap());
            }
            change(&t);
        }
    });
    let t2 = text.clone();
    b.connect_rgba_notify(move |b| {
        let new = hex(&b.rgba());
        if t2.text().to_lowercase() != new && !(t2.text().len() == 9 && t2.has_focus()) {
            t2.set_text(&new);
            change2(&new);
        }
    });
    beside(&[b.upcast_ref(), text.upcast_ref()])
}
/// Sends its value at most ten times a second.
pub fn slider(value: i32, low: i32, high: i32, change: impl Fn(i32) + 'static) -> gtk::Box {
    slider_with(value, low, high, |v| format!("{v}%"), change).0
}
/// Also returns the slider itself.
pub fn slider_with(value: i32, low: i32, high: i32, show: impl Fn(i32) -> String + 'static, change: impl Fn(i32) + 'static) -> (gtk::Box, gtk::Scale) {
    let s = gtk::Scale::with_range(gtk::Orientation::Horizontal, low as f64, high as f64, 1.0);
    s.set_value(value as f64);
    s.set_width_request(230);
    no_scroll(&s);
    let text = gtk::Label::builder().label(show(value)).width_chars(5).xalign(1.0).build();
    let (t, waiting, change) = (text.clone(), Rc::new(Cell::new(false)), Rc::new(change));
    s.connect_value_changed(move |s| {
        TOUCHED.set(Some(Instant::now()));
        t.set_text(&show(s.value() as i32));
        if !waiting.replace(true) {
            let (s, waiting, change) = (s.clone(), waiting.clone(), change.clone());
            glib::timeout_add_local_once(Duration::from_millis(100), move || {
                waiting.set(false);
                change(s.value() as i32);
            });
        }
    });
    (beside(&[s.upcast_ref(), text.upcast_ref()]), s)
}
pub fn meter(part: f64) -> gtk::ProgressBar {
    gtk::ProgressBar::builder().fraction(part.clamp(0.0, 1.0)).width_request(180).valign(gtk::Align::Center).build()
}

// ---------- pictures ----------
/// A cropped thumbnail, decoded in the background.
pub fn thumb(path: Option<PathBuf>, width: i32, height: i32) -> gtk::Picture {
    let p = gtk::Picture::builder().width_request(width).height_request(height).content_fit(gtk::ContentFit::Cover).overflow(gtk::Overflow::Hidden).build();
    p.set_can_shrink(true);
    p.set_halign(gtk::Align::Center);
    p.set_valign(gtk::Align::Center);
    p.add_css_class("thumb");
    if let Some(path) = path {
        let weak = p.downgrade();
        work(
            move || {
                let (w, h) = gdk_pixbuf::Pixbuf::file_info(&path).map(|i| (i.1, i.2)).ok_or("No picture")?;
                let scale = (width as f64 * 1.5 / w as f64).max(height as f64 * 1.5 / h as f64).min(1.0);
                let (w, h) = ((w as f64 * scale).ceil() as i32, (h as f64 * scale).ceil() as i32);
                let b = gdk_pixbuf::Pixbuf::from_file_at_scale(&path, w.max(1), h.max(1), false).map_err(|e| e.to_string())?;
                // Cropped here, because a Picture asks for the size of the whole image
                let (cw, ch) = ((width as f64 * 1.5) as i32, (height as f64 * 1.5) as i32);
                let (cw, ch) = (cw.min(b.width()), ch.min(b.height()));
                let b = b.new_subpixbuf((b.width() - cw) / 2, (b.height() - ch) / 2, cw, ch).copy().ok_or("No memory")?;
                Ok((b.read_pixel_bytes(), b.width(), b.height(), b.rowstride(), b.has_alpha()))
            },
            move |done| {
                if let (Some(p), Ok((bytes, w, h, stride, alpha))) = (weak.upgrade(), done) {
                    let format = if alpha { gdk::MemoryFormat::R8g8b8a8 } else { gdk::MemoryFormat::R8g8b8 };
                    p.set_paintable(Some(&gdk::MemoryTexture::new(w, h, format, &bytes, stride as usize)));
                }
            },
        );
    }
    p
}

pub fn cards() -> gtk::FlowBox {
    gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::Single).homogeneous(true).max_children_per_line(6).min_children_per_line(3).column_spacing(4).row_spacing(4).halign(gtk::Align::Start).build()
}
/// Adds a picture with a name, and optional dots in the colors of a theme.
pub fn add_card(cards: &gtk::FlowBox, name: &str, id: &str, picture: Option<PathBuf>, dots: &[String], selected: bool) {
    let b = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(7).build();
    let over = gtk::Overlay::builder().child(&thumb(picture, 184, 104)).halign(gtk::Align::Center).build();
    if !dots.is_empty() {
        let dots = dots.to_vec();
        let area = gtk::DrawingArea::builder().content_width(18 * dots.len() as i32).content_height(14).halign(gtk::Align::Start).valign(gtk::Align::End).margin_start(9).margin_bottom(9).build();
        area.set_draw_func(move |_, c, _, _| {
            for (i, d) in dots.iter().enumerate() {
                if let Ok(rgba) = gdk::RGBA::parse(d.as_str()) {
                    c.set_source_rgb(rgba.red() as f64, rgba.green() as f64, rgba.blue() as f64);
                    c.arc(7.0 + 18.0 * i as f64, 7.0, 6.5, 0.0, std::f64::consts::TAU);
                    let _ = c.fill();
                }
            }
        });
        over.add_overlay(&area);
    }
    b.append(&over);
    b.append(&gtk::Label::builder().label(name).ellipsize(pango::EllipsizeMode::End).max_width_chars(20).build());
    let child = gtk::FlowBoxChild::builder().child(&b).build();
    child.set_widget_name(id);
    child.update_property(&[gtk::accessible::Property::Label(name)]);
    cards.append(&child);
    if selected {
        cards.select_child(&child);
    }
}

// ---------- questions ----------
pub type Win = gtk::ApplicationWindow;

/// A question or message in the look of the app. Escape and closing count as the first button.
pub fn dialog(window: &Win, title: &str, text: &str, buttons: &[&str], strong: usize, then: impl FnOnce(usize) + 'static) {
    let w = gtk::Window::builder().transient_for(window).modal(true).title(window.title().unwrap_or_default()).default_width(430).resizable(false).build();
    w.add_css_class("root");
    let b = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(10).margin_top(22).margin_bottom(20).margin_start(24).margin_end(24).build();
    let head = heading(title);
    head.set_margin_top(0);
    b.append(&head);
    if !text.is_empty() {
        let detail = label(text, "");
        detail.set_selectable(true);
        detail.set_can_focus(false);
        b.append(&detail);
    }
    let line = gtk::Box::builder().spacing(8).halign(gtk::Align::End).margin_top(10).build();
    let answer = Rc::new(Cell::new(0));
    for (i, name) in buttons.iter().enumerate() {
        let (w1, answer) = (w.clone(), answer.clone());
        let one = button(name, move || {
            answer.set(i);
            w1.close();
        });
        if i == strong {
            one.add_css_class("primary");
        }
        line.append(&one);
        if i == 0 {
            gtk::prelude::GtkWindowExt::set_focus(&w, Some(&one));
        }
    }
    b.append(&line);
    w.set_child(Some(&b));
    close_on_escape(&w);
    let then = Cell::new(Some(then));
    w.connect_close_request(move |_| {
        if let Some(then) = then.take() {
            let i = answer.get();
            glib::idle_add_local_once(move || then(i));
        }
        glib::Propagation::Proceed
    });
    w.present();
}
fn close_on_escape(w: &gtk::Window) {
    let keys = gtk::EventControllerKey::new();
    let w2 = w.clone();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape {
            w2.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    w.add_controller(keys);
}
pub fn problem(window: &Win, title: &str, text: &str) {
    eprintln!("{title}: {text}");
    dialog(window, title, text, &["OK"], 0, |_| {});
}
/// Shows text that can be copied.
pub fn inform(window: &Win, title: &str, text: &str) {
    dialog(window, title, text, &["Close"], 0, |_| {});
}
/// Calls `yes` only if the person agrees.
pub fn sure(window: &Win, text: &str, action: &str, yes: impl FnOnce() + 'static) {
    dialog(window, text, "", &["Cancel", action], 1, move |i| {
        if i == 1 {
            yes();
        }
    });
}
/// Asks for a line of text. Empty answers count.
pub fn ask(window: &Win, title: &str, text: &str, start: &str, secret: bool, then: impl FnOnce(String) + 'static) {
    let w = gtk::Window::builder().transient_for(window).modal(true).title(title).default_width(400).resizable(false).build();
    w.add_css_class("root");
    let b = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).margin_top(20).margin_bottom(20).margin_start(20).margin_end(20).build();
    b.append(&label(text, ""));
    let field: gtk::Editable = if secret {
        gtk::PasswordEntry::builder().show_peek_icon(true).activates_default(true).build().upcast()
    } else {
        gtk::Entry::builder().activates_default(true).build().upcast()
    };
    field.set_text(start);
    b.append(&field);
    let (w1, w2, f) = (w.clone(), w.clone(), field.clone());
    let then = Rc::new(RefCell::new(Some(then)));
    let ok = button("OK", move || {
        let answer = f.text().to_string();
        w1.close();
        if let Some(then) = then.borrow_mut().take() {
            then(answer);
        }
    });
    ok.add_css_class("primary");
    let line = beside(&[button("Cancel", move || w2.close()).upcast_ref(), ok.upcast_ref()]);
    line.set_halign(gtk::Align::End);
    b.append(&line);
    w.set_child(Some(&b));
    w.set_default_widget(Some(&ok));
    close_on_escape(&w);
    w.present();
    field.grab_focus();
}
pub fn choose_file(window: &Win, title: &str, kind: &str, endings: &[&str], folder: &Path, then: impl FnOnce(PathBuf) + 'static) {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(kind));
    for e in endings {
        filter.add_suffix(e);
    }
    let list = gio::ListStore::new::<gtk::FileFilter>();
    list.append(&filter);
    let d = gtk::FileDialog::builder().title(title).modal(true).filters(&list).build();
    if folder.is_dir() {
        d.set_initial_folder(Some(&gio::File::for_path(folder)));
    }
    d.open(Some(window), gio::Cancellable::NONE, move |file| {
        if let Some(path) = file.ok().and_then(|f| f.path()) {
            then(path);
        }
    });
}
pub const PICTURES: &[&str] = &["png", "jpg", "jpeg", "webp"];
pub fn pictures_folder() -> PathBuf {
    let home = crate::system::home();
    [home.join("Pictures/Wallpapers"), home.join("Pictures")].into_iter().find(|p| p.is_dir()).unwrap_or(home)
}

// ---------- the window ----------
/// One entry of the sidebar: name, icon and pages. Several pages become tabs.
pub struct Group {
    pub name: &'static str,
    pub icon: &'static str,
    pub pages: &'static [&'static str],
}
pub type Groups = &'static [Group];

/// The sidebar and the tabs above the page.
pub struct Nav {
    pub list: gtk::ListBox,
    tabs: gtk::Box,
    groups: Groups,
    page: RefCell<String>,
    /// The page last seen in each group
    last: RefCell<HashMap<usize, &'static str>>,
    #[allow(clippy::type_complexity)]
    show: RefCell<Option<Rc<dyn Fn(&str)>>>,
}
impl Nav {
    fn new(groups: Groups) -> Rc<Nav> {
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::Browse).build();
        list.add_css_class("nav");
        for g in groups {
            let line = gtk::Box::builder().spacing(12).build();
            line.append(&gtk::Image::from_icon_name(g.icon));
            line.append(&label(g.name, ""));
            let r = gtk::ListBoxRow::builder().child(&line).build();
            r.update_property(&[gtk::accessible::Property::Label(g.name)]);
            if g.pages.len() > 1 {
                r.set_tooltip_text(Some(&g.pages.join(", ")));
            }
            list.append(&r);
        }
        let tabs = gtk::Box::builder().spacing(4).visible(false).build();
        tabs.add_css_class("tabs");
        let me = Rc::new(Nav { list, tabs, groups, page: RefCell::default(), last: RefCell::default(), show: RefCell::default() });
        let nav = me.clone();
        me.list.connect_row_selected(move |_, row| {
            let Some(i) = row.map(|r| r.index() as usize) else { return };
            let g = &nav.groups[i];
            if !g.pages.contains(&nav.page.borrow().as_str()) {
                let page = nav.last.borrow().get(&i).copied().unwrap_or(g.pages[0]);
                nav.go(page);
            }
        });
        me
    }
    pub fn on_page(&self, show: impl Fn(&str) + 'static) {
        *self.show.borrow_mut() = Some(Rc::new(show));
    }
    pub fn go(self: &Rc<Self>, page: &str) {
        let Some((i, page)) = self.groups.iter().enumerate().find_map(|(i, g)| Some((i, *g.pages.iter().find(|p| **p == page)?))) else { return };
        *self.page.borrow_mut() = page.to_owned();
        self.last.borrow_mut().insert(i, page);
        self.list.select_row(self.list.row_at_index(i as i32).as_ref());
        clear(&self.tabs);
        let pages = self.groups[i].pages;
        self.tabs.set_visible(pages.len() > 1);
        for name in pages {
            let nav = self.clone();
            let tab = button(name, move || nav.go(name));
            tab.add_css_class("tab");
            if *name == page {
                tab.add_css_class("current");
                tab.update_state(&[gtk::accessible::State::Selected(Some(true))]);
            }
            self.tabs.append(&tab);
        }
        let show = self.show.borrow().clone();
        if let Some(show) = show {
            show(page);
        }
    }
    /// Move to the next or previous tab.
    fn turn(self: &Rc<Self>, by: i32) {
        let now = self.page.borrow().clone();
        if let Some(pages) = self.groups.iter().map(|g| g.pages).find(|p| p.contains(&now.as_str())) {
            let i = pages.iter().position(|p| *p == now).unwrap_or(0) as i32;
            self.go(pages[(i + by).rem_euclid(pages.len() as i32) as usize]);
        }
    }
}

pub struct Shell {
    pub window: Win,
    pub nav: Rc<Nav>,
    pub stack: gtk::Stack,
    pub side: gtk::Box,
    pub status: gtk::Label,
    pub undo: gtk::Button,
    pub preview: gtk::Button,
    pub save: gtk::Button,
}
impl Shell {
    pub fn new(app: &gtk::Application, title: &str, groups: Groups) -> Shell {
        let window = Win::builder().application(app).title(title).default_width(1120).default_height(780).build();
        window.add_css_class("root");
        let side = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).width_request(214).build();
        side.add_css_class("side");
        side.append(&label(title, "brand"));
        let nav = Nav::new(groups);
        side.append(&gtk::ScrolledWindow::builder().child(&nav.list).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build());
        let stack = gtk::Stack::builder().hexpand(true).vexpand(true).transition_type(gtk::StackTransitionType::Crossfade).transition_duration(110).build();
        let status = label("", "hint");
        status.set_hexpand(true);
        let (undo, preview, save) = (gtk::Button::with_label("Undo last save"), gtk::Button::with_label("Preview"), gtk::Button::with_label("Save"));
        save.add_css_class("primary");
        let foot = gtk::Box::builder().spacing(8).build();
        foot.add_css_class("foot");
        for w in [status.upcast_ref::<gtk::Widget>(), undo.upcast_ref(), preview.upcast_ref(), save.upcast_ref()] {
            foot.append(w);
        }
        let right = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
        right.append(&nav.tabs);
        right.append(&stack);
        right.append(&foot);
        let both = gtk::Box::builder().build();
        both.append(&side);
        both.append(&right);
        window.set_child(Some(&both));
        // Ctrl+S saves
        let keys = gtk::ShortcutController::new();
        keys.set_scope(gtk::ShortcutScope::Global);
        let s = save.clone();
        let action = gtk::CallbackAction::new(move |_, _| {
            s.emit_clicked();
            glib::Propagation::Stop
        });
        keys.add_shortcut(gtk::Shortcut::new(gtk::ShortcutTrigger::parse_string("<Control>s"), Some(action)));
        for (key, by) in [("<Control>Page_Down", 1), ("<Control>Page_Up", -1)] {
            let nav = nav.clone();
            let action = gtk::CallbackAction::new(move |_, _| {
                nav.turn(by);
                glib::Propagation::Stop
            });
            keys.add_shortcut(gtk::Shortcut::new(gtk::ShortcutTrigger::parse_string(key), Some(action)));
        }
        window.add_controller(keys);
        Shell { window, nav, stack, side, status, undo, preview, save }
    }
    pub fn go(&self, page: &str) {
        self.nav.go(page);
    }
}

/// A scrolling page and the box its rows go into.
pub fn page(title: &str, hint: &str) -> (gtk::ScrolledWindow, gtk::Box) {
    let column = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).margin_top(24).margin_bottom(24).margin_start(28).margin_end(28).build();
    column.append(&label(title, "page-title"));
    if !hint.is_empty() {
        column.append(&label(hint, "hint"));
    }
    let area = gtk::ScrolledWindow::builder().child(&column).hscrollbar_policy(gtk::PolicyType::Never).build();
    (area, column)
}
pub fn clear(b: &gtk::Box) {
    while let Some(child) = b.first_child() {
        b.remove(&child);
    }
}
