use super::*;
use std::collections::BTreeMap;
type Item = [String; 5];
fn data() -> &'static BTreeMap<String, Vec<Item>> {
    static STORE: std::sync::OnceLock<BTreeMap<String, Vec<Item>>> = std::sync::OnceLock::new();
    STORE.get_or_init(|| serde_json::from_str(include_str!("snap.json")).unwrap())
}
const LABELS: [&str; 20] = [
    "Дизайн",
    "Книги",
    "Разработка",
    "Устройства",
    "Образование",
    "Развлечения",
    "Рекомендуемые",
    "Финансы",
    "Игры",
    "Здоровье",
    "Музыка",
    "Новости",
    "Оформление",
    "Фото и видео",
    "Работа",
    "Наука",
    "Безопасность",
    "Серверы",
    "Общение",
    "Утилиты",
];
thread_local! {static INDEX:std::cell::Cell<u32>=const{std::cell::Cell::new(0)};}
pub(crate) fn valid_id(n: &str) -> bool {
    n.len() <= 40
        && n.bytes().any(|b| b.is_ascii_lowercase())
        && !n.starts_with('-')
        && !n.ends_with('-')
        && !n.contains("--")
        && n.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
fn local(cat: usize, q: &str) -> BTreeMap<String, Item> {
    let mut items = BTreeMap::new();
    for (i, rows) in data().values().enumerate() {
        if cat != 0 && cat != i + 1 {
            continue;
        }
        for r in rows {
            if valid_id(&r[0])
                && (q.is_empty() || r[..4].iter().any(|f| f.to_lowercase().contains(q)))
            {
                items.insert(r[0].clone(), r.clone());
            }
        }
    }
    items
}
fn online(q: &str) -> Option<Vec<Item>> {
    let term = glib::Uri::escape_string(q, None, false);
    let arch = match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        _ => return None,
    };
    let o=Command::new("curl").args(["-q","-fsS","--max-time","15","--max-filesize","4194304","-H","Snap-Device-Series: 16","-H",&format!("Snap-Device-Architecture: {arch}"),&format!("https://api.snapcraft.io/v2/snaps/find?q={term}&fields=title,summary,confinement,publisher")]).output().ok()?;
    if !o.status.success() {
        return None;
    }
    let d: Value = serde_json::from_slice(&o.stdout).ok()?;
    Some(
        d["results"]
            .as_array()?
            .iter()
            .filter_map(|v| {
                let name = v["name"].as_str().filter(|n| valid_id(n))?;
                let s = &v["snap"];
                Some(
                    [
                        name,
                        s["title"].as_str().unwrap_or(name),
                        s["summary"].as_str().unwrap_or(""),
                        s["publisher"]["display-name"].as_str().unwrap_or(""),
                        v["revision"]["confinement"]
                            .as_str()
                            .or_else(|| s["confinement"].as_str())
                            .unwrap_or(""),
                    ]
                    .map(String::from),
                )
            })
            .collect(),
    )
}
fn repo_snapd() -> bool {
    static AVAILABLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        exists("pacman")
            && Command::new("pacman")
                .args(["-Si", "snapd"])
                .output()
                .is_ok_and(|o| o.status.success())
    })
}
pub(super) fn setup() -> Result<Vec<Vec<String>>, &'static str> {
    if std::path::Path::new("/.flatpak-info").exists() {
        return Err("Установка Snap доступна в нативной версии Orbit");
    }
    if !exists("pkexec") {
        return Err("Для установки Snap нужен Polkit (pkexec)");
    }
    let mut steps = Vec::new();
    if !exists("snap") {
        let cmd = if repo_snapd() {
            ["sudo", "pacman", "-S", "--needed", "snapd"]
                .map(String::from)
                .to_vec()
        } else if exists("pacman") {
            if aur_setup::helper().is_none() {
                return Err("Для установки snapd из AUR нужен paru или yay");
            }
            vec![
                std::env::current_exe()
                    .map_err(|_| "Не найден Orbit")?
                    .to_string_lossy()
                    .into_owned(),
                "--aur-deb".into(),
                "snapd".into(),
            ]
        } else {
            let manager = ["apt-get", "dnf", "zypper"]
                .into_iter()
                .find(|m| exists(m))
                .ok_or("Установите snapd средствами дистрибутива")?;
            vec![
                "sudo".into(),
                manager.into(),
                "install".into(),
                "snapd".into(),
            ]
        };
        steps.push(cmd);
    }
    if !std::path::Path::new("/run/snapd.socket").exists() {
        if !exists("systemctl") || !std::path::Path::new("/run/systemd/system").exists() {
            return Err("Запустите службу snapd в системе");
        }
        steps.push(
            ["sudo", "systemctl", "enable", "--now", "snapd.socket"]
                .map(String::from)
                .to_vec(),
        );
    }
    Ok(steps)
}
pub(super) fn install_command(id: &str, mode: &str) -> Option<Vec<String>> {
    if !valid_id(id) || !matches!(mode, "strict" | "classic" | "") {
        return None;
    }
    let mut cmd = ["sudo", "snap", "install"].map(String::from).to_vec();
    if mode == "classic" {
        cmd.push("--classic".into())
    }
    cmd.push(id.into());
    Some(cmd)
}
#[test]
fn snap_commands() {
    assert_eq!(
        jobs::prepare(install_command("hello-world", "strict").unwrap()),
        ["pkexec", "snap", "install", "hello-world"]
    );
    assert_eq!(install_command("code", "classic").unwrap()[3], "--classic");
    assert!(install_command("--dangerous", "strict").is_none());
    assert!(install_command("demo", "devmode").is_none());
    assert!(!install_command("demo", "")
        .unwrap()
        .contains(&"--classic".into()));
}
pub(super) const CLASSIC_NOTICE: &str =
    "Classic даёт приложению широкий доступ к системе. Продолжайте только если доверяете издателю.";
