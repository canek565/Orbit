use super::*;
use std::cell::Cell;
use std::time::Duration;
const INTERVALS: [u64; 5] = [0, 1800, 3600, 21600, 86400];
thread_local! {
 static RATE:Cell<usize>=Cell::new(pref("interval",1).min(4));
 static AUTO:Cell<bool>=Cell::new(pref("auto-flatpak",0)==1);
 static TRAY:Cell<bool>=Cell::new(pref("hide-in-tray",0)==1);
 static READY:Cell<bool>=const{Cell::new(false)};
 static STARTED:Cell<bool>=const{Cell::new(false)};
 static LAST:Cell<i64>=Cell::new(glib::monotonic_time());
 static NEXT:Cell<i64>=const { Cell::new(0) }; static CHECKING:Cell<bool>=const {Cell::new(false)};
}
pub(super) fn pref(name: &str, default: usize) -> usize {
    fs::read_to_string(config().with_file_name(name))
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(default)
}
pub(super) fn set(name: &str, value: usize) -> bool {
    let path = config().with_file_name(name);
    fs::create_dir_all(path.parent().unwrap()).is_ok()
        && glib::file_set_contents(path, value.to_string().as_bytes()).is_ok()
}
fn targets(data: Option<String>, held: impl Fn(&str) -> bool) -> Vec<String> {
    let mut ids = std::collections::BTreeSet::new();
    for id in data.as_deref().unwrap_or("").lines().map(str::trim) {
        if id.contains('.') && valid(id) && !held(id) {
            ids.insert(id.to_string());
        }
    }
    ids.into_iter().collect()
}
fn auto_check() {
    if !AUTO.get()
        || CHECKING.get()
        || jobs::busy()
        || glib::monotonic_time() < NEXT.get()
        || !exists("flatpak")
        || std::path::Path::new("/.flatpak-info").exists()
    {
        return;
    }
    CHECKING.set(true);
    task(
        || {
            feeds::output(
                "flatpak",
                &[
                    "remote-ls",
                    "--user",
                    "--updates",
                    "--app",
                    "--columns=application",
                ],
            )
        },
        |data| {
            let ids = targets(data, |id| pref(&format!("hold-{id}"), 0) == 1);
            let found = !ids.is_empty();
            CHECKING.set(false);
            if !AUTO.get() || (found && jobs::busy()) {
                return;
            }
            NEXT.set(glib::monotonic_time() + 900_000_000);
            if found {
                jobs::start(
                    ["flatpak", "update", "--user", "--app"]
                        .map(String::from)
                        .into_iter()
                        .chain(ids)
                        .collect(),
                )
            }
        },
    );
}
fn tick() {
    let secs = INTERVALS[RATE.get()];
    if secs != 0 && glib::monotonic_time() - LAST.get() >= secs as i64 * 1_000_000 {
        LAST.set(glib::monotonic_time());
        feeds::init();
        projects::check();
        following::check();
        radar::scheduled();
        maintenance::background_scan();
    }
    auto_check();
}
pub fn init() {
    if STARTED.replace(true) {
        return;
    }
    maintenance::background_scan();
    auto_check();
    glib::timeout_add_local(Duration::from_secs(30), || {
        tick();
        glib::ControlFlow::Continue
    });
}
pub(super) fn row(p: &Panel, title: &str, widget: &impl IsA<gtk::Widget>) {
    let r = Panel::new(Horizontal, 12);
    let l = label(title, "strong");
    l.set_wrap(true);
    l.set_hexpand(true);
    r.append(&l);
    r.append(widget);
    p.append(&r);
}
pub fn settings(p: &Panel) {
    let card = Panel::new(Vertical, 10);
    card.add_css_class("card");
    card.append(&label("Фоновая работа", "head"));
    let interval =
        gtk::DropDown::from_strings(&[tr("При запуске"), "30 min", "1 h", "6 h", "24 h"]);
    interval.set_selected(RATE.get() as u32);
    interval.connect_selected_notify(|d| {
        let i = d.selected() as usize;
        if i < INTERVALS.len() && set("interval", i) {
            RATE.set(i);
            LAST.set(glib::monotonic_time())
        }
    });
    row(&card, "Проверка каталогов и релизов", &interval);
    let note=label("Как часто Orbit ищет новые приложения и версии на GitHub и в доступных каталогах AUR и Flathub. Проверка ничего не устанавливает.", "hint");
    note.set_wrap(true);
    note.set_max_width_chars(66);
    note.set_halign(gtk::Align::End);
    note.set_xalign(1.0);
    note.set_justify(gtk::Justification::Right);
    card.append(&note);
    let auto = gtk::Switch::new();
    auto.set_active(AUTO.get());
    auto.set_sensitive(exists("flatpak") && !std::path::Path::new("/.flatpak-info").exists());
    auto.connect_active_notify(|d| {
        let on = d.is_active();
        if on == AUTO.get() {
            return;
        }
        if set("auto-flatpak", on as usize) {
            AUTO.set(on);
            NEXT.set(0);
            auto_check()
        } else {
            d.set_active(AUTO.get())
        }
    });
    row(&card, "Автоматически обновлять мои Flatpak", &auto);
    let info=label("Orbit проверяет обновления при включении, при запуске и каждые 15 минут. Новые версии устанавливаются сразу после обнаружения, пока Orbit открыт или в трее.","hint");
    info.set_wrap(true);
    info.set_max_width_chars(75);
    card.append(&info);
    let tray = gtk::Switch::new();
    tray.set_active(TRAY.get());
    tray.set_sensitive(READY.get());
    tray.connect_active_notify(|t| {
        if set("hide-in-tray", t.is_active() as usize) {
            TRAY.set(t.is_active())
        }
    });
    row(&card, "При закрытии сворачивать в трей", &tray);
    let exit = button("Выйти из Orbit", || {
        transfers::shutdown();
        if let Some(a) = gio::Application::default() {
            a.quit()
        }
    });
    exit.set_halign(gtk::Align::Start);
    card.append(&exit);
    p.append(&card)
}
pub fn hide() -> bool {
    TRAY.get() && READY.get()
}
pub fn tray(app: &gtk::Application) {
    let Some(bus) = app.dbus_connection() else {
        return;
    };
    let Ok(node) = gio::DBusNodeInfo::for_xml(
        r#"<node><interface name="org.kde.StatusNotifierItem">
 <property name="Category" type="s" access="read"/><property name="Id" type="s" access="read"/>
 <property name="Title" type="s" access="read"/><property name="Status" type="s" access="read"/>
 <property name="IconName" type="s" access="read"/><property name="ItemIsMenu" type="b" access="read"/>
 <property name="Menu" type="o" access="read"/>
 <method name="Activate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
 <method name="SecondaryActivate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
 <method name="ContextMenu"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
 </interface></node>"#,
    ) else {
        return;
    };
    let weak = app.downgrade();
    let iface = node.lookup_interface("org.kde.StatusNotifierItem").unwrap();
    let item = bus
        .register_object("/StatusNotifierItem", &iface)
        .property(|_, _, _, _, name| match name {
            "Category" => "ApplicationStatus".to_variant(),
            "Id" => "orbit-store".to_variant(),
            "Title" => "Orbit Store".to_variant(),
            "Status" => "Active".to_variant(),
            "ItemIsMenu" => false.to_variant(),
            "Menu" => glib::variant::ObjectPath::try_from("/NO_DBUSMENU")
                .unwrap()
                .to_variant(),
            _ => "io.github.canek565.Orbit".to_variant(),
        })
        .method_call(move |_, _, _, _, method, _, call| {
            if let Some(win) = weak
                .upgrade()
                .and_then(|a| a.active_window().or_else(|| a.windows().into_iter().next()))
            {
                if method == "Activate" && win.is_visible() && win.is_active() {
                    win.hide()
                } else {
                    win.present();
                    if method != "Activate" {
                        crate::home::go("Настройки")
                    }
                }
            }
            call.return_value(None)
        })
        .build();
    if item.is_err() {
        return;
    }
    const WATCH: &str = "org.kde.StatusNotifierWatcher";
    let weak = app.downgrade();
    gio::bus_watch_name_on_connection(
        &bus,
        WATCH,
        gio::BusNameWatcherFlags::NONE,
        move |bus, _, _| {
            bus.call(
                Some(WATCH),
                "/StatusNotifierWatcher",
                WATCH,
                "RegisterStatusNotifierItem",
                Some(&("/StatusNotifierItem",).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                5000,
                None::<&gio::Cancellable>,
                |r| READY.set(r.is_ok()),
            )
        },
        move |_, _| {
            READY.set(false);
            if let Some(w) = weak
                .upgrade()
                .and_then(|a| a.active_window().or_else(|| a.windows().into_iter().next()))
            {
                if !w.is_visible() {
                    w.present()
                }
            }
        },
    );
}
#[test]
fn flatpak_updates() {
    assert!(targets(None, |_| false).is_empty());
    assert!(targets(Some("Application".into()), |_| false).is_empty());
    assert!(targets(Some("org.kde.kate".into()), |_| true).is_empty());
    assert_eq!(
        targets(
            Some("org.kde.kate\norg.kde.kate\norg.test.App\n--a.b".into()),
            |id| id == "org.test.App"
        ),
        ["org.kde.kate"]
    );
}
