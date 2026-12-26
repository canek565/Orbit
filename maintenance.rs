use super::*;
use std::{collections::BTreeSet, path::Path, rc::Rc};
pub(crate) fn read(cmd: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new("timeout")
        .args(["40", cmd])
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(format!(
            "{cmd} · {} {}",
            out.status,
            err.lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(180)
                .collect::<String>()
        ))
    }
}
fn note(p: &Panel, s: &str) {
    let l = label(s, "hint");
    l.set_wrap(true);
    l.set_max_width_chars(80);
    p.append(&l)
}
fn section(p: &Panel, title: &str) -> Panel {
    let group = Panel::new(Vertical, 10);
    group.add_css_class("card");
    p.append(&group);
    let bar = Panel::new(Horizontal, 8);
    let l = label(title, "section");
    l.set_hexpand(true);
    bar.append(&l);
    group.append(&bar);
    let items = Panel::new(Vertical, 8);
    group.append(&items);
    let page = if title == "Репозитории" {
        "Система"
    } else {
        "Обновления"
    };
    bar.append(&button("Проверить снова", move || {
        home::go(page)
    }));
    items
}
fn scopes() -> [(&'static str, &'static str); 2] {
    [("--user", "Пользователь"), ("--system", "Система")]
}
fn modify(scope: &str, id: &str, enable: bool) -> Option<Vec<String>> {
    if !valid(id) || !matches!(scope, "--user" | "--system") {
        return None;
    }
    Some(
        [
            "flatpak",
            "remote-modify",
            scope,
            if enable { "--enable" } else { "--disable" },
            id,
        ]
        .map(String::from)
        .to_vec(),
    )
}
pub fn sources(p: &Panel) {
    if Path::new("/.flatpak-info").exists() {
        return;
    }
    let items = section(p, "Репозитории");
    if exists("pacman-conf") {
        let e = gtk::Expander::new(Some("Arch · pacman"));
        let names = read("pacman-conf", &["--repo-list"]).unwrap_or_else(|e| e);
        let l = label(names.trim(), "hint");
        l.set_selectable(true);
        e.set_child(Some(&l));
        items.append(&e)
    }
    if !exists("flatpak") {
        flatpak_setup::offer(&items);
        return;
    }
    note(&items,"Отключение источника приостанавливает получение обновлений из него. Установленные программы останутся на месте.");
    let wait = label("Проверка…", "hint");
    items.append(&wait);
    task(
        || {
            scopes().map(|(scope, title)| {
                let names = read(
                    "flatpak",
                    &["remotes", scope, "--show-disabled", "--columns=name"],
                );
                let active = read("flatpak", &["remotes", scope, "--columns=name"]);
                (scope, title, names.and_then(|n| active.map(|a| (n, a))))
            })
        },
        move |data| {
            items.remove(&wait);
            let mut hub = false;
            for (scope, title, result) in data {
                let (all, active) = match result {
                    Ok(pair) => pair,
                    Err(e) => {
                        note(&items, &e);
                        continue;
                    }
                };
                if all.is_empty() {
                    continue;
                }
                items.append(&label(&format!("Flatpak · {}", tr(title)), "strong"));
                for name in all.lines() {
                    let enabled = active.lines().any(|s| s == name);
                    hub |= name == "flathub";
                    let Some(cmd) = modify(scope, name, !enabled) else {
                        continue;
                    };
                    let row = Panel::new(Horizontal, 8);
                    let l = label(name, "normal");
                    l.set_hexpand(true);
                    l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
                    row.append(&l);
                    row.append(&label(
                        if enabled {
                            "Включён"
                        } else {
                            "Отключён"
                        },
                        "hint",
                    ));
                    let b = Button::with_label(if enabled {
                        "Отключить…"
                    } else {
                        "Включить…"
                    });
                    b.set_tooltip_text(Some(&cmd.join(" ")));
                    let cancel = Button::with_label("Отмена");
                    cancel.set_visible(false);
                    let weak = b.downgrade();
                    cancel.connect_clicked(move |c| {
                        c.set_visible(false);
                        if let Some(b) = weak.upgrade() {
                            b.set_label(if enabled {
                                "Отключить…"
                            } else {
                                "Включить…"
                            })
                        }
                    });
                    row.append(&cancel);
                    row.append(&b);
                    b.connect_clicked(move |b| {
                        if !cancel.is_visible() {
                            cancel.set_visible(true);
                            b.set_label("Подтвердить");
                            return;
                        }
                        if jobs::busy() {
                            b.set_label("Повторить позже");
                            return;
                        }
                        cancel.set_visible(false);
                        b.set_sensitive(false);
                        b.set_label("Применение…");
                        let weak = b.downgrade();
                        jobs::remote(cmd.clone(), move || {
                            if weak.upgrade().is_some_and(|b| b.root().is_some()) {
                                home::go("Система")
                            }
                        })
                    });
                    items.append(&row)
                }
            }
            if !hub {
                flatpak_setup::offer(&items);
            }
        },
    )
}
#[derive(Debug, PartialEq)]
struct Update {
    title: String,
    cmd: Vec<String>,
}
fn parse(scope: &str, txt: &str) -> Vec<Update> {
    let mut seen = BTreeSet::new();
    let mut entries = vec![];
    for line in txt.lines() {
        let (id, version) = if scope == "snap" {
            let mut parts = line.split_whitespace();
            let Some(name) = parts.next() else { continue };
            let Some(version) = parts.next() else {
                continue;
            };
            if !parts.next().is_some_and(|rev| rev.parse::<u64>().is_ok()) || !valid(name) {
                continue;
            }
            (name, version)
        } else {
            let (id, v) = line.split_once('\t').unwrap_or((line, ""));
            let id = id.strip_prefix("app/").unwrap_or(id);
            if !matches!(scope, "--user" | "--system")
                || id.split('/').count() != 3
                || !id.split('/').all(valid)
            {
                continue;
            }
            (id, v)
        };
        if !seen.insert(id) {
            continue;
        }
        let cmd = if scope == "snap" {
            vec!["sudo", "snap", "refresh", id]
        } else {
            vec!["flatpak", "update", scope, "--app", id]
        };
        entries.push(Update {
            title: format!("{}   {}", id, version),
            cmd: cmd.into_iter().map(String::from).collect(),
        });
    }
    entries
}
fn scan() -> Vec<(String, Result<Vec<Update>, String>)> {
    let mut results = vec![];
    if exists("flatpak") {
        for (scope, title) in scopes() {
            results.push((
                format!("Flatpak · {title}"),
                read(
                    "flatpak",
                    &[
                        "remote-ls",
                        scope,
                        "--updates",
                        "--app",
                        "--columns=ref,version",
                    ],
                )
                .map(|s| parse(scope, &s)),
            ))
        }
    }
    if exists("snap") && exists("pkexec") {
        results.push((
            "Snap".into(),
            read("snap", &["refresh", "--list"]).map(|s| parse("snap", &s)),
        ))
    }
    results
}
pub fn updates(p: &Panel) {
    let top = Panel::new(Horizontal, 12);
    let title = label("Обновления", "head");
    title.set_hexpand(true);
    top.append(&title);
    let refresh = button("↻  Проверить обновления", || {
        radar::scheduled();
        home::go("Обновления")
    });
    top.append(&refresh);
    p.append(&top);
    p.append(&gtk::Separator::new(Horizontal));
    let items = Panel::new(Vertical, 8);
    p.append(&items);
    if Path::new("/.flatpak-info").exists() {
        note(
            &items,
            "Для проверки пакетов хоста нужна нативная версия Orbit.",
        );
        return;
    }
    refresh.set_sensitive(false);
    let wait = gtk::Spinner::new();
    wait.start();
    items.append(&wait);
    task(collect_updates, move |report| {
        publish_report(&report, false);
        let (results, native, aur) = report;
        refresh.set_sensitive(true);
        items.remove(&wait);
        let mut checked = Vec::new();
        if let Some(result) = native {
            let arch = exists("pacman");
            let name = if arch { "Arch" } else { "APT" };
            match result {
                Ok(list) => {
                    checked.push(name.to_owned());
                    if !list.is_empty() {
                        native_updates(&items, arch, list)
                    }
                }
                Err(e) => {
                    if arch && !exists("checkupdates") {
                        note(
                            &items,
                            "Arch · установите pacman-contrib для проверки обновлений",
                        )
                    } else {
                        note(&items, &e)
                    }
                }
            }
        }
        if let Some(result) = aur {
            match result {
                Some(rows) => {
                    checked.push("AUR".into());
                    if !rows.is_empty() {
                        let bar = Panel::new(Horizontal, 8);
                        let l = label("AUR", "strong");
                        l.set_hexpand(true);
                        bar.append(&l);
                        if let Some(helper) = ["paru", "yay"].into_iter().find(|s| exists(s)) {
                            let b = terminal(vec![helper, "-Sua"]);
                            b.set_label("Обновить AUR ↗");
                            bar.append(&b)
                        }
                        items.append(&bar);
                        for text in rows {
                            package_line(&items, &text)
                        }
                    }
                }
                None => note(&items, "AUR · не удалось проверить обновления"),
            }
        }
        if let Some(text) = radar::pending() {
            items.append(&button(&text, || home::go("Система")))
        }
        let mut choices = vec![];
        for (name, result) in results {
            match result {
                Err(e) => note(&items, &format!("{name} · {e}")),
                Ok(list) if list.is_empty() => checked.push(name),
                Ok(list) => {
                    items.append(&label(&format!("{name} · {}", list.len()), "strong"));
                    for u in list {
                        let check = gtk::CheckButton::with_label(&u.title);
                        check.set_tooltip_text(Some(&u.cmd.join(" ")));
                        items.append(&check);
                        choices.push((check, u.cmd));
                    }
                }
            }
        }
        if choices.is_empty() {
            if items.first_child().is_none() {
                let center = Panel::new(Vertical, 16);
                center.set_halign(gtk::Align::Center);
                center.set_vexpand(true);
                center.set_valign(gtk::Align::Center);
                items.set_vexpand(true);
                let icon = gtk::Image::from_icon_name("view-refresh-symbolic");
                icon.set_pixel_size(64);
                icon.set_opacity(0.72);
                center.append(&icon);
                let msg = label(
                    if checked.is_empty() {
                        "Нет доступных источников"
                    } else {
                        "Обновления отсутствуют"
                    },
                    "head",
                );
                msg.set_tooltip_text(Some(&checked.join(" · ")));
                center.append(&msg);
                items.append(&center)
            }
            return;
        }
        let choices = Rc::new(choices);
        let bar = Panel::new(Horizontal, 8);
        let all = choices.clone();
        bar.append(&button("Выбрать все", move || {
            for (b, _) in all.iter() {
                b.set_active(true)
            }
        }));
        let none = choices.clone();
        bar.append(&button("Сбросить", move || {
            for (b, _) in none.iter() {
                b.set_active(false)
            }
        }));
        let caption = |n: usize| format!("{} · {n}", tr("Обновить программы"));
        let run = Button::with_label(&caption(choices.len()));
        run.add_css_class("primary");
        run.set_tooltip_text(Some("Установить отмеченные обновления Flatpak и Snap"));
        for (b, _) in choices.iter() {
            let weak = Rc::downgrade(&choices);
            b.set_active(true);
            let action = run.downgrade();
            b.connect_toggled(move |_| {
                if let (Some(choices), Some(action)) = (weak.upgrade(), action.upgrade()) {
                    let n = choices.iter().filter(|(b, _)| b.is_active()).count();
                    action.set_sensitive(n > 0);
                    action.set_label(&caption(n))
                }
            });
        }
        run.connect_clicked(move |b| {
            if jobs::busy() {
                b.set_label("Очередь занята · повторить");
                return;
            }
            let commands = choices
                .iter()
                .filter(|(c, _)| c.is_active())
                .map(|(_, cmd)| cmd.clone())
                .collect();
            let weak = b.downgrade();
            jobs::batch(commands, move || {
                if weak.upgrade().is_some_and(|b| b.root().is_some()) {
                    home::go("Обновления")
                }
            });
            for (c, _) in choices.iter() {
                c.set_active(false)
            }
        });
        run.set_hexpand(true);
        bar.prepend(&run);
        items.prepend(&bar);
    })
}
#[test]
fn updates_by_scope() {
    let rows="app/org.demo.App/x86_64/stable\t1.7\norg.demo.App/x86_64/stable\t1.7\n--bad/x/y\nfoo/bar/../bat";
    let parsed = parse("--system", rows);
    assert_eq!(parsed.len(), 1);
    assert_eq!(
        parsed[0].cmd,
        [
            "flatpak",
            "update",
            "--system",
            "--app",
            "org.demo.App/x86_64/stable"
        ]
    );
    assert_eq!(
        parse(
            "snap",
            "Name Version Rev Tracking\nfoo 1.2 283 latest/stable\nAll snaps up to date."
        )[0]
        .cmd,
        ["sudo", "snap", "refresh", "foo"]
    );
    assert!(modify("--user", "--help", true).is_none());
    assert!(modify("--bad", "foo", true).is_none());
    assert_eq!(
        jobs::prepare(modify("--user", "flathub", false).unwrap()),
        ["flatpak", "remote-modify", "--user", "--disable", "flathub"]
    );
}

