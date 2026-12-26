//! The editor's window in the app on Linux: a GTK window, the app's menu bar over a drawing area that score_linux
//! draws (its pixmap put on a cairo surface at the screen's scale). The area's mouse, wheel, pinch and keys go to
//! score_linux's window, which the editor's frames read; what it asks of its window (made, taken away, a popup
//! menu, the clipboard) is done here (`Gtk`, its Shell).

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::glib::translate::IntoGlib;
use gtk::{gdk, gio, glib};
use score_core::popup::Entry;
use score_linux::{window as w, Info, Shell};
use score_scene::input::{self, Open};
use tiny_skia::Pixmap;

/// what the app adds to the window: its menu bar's model and actions; a close asked (by the window's close box);
/// a key the app's (before the editor's)
pub struct App {
    pub menu: gio::Menu,
    pub actions: gio::SimpleActionGroup,
    pub closing: fn(),
    pub key: fn(gdk::Key, gdk::ModifierType) -> bool,
    pub icon: &'static str,
}

struct Ui { window: gtk::Window, area: gtk::DrawingArea }

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
    /// the mouse over the area: where (its points), whether
    static AT: Cell<(f64, f64)> = const { Cell::new((0.0, 0.0)) };
    static OVER: Cell<bool> = const { Cell::new(false) };
    /// the keys held (their codes): a press of one of them again is its repeat
    static HELD: RefCell<HashSet<u32>> = RefCell::new(HashSet::new());
    static PINCH: Cell<f64> = const { Cell::new(1.0) };
}

pub fn install(app: App) {
    APP.set(Some(Rc::new(app)));
    w::install(Rc::new(Gtk));
}
/// the editor's window, when it's open: what dialogs are shown over
pub fn window() -> Option<gtk::Window> { UI.with_borrow(|u| u.as_ref().map(|u| u.window.clone())) }

/// the modifiers, as gfx.mouse_cap has them
pub fn keys_of(m: gdk::ModifierType) -> u32 {
    (if m.contains(gdk::ModifierType::CONTROL_MASK) { 4 } else { 0 })
        | (if m.contains(gdk::ModifierType::SHIFT_MASK) { 8 } else { 0 })
        | (if m.contains(gdk::ModifierType::ALT_MASK) { 16 } else { 0 })
        | (if m.intersects(gdk::ModifierType::SUPER_MASK | gdk::ModifierType::META_MASK) { 32 } else { 0 })
}
fn keys_now() -> u32 {
    gdk::Display::default().and_then(|d| d.default_seat()).and_then(|s| s.keyboard()).map_or(0, |k| keys_of(k.modifier_state()))
}

/// a key as Windows numbers it (0: none such: what it types is all there is of it)
pub fn vk(key: gdk::Key) -> u16 {
    use gdk::Key as K;
    let named = [
        (K::Left, 0x25), (K::KP_Left, 0x25), (K::Up, 0x26), (K::KP_Up, 0x26), (K::Right, 0x27), (K::KP_Right, 0x27), (K::Down, 0x28),
        (K::KP_Down, 0x28), (K::Home, 0x24), (K::KP_Home, 0x24), (K::End, 0x23), (K::KP_End, 0x23), (K::Page_Up, 0x21),
        (K::KP_Page_Up, 0x21), (K::Page_Down, 0x22), (K::KP_Page_Down, 0x22), (K::Insert, 0x2D), (K::KP_Insert, 0x2D),
        (K::Delete, 0x2E), (K::KP_Delete, 0x2E), (K::BackSpace, 0x08), (K::Tab, 0x09), (K::ISO_Left_Tab, 0x09),
        (K::Return, 0x0D), (K::KP_Enter, 0x0D), (K::Escape, 0x1B), (K::space, 0x20), (K::bracketleft, 0xDB), (K::bracketright, 0xDD),
    ];
    if let Some(&(_, v)) = named.iter().find(|(k, _)| *k == key) { return v }
    let f = key.into_glib();
    if (K::F1.into_glib()..=K::F12.into_glib()).contains(&f) { return 0x70 + (f - K::F1.into_glib()) as u16 }
    if (K::KP_0.into_glib()..=K::KP_9.into_glib()).contains(&f) { return 0x60 + (f - K::KP_0.into_glib()) as u16 }
    match key.to_upper().to_unicode() {
        Some(c @ 'A'..='Z') | Some(c @ '0'..='9') => c as u16,
        _ => 0,
    }
}

/// a place of the area's (points) from an event's (its surface's)
fn local(area: &gtk::DrawingArea, e: &gdk::Event) -> Option<(f64, f64)> {
    let (x, y) = e.position()?;
    let native = area.native()?;
    let (tx, ty) = native.surface_transform();
    let (ax, ay) = area.translate_coordinates(&native, 0.0, 0.0)?;
    Some((x - tx - ax, y - ty - ay))
}
fn scale(area: &gtk::DrawingArea) -> f64 { area.scale_factor().max(1) as f64 }

