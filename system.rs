use super::*;
use std::{
    collections::BTreeSet,
    io::{self, Write},
    path::Path,
};
fn cache() -> PathBuf {
    glib::user_cache_dir().join("orbit-store")
}
fn cached(root: &Path) -> Vec<PathBuf> {
    if root.is_symlink() {
        return vec![];
    }
    [
        "driver-radar.json",
        "index-AUR",
        "index-Flatpak",
        "odrs.json",
        "projects.json",
        "public-releases.json",
        "public-cursor",
    ]
    .map(|s| root.join(s))
    .into_iter()
    .chain(
        fs::read_dir(root)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|s| s.to_str())
                    .and_then(|s| s.strip_prefix("developer-"))
                    .and_then(|s| s.strip_suffix(".json"))
                    .is_some_and(following::login)
            }),
    )
    .filter(|p| !p.is_symlink() && p.is_file())
    .collect()
}
fn usage(files: &[PathBuf]) -> u64 {
    files
        .iter()
        .filter_map(|p| p.metadata().ok())
        .map(|m| m.len())
        .sum()
}
fn size(n: u64) -> String {
    if n >= 1 << 30 {
        format!("{:.1} GiB", n as f64 / 1073741824.)
    } else {
        format!("{:.1} MiB", n as f64 / 1048576.)
    }
}
fn row(p: &Panel, title: &str, desc: &str) -> Panel {
    let r = Panel::new(Horizontal, 12);
    r.add_css_class("card");
    let info = Panel::new(Vertical, 5);
    info.set_hexpand(true);
    info.append(&label(title, "section"));
    let l = label(desc, "hint");
    l.set_wrap(true);
    l.set_max_width_chars(65);
    l.set_selectable(true);
    info.append(&l);
    r.append(&info);
    p.append(&r);
    r
}
fn query(cmd: &str, args: &[&str]) -> io::Result<String> {
    let out = Command::new(cmd).args(args).output()?;
    if !out.status.success()
        && !(cmd == "pacman" && out.status.code() == Some(1) && out.stderr.is_empty())
    {
        return Err(io::Error::other(
            String::from_utf8_lossy(&out.stderr).to_string(),
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}
fn parse(txt: &str) -> io::Result<BTreeSet<String>> {
    if txt.len() > 512000 {
        return Err(io::Error::other("Слишком большой список"));
    }
    let mut ids = BTreeSet::new();
    for id in txt.lines() {
        if !valid(id) || id.split('.').count() < 3 || id.split('.').any(str::is_empty) {
            return Err(io::Error::other("Некорректный идентификатор Flatpak"));
        }
        ids.insert(id.to_owned());
    }
    Ok(ids)
}
fn save(file: &Path, data: &str) -> io::Result<()> {
    if let Some(d) = file.parent() {
        fs::create_dir_all(d)?
    }
    fs::File::create_new(file)?.write_all(data.as_bytes())
}
fn tools(p: &Panel) {
    let files = cached(&cache());
    let r=row(p,"Кэш Orbit",&format!("{}  ·  Индексы, рейтинги и сведения о релизах. После очистки потребуется повторная загрузка.",size(usage(&files))));
    let b = Button::with_label("Очистить…");
    b.set_sensitive(!files.is_empty());
    b.connect_clicked(move |b| {
        if b.label().as_deref() != Some("Подтвердить") {
            b.set_label("Подтвердить");
            return;
        }
        for f in &files {
            if let Err(e) = fs::remove_file(f) {
                b.set_label(&e.to_string());
                return;
            }
        }
        home::go("Система")
    });
    r.append(&b);
    if Path::new("/.flatpak-info").exists() {
        p.append(&label(
            "Для управления системой нужна нативная версия Orbit.",
            "hint",
        ));
        return;
    }
    let auto = glib::user_config_dir().join("autostart/io.github.canek565.Orbit.desktop");
    let entry = include_str!("io.github.canek565.Orbit.desktop").replace(
        "Exec=orbit-store",
        &format!(
            "Exec={}\nX-Orbit-Autostart=true",
            launchers::exec(&std::env::current_exe().unwrap_or_default())
                .unwrap_or("orbit-store".into())
        ),
    );
    let enabled = auto.exists();
    let r = row(
        p,
        "Автозапуск Orbit",
        "Открывать магазин при входе в систему.",
    );
    let b = Button::with_label(if enabled {
        "Выключить"
    } else {
        "Включить"
    });
    b.set_sensitive(
        !auto.is_symlink()
            && (!enabled
                || fs::read_to_string(&auto)
                    .is_ok_and(|s| s.lines().any(|l| l == "X-Orbit-Autostart=true"))),
    );
    b.connect_clicked(move |b| {
        let res = if enabled
            && fs::read_to_string(&auto)
                .is_ok_and(|s| s.lines().any(|l| l == "X-Orbit-Autostart=true"))
        {
            fs::remove_file(&auto)
        } else {
            save(&auto, &entry)
        };
        match res {
            Ok(()) => home::go("Система"),
            Err(e) => b.set_label(&e.to_string()),
        }
    });
    r.append(&b);
}
fn flat(p: &Panel, txt: String) {
    let ids: BTreeSet<_> = txt
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .filter(|(_, origin)| *origin == "flathub")
        .map(|(id, _)| id.to_owned())
        .collect();
    let path = glib::user_special_dir(glib::UserDirectory::Documents)
        .unwrap_or_else(glib::home_dir)
        .join("Orbit-Flathub.txt");
    let r=row(p,"Перенос приложений",&format!("Flathub · {} приложений пользователя. Сохраняются только идентификаторы. Для восстановления перенесите файл по этому пути и заново откройте раздел.\n{}",ids.len(),path.display()));
    let data = ids.iter().cloned().collect::<Vec<_>>().join("\n");
    let out = if path.exists() {
        path.with_file_name(format!("Orbit-Flathub-{}.txt", glib::real_time()))
    } else {
        path.clone()
    };
    let b = Button::with_label("Экспорт");
    b.set_sensitive(!ids.is_empty());
    b.connect_clicked(move |b| match save(&out, &data) {
        Ok(()) => {
            b.set_sensitive(false);
            b.set_label("Сохранено");
            b.set_tooltip_text(out.to_str())
        }
        Err(e) => b.set_label(&e.to_string()),
    });
    r.append(&b);
    if path.exists() {
        let read = path.symlink_metadata().and_then(|m| {
            if m.is_file() && m.len() <= 512000 {
                fs::read_to_string(&path)
            } else {
                Err(io::Error::other("Проверьте файл списка"))
            }
        });
        match read.and_then(|s| parse(&s)) {
            Ok(list) => {
                let missing: Vec<_> = list.difference(&ids).cloned().collect();
                if missing.is_empty() {
                    p.append(&label("Все приложения из файла установлены", "hint"));
                    return;
                }
                let expand = gtk::Expander::new(Some(&format!(
                    "Восстановление · выбрать приложения ({})",
                    missing.len()
                )));
                let options = Panel::new(Vertical, 6);
                for id in missing {
                    let cmd = vec![
                        "flatpak".into(),
                        "install".into(),
                        "--user".into(),
                        "--app".into(),
                        "flathub".into(),
                        id.clone(),
                    ];
                    options.append(&button(
                        &format!("Установить  ·  {id}"),
                        move || jobs::start(cmd.clone()),
                    ))
                }
                expand.set_child(Some(&options));
                p.append(&expand)
            }
            Err(e) => p.append(&label(&e.to_string(), "hint")),
        }
    }
}
pub fn page(p: &Panel) {
    let top = Panel::new(Horizontal, 12);
    let title = label("Система", "title");
    title.set_hexpand(true);
    top.append(&title);
    top.append(&button("Обновления", || home::go("Обновления")));
    top.append(&button("Проверить снова", || {
        home::go("Система")
    }));
    p.append(&top);
    let info = Panel::new(Vertical, 10);
    p.append(&info);
    advanced_updates(p);
    tools(p);
    maintenance::sources(p);
    let extra = Panel::new(Vertical, 10);
    p.append(&extra);
    let wait = label("Проверка…", "hint");
    info.append(&wait);
    task(
        || {
            let disk = query(
                "df",
                &[
                    "-B1",
                    "--output=size,avail",
                    &glib::home_dir().to_string_lossy(),
                ],
            );
            let flat = exists("flatpak").then(|| {
                query(
                    "flatpak",
                    &["list", "--user", "--app", "--columns=application,origin"],
                )
            });
            let orphan = exists("pacman").then(|| query("pacman", &["-Qdtq"]));
            (disk, flat, orphan)
        },
        move |(disk, apps, orphans)| {
            info.remove(&wait);
            if let Ok(d) = disk {
                let nums: Vec<u64> = d
                    .split_whitespace()
                    .filter_map(|s| s.parse().ok())
                    .collect();
                if let [total, free] = nums[..] {
                    if total > 0 {
                        let r = row(
                            &info,
                            "Домашний раздел",
                            &format!("Свободно {} из {}", size(free), size(total)),
                        );
                        let bar = gtk::LevelBar::new();
                        bar.set_value(1. - free as f64 / total as f64);
                        bar.set_width_request(180);
                        bar.set_valign(gtk::Align::Center);
                        r.append(&bar)
                    }
                }
            }
            if let Some(res) = apps {
                match res {
                    Ok(s) => flat(&extra, s),
                    Err(e) => extra.append(&label(&e.to_string(), "hint")),
                }
            }
            if let Some(Ok(s)) = orphans {
                let exp = gtk::Expander::new(Some(&format!(
                    "Неиспользуемые зависимости · pacman ({})",
                    s.lines().count()
                )));
                let l = label(&s, "hint");
                l.set_selectable(true);
                exp.set_child(Some(&l));
                extra.append(&exp)
            }
        },
    )
}
#[test]
fn import_ids() {
    assert_eq!(parse("org.test.App\norg.test.App\n").unwrap().len(), 1);
    for bad in ["--system", "org.bad.App;sh", "org..App", "foo/bar/baz"] {
        assert!(parse(bad).is_err())
    }
}
#[test]
fn protected_files() {
    let root = std::env::temp_dir().join(glib::uuid_string_random().as_str());
    let f = root.join("projects.json");
    save(&f, "one").unwrap();
    assert!(save(&f, "two").is_err());
    save(&root.join("keep"), "safe").unwrap();
    std::os::unix::fs::symlink(&f, root.join("odrs.json")).unwrap();
    assert_eq!(cached(&root), [f]);
    fs::remove_dir_all(root).unwrap()
}