fn draw(p: &Panel, items: BTreeMap<String, Item>, q: &str) {
    while let Some(c) = p.first_child() {
        p.remove(&c)
    }
    p.append(&label(
        &format!("{} {}", items.len(), tr("пакетов")),
        "hint",
    ));
    let mut rows: Vec<_> = items.into_values().collect();
    rows.sort_by_cached_key(|r| (!r[0].starts_with(q), r[1].to_lowercase()));
    let iter = std::cell::RefCell::new(rows.into_iter());
    let weak = p.downgrade();
    let more = Button::new();
    let plan = setup();
    let group = plan.is_ok().then(|| snap_group::Group::mount(p, false));
    more.connect_clicked(move |b| {
        let Some(panel) = weak.upgrade() else { return };
        let mut iter = iter.borrow_mut();
        for [id, title, desc, author, mode] in iter.by_ref().take(30) {
            let row = Panel::new(Horizontal, 12);
            row.add_css_class("card");
            let icon = gtk::Image::from_icon_name("package-x-generic-symbolic");
            icon.set_pixel_size(34);
            if gtk::IconTheme::for_display(&gdk::Display::default().unwrap()).has_icon(&id) {
                icon.set_icon_name(Some(&id))
            }
            if let Some(app) = extended()
                .iter()
                .find(|a| a.arch == id || a.exe == id || a.name.eq_ignore_ascii_case(&title))
            {
                let image = app.icon();
                if let Some(im) = image.downcast_ref::<gtk::Image>() {
                    im.set_pixel_size(42)
                }
                row.append(&image)
            } else {
                row.append(&icon)
            }
            let col = Panel::new(Vertical, 4);
            col.set_hexpand(true);
            for (text, class) in [
                (title, "strong"),
                (desc, "hint"),
                (format!("{id}  ·  {author}  ·  {mode}"), "brand"),
            ] {
                let l = label(&text, class);
                l.set_max_width_chars(55);
                l.set_ellipsize(gtk::pango::EllipsizeMode::End);
                l.set_tooltip_text(Some(&text));
                col.append(&l)
            }
            row.append(&col);
            if let (Ok(steps), Some(cmd)) = (&plan, install_command(&id, &mode)) {
                let classic = mode == "classic";
                let b = Button::with_label(if classic {
                    "Установить Classic…"
                } else if !steps.is_empty() {
                    tr("Настроить и установить")
                } else {
                    tr("Установить")
                });
                b.add_css_class("primary");
                let controls = Panel::new(Vertical, 4);
                col.append(&controls);
                snap_library::track(&id, &b, &controls);
                if let Some(g) = &group {
                    let check = g.check(&id, &mode);
                    b.bind_property("visible", &check, "visible")
                        .sync_create()
                        .build();
                    row.prepend(&check);
                }
                let confirmed = std::cell::Cell::new(false);
                let warning = label("", "hint");
                warning.set_wrap(true);
                warning.set_max_width_chars(48);
                warning.set_visible(false);
                col.append(&warning);
                b.connect_clicked(move |button| {
                    if classic && !confirmed.replace(true) {
                        warning.set_text(tr(CLASSIC_NOTICE));
                        warning.set_visible(true);
                        button.set_label("Разрешить Classic");
                        return;
                    }
                    if jobs::busy() {
                        confirmed.set(false);
                        warning.set_text("Дождитесь завершения текущей операции");
                        warning.set_visible(true);
                        return;
                    }
                    match setup() {
                        Ok(mut steps) => {
                            steps.push(cmd.clone());
                            jobs::install_snap(steps, &id);
                            confirmed.set(false);
                            warning.set_visible(false);
                            button.set_label(if classic {
                                "Установить Classic…"
                            } else {
                                tr("Установить")
                            });
                        }
                        Err(e) => {
                            confirmed.set(false);
                            warning.set_text(e);
                            warning.set_visible(true);
                        }
                    }
                });
                row.append(&b)
            } else if plan.is_ok() {
                row.append(&label("Режим не поддерживается", "hint"))
            }
            panel.append(&row)
        }
        b.set_sensitive(iter.len() > 0)
    });
    autoload(p, more)
}
pub fn page(p: &Panel, q: &str) {
    let header = Panel::new(Horizontal, 12);
    let title = label("Snap Store", "title");
    title.set_hexpand(true);
    header.append(&title);
    let mut names = vec![tr("Все").to_owned()];
    for (idx, key) in data().keys().enumerate() {
        names.push(if LANG.get() == 0 {
            LABELS[idx].to_owned()
        } else {
            key.replace('-', " ")
        })
    }
    let menu = gtk::DropDown::from_strings(&names.iter().map(String::as_str).collect::<Vec<_>>());
    menu.set_selected(INDEX.get());
    header.append(&menu);
    p.append(&header);
    let hint = match setup() {
        Err(e) => {
            if !exists("snap") {
                aur_setup::offer(p)
            }
            Some(e)
        }
        Ok(steps) if !steps.is_empty() => {
            Some(if !exists("snap") && exists("pacman") && !repo_snapd() {
                "Orbit установит snapd из AUR с проверкой ClamAV, включит snapd.socket и установит выбранную программу."
            } else {
                "Orbit настроит snapd и включит snapd.socket перед установкой программы."
            })
        }
        _ => None,
    };
    if let Some(msg) = hint {
        let l = label(msg, "hint");
        l.set_wrap(true);
        p.append(&l)
    }
    let q = q.trim().to_lowercase();
    snap_library::mount(p, &q);
    let list = Panel::new(Vertical, 7);
    let status = label("", "hint");
    if !q.is_empty() {
        let b = Button::with_label(tr("Искать в Snap Store"));
        let term = q.clone();
        let weak = list.downgrade();
        let msg = status.clone();
        let cat = menu.clone();
        b.connect_clicked(move |b| {
            cat.set_selected(0);
            let cat = cat.clone();
            cat.set_sensitive(false);
            b.set_sensitive(false);
            msg.set_text(tr("Проверка…"));
            let term = term.clone();
            let query = term.clone();
            let b = b.clone();
            let msg = msg.clone();
            let weak = weak.clone();
            task(
                move || online(&term),
                move |res| {
                    cat.set_sensitive(true);
                    b.set_sensitive(true);
                    let Some(p) = weak.upgrade() else { return };
                    if let Some(rows) = res {
                        let mut items = local(0, &query);
                        for row in rows {
                            items.insert(row[0].clone(), row);
                        }
                        draw(&p, items, &query);
                        msg.set_text("Snap Store + Orbit")
                    } else {
                        msg.set_text(tr("Проверка недоступна"))
                    }
                },
            )
        });
        header.append(&b);
        p.append(&status)
    }
    p.append(&list);
    draw(&list, local(INDEX.get() as usize, &q), &q);
    menu.connect_selected_notify(move |m| {
        INDEX.set(m.selected());
        status.set_text("");
        draw(&list, local(INDEX.get() as usize, &q), &q)
    });
}
#[test]
fn catalog_size() {
    assert_eq!(data().len(), LABELS.len());
    assert!(local(0, "").len() > 1000);
    assert!(local(0, "firefox").contains_key("firefox"));
    assert!(!valid_id("--classic"));
    assert!(local(9, "").contains_key("0ad"));
}
#[test]
#[ignore]
fn live() {
    assert!(online("firefox").unwrap().iter().any(|r| r[0] == "firefox"));
}

#[test]
#[ignore = "requires fixture PATH and systemd"]
fn setup_fixture() {
    let steps = setup().unwrap();
    let manager = std::env::var("ORBIT_TEST_MANAGER").unwrap();
    assert_eq!(steps[0][1], manager);
    assert_eq!(steps[0].last().unwrap(), "snapd");
    assert_eq!(
        steps[1],
        ["sudo", "systemctl", "enable", "--now", "snapd.socket"]
    );
}
