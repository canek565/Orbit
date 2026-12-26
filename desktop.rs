use super::*;
use std::io;
pub fn install() -> io::Result<()> {
    let base = glib::user_data_dir().join("plasma/plasmoids/io.github.canek565.orbitupdates");
    fs::create_dir_all(base.join("contents/ui"))?;
    for (name, bytes) in [
        (
            "contents/ui/main.qml",
            include_bytes!("plasma/contents/ui/main.qml").as_slice(),
        ),
        (
            "contents/ui/orbit.svg",
            include_bytes!("orbit.svg").as_slice(),
        ),
        (
            "metadata.json",
            include_bytes!("plasma/metadata.json").as_slice(),
        ),
    ] {
        glib::file_set_contents(base.join(name), bytes).map_err(io::Error::other)?
    }
    Ok(())
}
pub fn actions(app: &gtk::Application) {
    for (name, page) in [("updates", "Обновления"), ("history", "История")] {
        let action = gio::SimpleAction::new(name, None);
        let weak = app.downgrade();
        action.connect_activate(move |_, _| {
            if let Some(app) = weak.upgrade() {
                app.activate();
                home::go(page)
            }
        });
        app.add_action(&action)
    }
}
pub fn settings(p: &Panel) {
    let exp = gtk::Expander::new(Some("Уведомления и виджет KDE"));
    let panel = Panel::new(Vertical, 10);
    exp.add_css_class("card");
    for (title, key, default) in [
        ("Обновления приложений и DriverRadar", "notify-updates", 1),
        ("Новинки каталогов и GitHub", "notify-news", 1),
        ("Результаты установки и удаления", "notify-jobs", 1),
        ("Проверять пакеты в фоне для виджета", "widget-scan", 0),
    ] {
        let switch = gtk::Switch::new();
        switch.set_active(background::pref(key, default) == 1);
        switch.connect_active_notify(move |b| {
            let v = b.is_active() as usize;
            if background::pref(key, default) == v {
                return;
            }
            if !background::set(key, v) {
                b.set_active(v == 0);
                return;
            }
            if key == "widget-scan" && v == 1 {
                maintenance::background_scan()
            }
        });
        background::row(&panel, title, &switch);
    }
    if exists("kpackagetool6") {
        let b = Button::with_label("Установить виджет Plasma 6");
        b.connect_clicked(|b| match install() {
            Ok(()) => b.set_label("Виджет установлен"),
            Err(e) => b.set_label(&e.to_string()),
        });
        panel.append(&b);
        let l=label("В меню панели KDE выберите «Добавить виджеты» и найдите Orbit Store. Виджет показывает последнюю проверку. Фоновые проверки идут по расписанию каталогов, пока открыт Orbit.","hint");
        l.set_wrap(true);
        l.set_max_width_chars(70);
        panel.append(&l)
    }
    exp.set_child(Some(&panel));
    p.append(&exp)
}
pub fn publish(mut names: Vec<String>, partial: bool, notify: bool) {
    if let Some(name) = radar::pending() {
        names.push(name)
    }
    names.sort();
    let count = names.len();
    let path = glib::user_cache_dir().join("orbit-store/widget.json");
    let previous = fs::read(&path)
        .ok()
        .and_then(|d| serde_json::from_slice::<Value>(&d).ok())
        .unwrap_or_default();
    let digest =
        glib::compute_checksum_for_data(glib::ChecksumType::Sha256, names.join("\n").as_bytes())
            .unwrap()
            .to_string();
    names.truncate(5);
    let data = serde_json::json!({"count":count,"partial":partial,"time":glib::real_time()/1_000_000,"items":names,"digest":digest});
    if fs::create_dir_all(path.parent().unwrap()).is_err()
        || glib::file_set_contents(path, data.to_string().as_bytes()).is_err()
    {
        return;
    }
    if notify
        && count > 0
        && !partial
        && previous["digest"] != data["digest"]
        && background::pref("notify-updates", 1) == 1
    {
        if let Some(app) = gio::Application::default() {
            let n = gio::Notification::new(&format!("Orbit Store · доступно обновлений · {count}"));
            n.set_body(Some(&names.join("\n")));
            n.set_default_action("app.updates");
            app.send_notification(Some("orbit-updates"), &n)
        }
    }
}
#[test]
fn widget_metadata() {
    let meta: Value = serde_json::from_str(include_str!("plasma/metadata.json")).unwrap();
    assert_eq!(meta["KPlugin"]["Version"], VERSION);
    assert_eq!(meta["KPlugin"]["Id"], "io.github.canek565.orbitupdates");
    assert_eq!(
        include_bytes!("orbit.svg"),
        include_bytes!("plasma/contents/ui/orbit.svg")
    );
}