fn native_plan(arch: bool, text: &str) -> Result<Vec<String>, String> {
    let mut lines = vec![];
    for line in text.lines().filter(|s| !s.trim().is_empty()) {
        if arch {
            let parts: Vec<_> = line.split_whitespace().collect();
            if let [name, old, "->", new] = parts.as_slice() {
                lines.push(format!("{name}    {old}  →  {new}"))
            } else {
                return Err("Не удалось разобрать ответ checkupdates".into());
            }
        } else if let Some(rest) = line.strip_prefix("Inst ") {
            let mut fields = rest.split_whitespace();
            let name = fields.next().unwrap_or_default();
            let old = fields.next().unwrap_or_default().trim_matches(['[', ']']);
            let new = rest
                .split_once('(')
                .and_then(|(_, s)| s.split_whitespace().next())
                .unwrap_or_default();
            if name.is_empty() || new.is_empty() {
                return Err("Не удалось разобрать ответ APT".into());
            }
            lines.push(format!("{name}    {old}  →  {new}"))
        } else if line.starts_with("Remv ") {
            return Err("APT запрашивает удаление пакетов. Проверьте зависимости вручную.".into());
        }
    }
    Ok(lines)
}
fn native_scan(arch: bool) -> Result<Vec<String>, String> {
    let output = if arch {
        let result = Command::new("timeout")
            .args(["60", "checkupdates", "--nocolor"])
            .env("LC_ALL", "C")
            .output()
            .map_err(|e| e.to_string())?;
        if result.status.code() == Some(2) {
            return Ok(vec![]);
        }
        if !result.status.success() {
            return Err(format!(
                "checkupdates · {} {}",
                result.status,
                String::from_utf8_lossy(&result.stderr)
                    .chars()
                    .take(240)
                    .collect::<String>()
            ));
        }
        String::from_utf8_lossy(&result.stdout).into_owned()
    } else {
        read("apt-get", &["--simulate", "--no-remove", "upgrade"])?
    };
    native_plan(arch, &output)
}
fn package_line(p: &Panel, text: &str) {
    let row = Panel::new(Horizontal, 12);
    let (name, versions) = text.split_once(' ').unwrap_or((text, ""));
    let icons = gtk::IconTheme::for_display(&gtk::prelude::WidgetExt::display(p));
    let icon = if icons.has_icon(name) {
        gtk::Image::from_icon_name(name)
    } else {
        nav_icon("DEB")
    };
    icon.set_pixel_size(22);
    icon.set_opacity(0.72);
    row.append(&icon);
    let l = label(name, "strong");
    l.set_hexpand(true);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    row.append(&l);
    let v = label(versions.trim(), "hint");
    v.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    v.set_max_width_chars(45);
    v.set_tooltip_text(Some(text));
    row.append(&v);
    row.set_margin_top(6);
    row.set_margin_bottom(6);
    p.append(&row);
    let line = gtk::Separator::new(Horizontal);
    line.set_opacity(0.22);
    p.append(&line)
}
fn native_updates(p: &Panel, arch: bool, list: Vec<String>) {
    let area = Panel::new(Vertical, 6);
    p.append(&area);
    let head = Panel::new(Horizontal, 8);
    area.append(&head);
    let title = label(
        &format!(
            "Система · {}  ({})",
            if arch { "Arch" } else { "APT" },
            list.len()
        ),
        "strong",
    );
    title.set_hexpand(true);
    head.append(&title);
    let copy = list.join("\n");
    let row = head;
    row.append(&button("Копировать список", move || {
        if let Some(d) = gdk::Display::default() {
            d.clipboard().set_text(&copy)
        }
    }));
    let reveal = Button::with_label("Обновить систему…");
    reveal.set_sensitive(exists("pkexec"));
    row.append(&reveal);
    let confirm = Panel::new(Vertical, 8);
    confirm.set_visible(false);
    area.append(&confirm);
    let args = if arch {
        vec!["sudo", "pacman", "-Syu"]
    } else {
        vec!["sudo", "apt-get", "--no-remove", "upgrade"]
    }
    .into_iter()
    .map(String::from)
    .collect::<Vec<_>>();
    note(&confirm,"Обновятся все доступные пакеты и зависимости. Состав может отличаться от предварительного списка. Менеджер примет стандартные ответы автоматически. Сохраните работу перед запуском.");
    note(&confirm, &jobs::prepare(args.clone()).join(" "));
    let go = Button::with_label("Подтвердить полное обновление");
    confirm.append(&go);
    let weak = reveal.downgrade();
    let group = confirm.downgrade();
    go.connect_clicked(move |b| {
        if jobs::busy() {
            b.set_label("Очередь занята · повторить");
            return;
        }
        let weak = weak.clone();
        if let Some(c) = group.upgrade() {
            c.set_visible(false)
        }
        if let Some(r) = weak.upgrade() {
            r.set_sensitive(false)
        }
        jobs::batch(vec![args.clone()], move || {
            if weak.upgrade().is_some_and(|r| r.root().is_some()) {
                home::go("Обновления")
            }
        })
    });
    reveal.connect_clicked(move |b| {
        let show = !confirm.is_visible();
        confirm.set_visible(show);
        b.set_label(if show {
            "Отмена"
        } else {
            "Обновить систему…"
        })
    });
    for line in list {
        package_line(&area, &line)
    }
}
#[test]
fn preview_packages() {
    assert_eq!(
        native_plan(true, "test 1.0-1 -> 2:2.0-3\n").unwrap(),
        ["test    1.0-1  →  2:2.0-3"]
    );
    assert!(native_plan(true, "network error").is_err());
    assert_eq!(
        native_plan(
            false,
            "Inst test [1] (2 Debian [amd64])\nConf test (2 Debian)"
        )
        .unwrap(),
        ["test    1  →  2"]
    );
    assert!(native_plan(false, "Remv test [1]").is_err());
}