fn event(area: &gtk::DrawingArea, e: &gdk::Event) -> glib::Propagation {
    let k = scale(area);
    let keys = keys_of(e.modifier_state());
    let at = local(area, e).unwrap_or_else(|| AT.get());
    let (x, y) = (at.0 * k, at.1 * k);
    match e.event_type() {
        gdk::EventType::ButtonPress | gdk::EventType::ButtonRelease => {
            let Some(b) = e.downcast_ref::<gdk::ButtonEvent>() else { return glib::Propagation::Proceed };
            let bit = match b.button() { 1 => input::LEFT, 2 => input::MIDDLE, 3 => input::RIGHT, _ => return glib::Propagation::Proceed };
            let down = e.event_type() == gdk::EventType::ButtonPress;
            if down { area.grab_focus(); }
            AT.set(at);
            w::press(bit, down, x, y, keys);
            glib::Propagation::Stop
        }
        gdk::EventType::Scroll => {
            let Some(s) = e.downcast_ref::<gdk::ScrollEvent>() else { return glib::Propagation::Proceed };
            let (up, across) = match s.direction() {
                gdk::ScrollDirection::Up => (1.0, 0.0),
                gdk::ScrollDirection::Down => (-1.0, 0.0),
                gdk::ScrollDirection::Left => (0.0, -1.0),
                gdk::ScrollDirection::Right => (0.0, 1.0),
                _ => {
                    let (dx, dy) = s.deltas();
                    // (a touchpad's, in points: about 40 of them a notch)
                    let n = if s.unit() == gdk::ScrollUnit::Surface { 40.0 } else { 1.0 };
                    (-dy / n, dx / n)
                }
            };
            w::turn(x, y, up, across, keys);
            glib::Propagation::Stop
        }
        gdk::EventType::KeyPress => {
            let Some(ke) = e.downcast_ref::<gdk::KeyEvent>() else { return glib::Propagation::Proceed };
            if ke.is_modifier() { return glib::Propagation::Proceed }
            let key = ke.keyval();
            if let Some(app) = APP.with_borrow(|a| a.clone()) {
                if (app.key)(key, e.modifier_state()) { return glib::Propagation::Stop }
            }
            let repeat = !HELD.with_borrow_mut(|h| h.insert(ke.keycode()));
            let text = key.to_unicode().filter(|c| !c.is_control()).map(String::from).unwrap_or_default();
            w::key(vk(key), &text, keys, repeat);
            glib::Propagation::Stop
        }
        gdk::EventType::KeyRelease => {
            if let Some(ke) = e.downcast_ref::<gdk::KeyEvent>() { HELD.with_borrow_mut(|h| h.remove(&ke.keycode())); }
            glib::Propagation::Proceed
        }
        _ => glib::Propagation::Proceed,
    }
}

/// the window drawn: score_linux's pixmap (RGBA) as cairo's surface (ARGB, as the machine's bytes run: BGRA)
fn draw(area: &gtk::DrawingArea, cr: &gtk::cairo::Context, w: i32, h: i32) {
    let k = area.scale_factor().max(1);
    let (pw, ph) = ((w * k).max(1), (h * k).max(1));
    let Some(mut px) = Pixmap::new(pw as u32, ph as u32) else { return };
    w::paint(&mut px.as_mut());
    let Ok(mut surface) = gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, pw, ph) else { return };
    let stride = surface.stride() as usize;
    {
        let Ok(mut data) = surface.data() else { return };
        let row = pw as usize * 4;
        for (y, src) in px.data().chunks_exact(row).enumerate() {
            let out = &mut data[y * stride..y * stride + row];
            for (o, s) in out.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
                o.copy_from_slice(&if cfg!(target_endian = "little") { [s[2], s[1], s[0], s[3]] } else { [s[3], s[0], s[1], s[2]] });
            }
        }
    }
    surface.set_device_scale(k as f64, k as f64);
    if cr.set_source_surface(&surface, 0.0, 0.0).is_ok() { let _ = cr.paint(); }
}

fn close() {
    if let Some(ui) = UI.take() { ui.window.destroy() }
    HELD.with_borrow_mut(|h| h.clear());
    OVER.set(false);
}

struct Gtk;

