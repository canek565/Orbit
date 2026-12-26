use super::*;
use std::collections::BTreeSet;
fn file(name: &str) -> PathBuf {
    glib::user_data_dir().join("orbit-store").join(name)
}
pub(super) fn read(name: &str) -> Vec<String> {
    fs::read(file(name))
        .ok()
        .and_then(|d| serde_json::from_slice(&d).ok())
        .unwrap_or_default()
}
pub(super) fn write(name: &str, lines: &[String]) -> Result<(), String> {
    let path = file(name);
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    glib::file_set_contents(path, &serde_json::to_vec(lines).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())
}
pub(super) fn key(a: App) -> String {
    for (prefix, id) in [
        ("git", a.repo),
        ("flat", a.flat),
        ("image", a.local_image),
        ("desktop", a.desktop),
        ("arch", a.arch),
        ("aur", a.aur),
        ("exe", a.exe),
    ] {
        if !id.is_empty() {
            return format!("{prefix}:{id}");
        }
    }
    format!("name:{}", a.name)
}
fn aliases(a: App) -> BTreeSet<String> {
    let mut ids = BTreeSet::from([key(a)]);
    for (prefix, id) in [("arch", a.arch), ("flat", a.flat)] {
        if !id.is_empty() {
            ids.insert(format!("{prefix}:{id}"));
        }
    }
    ids
}
pub fn favorite(a: App) -> Button {
    let id = key(a);
    let b = Button::new();
    let set = |b: &Button, yes: bool| {
        b.set_label(&format!(
            "{}  {}",
            if yes { "♥" } else { "♡" },
            tr("Избранное")
        ))
    };
    let keys = aliases(a);
    set(&b, read("favorites.json").iter().any(|k| keys.contains(k)));
    b.connect_clicked(move |b| {
        let mut ids = read("favorites.json");
        let yes = !ids.iter().any(|k| keys.contains(k));
        if yes {
            ids.push(id.clone())
        } else {
            ids.retain(|x| !keys.contains(x))
        }
        match write("favorites.json", &ids) {
            Ok(()) => set(b, yes),
            Err(e) => b.set_label(&e),
        }
    });
    b
}
pub fn favorites(p: &Panel, q: &str) {
    p.append(&label("Избранное", "title"));
    reviews::list(p, q);
    let mut ids: BTreeSet<_> = read("favorites.json").into_iter().collect();
    let g = grid();
    let mut found = Vec::new();
    let query = q.to_lowercase();
    let mut add = |items: &[App], ids: &mut BTreeSet<String>| {
        for &a in items {
            if ids.is_empty() {
                break;
            }
            if aliases(a).iter().fold(false, |hit, k| ids.remove(k) || hit)
                && format!("{} {}", a.name, a.desc)
                    .to_lowercase()
                    .contains(&query)
            {
                found.push(a)
            }
        }
    };
    add(extended(), &mut ids);
    add(&projects::extra(), &mut ids);
    if !ids.is_empty() {
        add(&inventory::list(), &mut ids)
    }
    let missing = ids
        .iter()
        .filter_map(|id| id.strip_prefix("git:"))
        .filter(|r| github::repository(r))
        .map(|repo| App {
            name: inventory::save(repo),
            repo: inventory::save(repo),
            cat: "GitHub",
            desc: "GitHub",
            ..App::default()
        })
        .collect::<Vec<_>>();
    add(&missing, &mut ids);
    let empty = found.is_empty();
    for group in variants::group(found) {
        g.insert(&group_card(group), -1)
    }
    p.append(&g);
    if empty {
        p.append(&label("Добавляйте приложения кнопкой ♡ в карточке", "hint"))
    }
}
pub fn similar(p: &Panel, a: App) {
    if a.cat.is_empty() || a.cat == "canek565" || a.site.is_empty() && a.sources().is_empty() {
        return;
    }
    let mut pool: Vec<_> = extended()
        .iter()
        .filter(|b| category(**b) == category(a) && b.name != a.name && key(**b) != key(a))
        .collect();
    let words: Vec<_> = a
        .desc
        .split_whitespace()
        .filter(|w| w.len() > 4)
        .map(str::to_lowercase)
        .collect();
    pool.sort_by_cached_key(|b| {
        let text = b.desc.to_lowercase();
        std::cmp::Reverse((
            words.iter().filter(|w| text.contains(w.as_str())).count(),
            popularity(b.flat),
        ))
    });
    if pool.is_empty() {
        return;
    }
    p.append(&label("Похожие приложения", "head"));
    let g = grid();
    for b in pool.into_iter().take(3) {
        g.insert(&card(*b), -1)
    }
    p.append(&g)
}
pub fn summary(args: &[String]) -> String {
    if let [sudo, manager, op, id, rest @ ..] = args {
        if sudo == "sudo" && manager == "snap" {
            let action = match op.as_str() {
                "refresh" => "Обновить",
                "revert" => "Откатить",
                "remove" => "Удалить",
                _ => "Установить",
            };
            let rev = rest
                .first()
                .and_then(|s| s.strip_prefix("--revision="))
                .map(|n| format!(" · r{n}"))
                .unwrap_or_default();
            return format!("{} · Snap · {id}{rev}", tr(action));
        }
    }
    let manager = match args.first().map(String::as_str) {
        Some("OrbitWine") => "Wine",
        Some("sudo") => args.get(1).map(String::as_str).unwrap_or("Orbit"),
        Some("sh") => "Flatpak",
        Some("bash") => "AUR",
        Some(s) if !s.contains('/') => s,
        _ if args.get(1).is_some_and(|s| s == "--aur-deb") => "AUR",
        _ => "DEB",
    };
    let op = if args
        .iter()
        .any(|x| matches!(x.as_str(), "uninstall" | "remove" | "-R"))
    {
        "Удалить"
    } else if args
        .iter()
        .any(|x| matches!(x.as_str(), "update" | "--only-upgrade"))
    {
        "Обновить"
    } else {
        "Установить"
    };
    let name = args
        .last()
        .map(|s| {
            s.split('?')
                .next()
                .unwrap_or("")
                .rsplit('/')
                .next()
                .unwrap_or("")
        })
        .unwrap_or("");
    format!(
        "{} · {manager} · {}",
        tr(op),
        name.chars()
            .filter(|c| !c.is_control())
            .take(100)
            .collect::<String>()
    )
}
pub fn record(summary: &str, ok: bool) {
    let status = if ok { "✓" } else { "✕" };
    let now = glib::DateTime::now_local()
        .and_then(|d| d.format("%d.%m.%Y  %H:%M"))
        .unwrap_or_default();
    let mut lines = read("history.json");
    lines.insert(0, format!("{status}   {now}    {summary}"));
    lines.truncate(200);
    if let Err(e) = write("history.json", &lines) {
        eprintln!("{e}")
    }
    if let Some(app) = gio::Application::default() {
        let n = gio::Notification::new(if ok {
            "Orbit Store · ✓"
        } else {
            "Orbit Store · ✕"
        });
        n.set_body(Some(summary));
        if background::pref("notify-jobs", 1) == 1 {
            n.set_default_action("app.history");
            app.send_notification(None, &n);
        }
    }
}
pub fn history(p: &Panel, q: &str) {
    p.append(&label("История", "title"));
    let query = q.to_lowercase();
    let lines = read("history.json");
    if lines.is_empty() {
        p.append(&label("История пока пуста", "hint"))
    }
    for text in lines.iter().filter(|s| s.to_lowercase().contains(&query)) {
        let l = label(text, "card");
        l.set_wrap(true);
        l.set_selectable(true);
        p.append(&l)
    }
}
#[test]
fn private_paths() {
    let text =
        summary(&["sudo", "apt", "install", "/home/example/private/App.deb"].map(String::from));
    assert!(text.ends_with("App.deb") && !text.contains("private"));
    assert_ne!(key(catalog()[0]), key(catalog()[1]));
}