type Report = (
    Vec<(String, Result<Vec<Update>, String>)>,
    Option<Result<Vec<String>, String>>,
    Option<Option<Vec<String>>>,
);
fn collect_updates() -> Report {
    std::thread::scope(|pool| {
        let apps = pool.spawn(scan);
        let aur = pool.spawn(|| {
            if exists("pacman") {
                Some(feeds::pending_aur())
            } else {
                None
            }
        });
        let native = if exists("pacman") || deb::native() && exists("apt-get") {
            Some(native_scan(exists("pacman")))
        } else {
            None
        };
        (
            apps.join().unwrap_or_default(),
            native,
            aur.join().unwrap_or(None),
        )
    })
}
fn publish_report((apps, system, aur): &Report, notify: bool) {
    let mut names = vec![];
    let mut partial = apps.is_empty() && system.is_none() && aur.is_none();
    for (_, result) in apps {
        match result {
            Ok(list) => names.extend(list.iter().map(|u| u.title.clone())),
            Err(_) => partial = true,
        }
    }
    if let Some(result) = system {
        match result {
            Ok(list) => names.extend(list.iter().cloned()),
            Err(_) => partial = true,
        }
    }
    if let Some(result) = aur {
        match result {
            Some(list) => names.extend(list.iter().cloned()),
            None => partial = true,
        }
    }
    desktop::publish(names, partial, notify)
}
pub fn background_scan() {
    thread_local! {static ACTIVE:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};}
    if background::pref("widget-scan", 0) != 1
        || Path::new("/.flatpak-info").exists()
        || jobs::busy()
        || ACTIVE.replace(true)
    {
        return;
    }
    task(collect_updates, |data| {
        ACTIVE.set(false);
        if background::pref("widget-scan", 0) == 1 {
            publish_report(&data, true)
        }
    })
}