impl Shell for Gtk {
    fn open(&self, o: &Open) -> bool {
        close();
        let Some(app) = APP.with_borrow(|a| a.clone()) else { return false };
        let window = gtk::Window::new();
        window.set_title(Some(&o.title));
        window.set_icon_name(Some(app.icon));
        window.set_default_size(if o.w >= 300 { o.w } else { 1100 }, if o.h >= 200 { o.h } else { 750 });
        window.insert_action_group("app", Some(&app.actions));
        let area = gtk::DrawingArea::new();
        area.set_hexpand(true);
        area.set_vexpand(true);
        area.set_focusable(true);
        area.set_draw_func(draw);
        let legacy = gtk::EventControllerLegacy::new();
        let a = area.clone();
        legacy.connect_event(move |_, e| event(&a, e));
        area.add_controller(legacy);
        let motion = gtk::EventControllerMotion::new();
        motion.connect_enter(|_, x, y| { AT.set((x, y)); OVER.set(true); });
        motion.connect_leave(|_| OVER.set(false));
        let a = area.clone();
        motion.connect_motion(move |_, x, y| {
            AT.set((x, y));
            let k = scale(&a);
            w::moved(x * k, y * k);
        });
        area.add_controller(motion);
        let zoom = gtk::GestureZoom::new();
        zoom.connect_begin(|_, _| PINCH.set(1.0));
        let a = area.clone();
        zoom.connect_scale_changed(move |g, s| {
            let by = s / PINCH.replace(s);
            let (x, y) = g.bounding_box_center().unwrap_or(AT.get());
            let k = scale(&a);
            w::pinch(x * k, y * k, by);
        });
        area.add_controller(zoom);
        let focus = gtk::EventControllerFocus::new();
        focus.connect_leave(|_| { HELD.with_borrow_mut(|h| h.clear()); w::lost(); });
        area.add_controller(focus);

        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.append(&gtk::PopoverMenuBar::from_model(Some(&app.menu)));
        column.append(&area);
        window.set_child(Some(&column));
        let closing = app.closing;
        window.connect_close_request(move |_| { closing(); glib::Propagation::Stop });
        window.present();
        area.grab_focus();
        UI.set(Some(Ui { window, area }));
        true
    }
    fn close(&self) { close() }
    fn info(&self) -> Option<Info> {
        UI.with_borrow(|u| {
            let u = u.as_ref()?;
            let k = scale(&u.area);
            let (mx, my) = AT.get();
            Some(Info {
                w: u.area.width() as f64 * k,
                h: u.area.height() as f64 * k,
                scale: k,
                x: 0.0,
                y: 0.0,
                fw: u.window.width() as f64,
                fh: u.window.height() as f64,
                mx: mx * k,
                my: my * k,
                docker: -1,
                keys: keys_now(),
                visible: u.window.is_visible() && u.window.is_mapped(),
                focus: u.window.is_active() && u.area.has_focus(),
                over: OVER.get(),
            })
        })
    }
    fn redraw(&self) { UI.with_borrow(|u| if let Some(u) = u { u.area.queue_draw() }) }
    fn menu(&self, x: i32, y: i32, entries: &[Entry]) -> i32 {
        let Some(area) = UI.with_borrow(|u| u.as_ref().map(|u| u.area.clone())) else { return 0 };
        if entries.is_empty() { return 0 }
        let picked = Rc::new(Cell::new(0));
        let actions = gio::SimpleActionGroup::new();
        let pick = gio::SimpleAction::new("n", Some(glib::VariantTy::INT32));
        let p = picked.clone();
        pick.connect_activate(move |_, v| p.set(v.and_then(|v| v.get::<i32>()).unwrap_or(0)));
        actions.add_action(&pick);
        let off = gio::SimpleAction::new("off", None);
        off.set_enabled(false);
        actions.add_action(&off);
        let model = model(entries, &actions, &picked);
        area.insert_action_group("pick", Some(&actions));
        let pop = gtk::PopoverMenu::from_model(Some(&model));
        pop.set_parent(&area);
        pop.set_has_arrow(false);
        pop.set_position(gtk::PositionType::Bottom);
        pop.set_halign(gtk::Align::Start);
        let k = scale(&area);
        pop.set_pointing_to(Some(&gdk::Rectangle::new((x as f64 / k) as i32, (y as f64 / k) as i32, 1, 1)));
        let lp = glib::MainLoop::new(None, false);
        let l = lp.clone();
        // (what was picked is done before the loop ends: its action may come after the popover's closing)
        pop.connect_closed(move |_| { let l = l.clone(); glib::idle_add_local_once(move || l.quit()); });
        pop.popup();
        lp.run();
        pop.unparent();
        area.insert_action_group("pick", None::<&gio::ActionGroup>);
        w::lost();
        picked.get()
    }
    fn clipboard(&self) -> Option<String> {
        let cb = gdk::Display::default()?.clipboard();
        let got: Rc<RefCell<Option<String>>> = Rc::default();
        let lp = glib::MainLoop::new(None, false);
        let (l, g) = (lp.clone(), got.clone());
        cb.read_text_async(None::<&gio::Cancellable>, move |r| {
            *g.borrow_mut() = r.ok().flatten().map(|s| s.to_string());
            l.quit();
        });
        let l = lp.clone();
        let late = glib::timeout_add_local_once(Duration::from_millis(1500), move || l.quit());
        lp.run();
        if got.borrow().is_some() { late.remove() }
        got.take()
    }
    fn set_clipboard(&self, text: &str) -> bool {
        let Some(d) = gdk::Display::default() else { return false };
        d.clipboard().set_text(text);
        true
    }
}

