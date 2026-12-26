use super::*;
use background::{pref, row, set};
use std::cell::Cell;
thread_local! {
static DARK: Cell<Option<bool>>=const{Cell::new(None)};
static SIZE: Cell<usize>=Cell::new(pref("size",1).min(2));
}
pub fn size() -> usize {
    SIZE.get()
}
pub fn selected() -> usize {
    pref("theme", 0).min(20)
}
pub fn resolve(i: usize) -> usize {
    if i != 20 {
        return i.min(19);
    }
    let dark = DARK.get().unwrap_or_else(|| {
        gtk::Settings::default().is_some_and(|s| {
            s.is_gtk_application_prefer_dark_theme()
                || s.gtk_theme_name()
                    .is_some_and(|s| s.to_lowercase().contains("dark"))
        })
    });
    if dark {
        0
    } else {
        18
    }
}
fn scheme(css: &gtk::CssProvider, value: &glib::Variant) {
    let n = value
        .as_variant()
        .unwrap_or_else(|| value.clone())
        .get::<u32>();
    DARK.set(match n {
        Some(1) => Some(true),
        Some(2) => Some(false),
        _ => None,
    });
    if selected() == 20 {
        theme(css, 20)
    }
}
pub fn watch(win: &gtk::ApplicationWindow, css: &gtk::CssProvider) {
    const SERVICE: &str = "org.freedesktop.portal.Desktop";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const IFACE: &str = "org.freedesktop.portal.Settings";
    const NS: &str = "org.freedesktop.appearance";
    let Some(bus) = win.application().and_then(|a| a.dbus_connection()) else {
        return;
    };
    let provider = css.clone();
    bus.call(
        Some(SERVICE),
        PATH,
        IFACE,
        "ReadOne",
        Some(&(NS, "color-scheme").to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        2000,
        None::<&gio::Cancellable>,
        move |result| {
            if let Ok(v) = result {
                if v.n_children() == 1 {
                    scheme(&provider, &v.child_value(0))
                }
            }
        },
    );
    let provider = css.clone();
    let id = bus.subscribe_to_signal(
        Some(SERVICE),
        Some(IFACE),
        Some("SettingChanged"),
        Some(PATH),
        Some(NS),
        gio::DBusSignalFlags::NONE,
        move |signal| {
            let v = signal.parameters;
            if v.n_children() == 3 && v.child_value(1).str() == Some("color-scheme") {
                scheme(&provider, &v.child_value(2))
            }
        },
    );
    let id = Cell::new(Some(id));
    win.connect_destroy(move |_| {
        if let Some(i) = id.take() {
            drop(i)
        }
    });
}
fn rgb(value: &str) -> Option<u32> {
    if value.len() != 6 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(value, 16).ok()
}
pub fn accent(base: &str) -> String {
    fs::read_to_string(config().with_file_name("accent"))
        .ok()
        .filter(|s| rgb(s).is_some())
        .unwrap_or_else(|| base.to_string())
}
pub fn ink(hex: &str) -> &'static str {
    let v = rgb(hex).unwrap_or_default();
    let channel = |s: u32| {
        let a = ((v >> s) & 255) as f64 / 255.;
        if a <= 0.04045 {
            a / 12.92
        } else {
            ((a + 0.055) / 1.055).powf(2.4)
        }
    };
    if 0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0) > 0.179 {
        "000000"
    } else {
        "ffffff"
    }
}
pub fn transition(stack: &gtk::Stack) {
    stack.set_transition_type(if pref("motion", 1) == 1 {
        gtk::StackTransitionType::Crossfade
    } else {
        gtk::StackTransitionType::None
    });
    stack.set_transition_duration(170)
}
pub fn settings(p: &Panel, css: &gtk::CssProvider) {
    let panel = Panel::new(Vertical, 10);
    panel.add_css_class("card");
    panel.append(&label("Внешний вид", "head"));
    let sizes = gtk::DropDown::from_strings(&[tr("Компактные"), tr("Обычные"), tr("Крупные")]);
    sizes.set_selected(size() as u32);
    let provider = css.clone();
    sizes.connect_selected_notify(move |d| {
        let n = d.selected() as usize;
        if n < 3 && set("size", n) {
            SIZE.set(n);
            theme(&provider, selected())
        }
    });
    row(&panel, "Размер карточек", &sizes);
    let motion = gtk::Switch::new();
    motion.set_active(pref("motion", 1) == 1);
    motion.connect_active_notify(|b| {
        if set("motion", b.is_active() as usize) {
            if let Some(s) = b
                .ancestor(gtk::Stack::static_type())
                .and_then(|s| s.downcast::<gtk::Stack>().ok())
            {
                transition(&s)
            }
        }
    });
    row(&panel, "Анимация переходов", &motion);
    let opacity = gtk::Scale::with_range(Horizontal, 75., 100., 1.);
    opacity.set_size_request(220, -1);
    opacity.set_draw_value(true);
    opacity.set_digits(0);
    opacity.set_value(pref("opacity", 100).clamp(75, 100) as f64);
    opacity.connect_value_changed(|s| {
        if let Some(w) = s.root().and_then(|r| r.downcast::<gtk::Window>().ok()) {
            w.set_opacity(s.value() / 100.);
            set("opacity", s.value() as usize);
        }
    });
    row(&panel, "Непрозрачность окна (%)", &opacity);
    let controls = Panel::new(Horizontal, 8);
    let default = || {
        THEMES
            .lines()
            .nth(resolve(selected()))
            .unwrap()
            .split_whitespace()
            .nth(3)
            .unwrap()
    };
    let color =
        gtk::ColorButton::with_rgba(&gdk::RGBA::parse(format!("#{}", accent(default()))).unwrap());
    color.set_use_alpha(false);
    let provider = css.clone();
    color.connect_color_set(move |b| {
        let c = b.rgba();
        let text = format!(
            "{:02x}{:02x}{:02x}",
            (255. * c.red()).round() as u8,
            (255. * c.green()).round() as u8,
            (255. * c.blue()).round() as u8
        );
        if glib::file_set_contents(config().with_file_name("accent"), text.as_bytes()).is_ok() {
            theme(&provider, selected())
        }
    });
    controls.append(&color);
    let provider = css.clone();
    let weak = color.downgrade();
    controls.append(&button("Сбросить", move || {
        let _ = fs::remove_file(config().with_file_name("accent"));
        theme(&provider, selected());
        if let Some(c) = weak.upgrade() {
            c.set_rgba(&gdk::RGBA::parse(format!("#{}", default())).unwrap())
        }
    }));
    row(&panel, "Акцентный цвет", &controls);
    p.append(&panel);
}
#[test]
fn colors() {
    assert_eq!(ink("ffffff"), "000000");
    assert_eq!(ink("000000"), "ffffff");
    assert_eq!(rgb("aabbcc"), Some(0xaabbcc));
    assert_eq!(rgb("bad;{}"), None);
    DARK.set(Some(true));
    assert_eq!(resolve(20), 0);
    DARK.set(Some(false));
    assert_eq!(resolve(20), 18);
}