/// a label of gfx.showmenu's (& before a letter: its mnemonic) as GTK's (_ before it)
fn label(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '_' => out.push_str("__"),
            '&' if it.peek() == Some(&'&') => { it.next(); out.push('&') }
            '&' => out.push('_'),
            c => out.push(c),
        }
    }
    out
}
/// a shortcut as a menu shows it ("Ctrl+Shift+Z") as GTK's accelerator, when it's one
fn accel(s: &str) -> Option<String> {
    let mut parts: Vec<&str> = s.split('+').map(str::trim).collect();
    let key = parts.pop()?;
    let mut out = String::new();
    for m in parts {
        out.push_str(match m.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => "<Control>",
            "shift" => "<Shift>",
            "alt" | "opt" | "option" => "<Alt>",
            "cmd" | "super" | "win" => "<Super>",
            _ => return None,
        });
    }
    out.push_str(&match key.to_ascii_lowercase().as_str() {
        "del" | "delete" => "Delete".to_string(),
        "ins" | "insert" => "Insert".to_string(),
        "esc" | "escape" => "Escape".to_string(),
        "enter" | "return" => "Return".to_string(),
        "space" => "space".to_string(),
        "backspace" => "BackSpace".to_string(),
        "tab" => "Tab".to_string(),
        "up" | "down" | "left" | "right" | "home" | "end" => { let mut c = key.chars(); c.next().map(|f| f.to_ascii_uppercase().to_string() + &c.as_str().to_ascii_lowercase()).unwrap_or_default() }
        "pgup" | "page up" => "Page_Up".to_string(),
        "pgdn" | "page down" => "Page_Down".to_string(),
        "+" => "plus".to_string(),
        "-" => "minus".to_string(),
        "=" => "equal".to_string(),
        k if k.chars().count() == 1 => k.to_string(),
        k if k.starts_with('f') && k[1..].parse::<u8>().is_ok() => k.to_ascii_uppercase(),
        _ => return None,
    });
    gtk::accelerator_parse(&out).map(|_| out)
}

fn model(entries: &[Entry], actions: &gio::SimpleActionGroup, picked: &Rc<Cell<i32>>) -> gio::Menu {
    let menu = gio::Menu::new();
    let mut section = gio::Menu::new();
    for e in entries {
        match e {
            Entry::Separator => {
                if section.n_items() > 0 { menu.append_section(None, &section); section = gio::Menu::new(); }
            }
            Entry::Item { label: l, number, grayed, checked } => {
                let (text, keys) = l.split_once('\t').map_or((l.as_str(), None), |(a, b)| (a, Some(b)));
                let item = gio::MenuItem::new(Some(&label(text)), None);
                if *grayed {
                    item.set_detailed_action("pick.off");
                } else if *checked {
                    // (a check: a stateful action of its own)
                    let name = format!("c{number}");
                    let a = gio::SimpleAction::new_stateful(&name, None, &true.to_variant());
                    let (p, n) = (picked.clone(), *number as i32);
                    a.connect_activate(move |_, _| p.set(n));
                    actions.add_action(&a);
                    item.set_detailed_action(&format!("pick.{name}"));
                } else {
                    item.set_action_and_target_value(Some("pick.n"), Some(&(*number as i32).to_variant()));
                }
                if let Some(a) = keys.and_then(accel) { item.set_attribute_value("accel", Some(&a.to_variant())) }
                section.append_item(&item);
            }
            Entry::Submenu { label: l, entries } => section.append_submenu(Some(&label(l)), &model(entries, actions, picked)),
        }
    }
    if section.n_items() > 0 { menu.append_section(None, &section) }
    menu
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_and_keys() {
        assert_eq!(label("&Copy && paste_it"), "_Copy & paste__it");
        assert_eq!(vk(gdk::Key::a), 0x41);
        assert_eq!(vk(gdk::Key::A), 0x41);
        assert_eq!(vk(gdk::Key::_5), 0x35);
        assert_eq!(vk(gdk::Key::F3), 0x72);
        assert_eq!(vk(gdk::Key::KP_7), 0x67);
        assert_eq!(vk(gdk::Key::Left), 0x25);
        assert_eq!(vk(gdk::Key::exclam), 0);
        assert_eq!(keys_of(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK), 12);
    }
}
