use super::*;
use std::{cell::RefCell, collections::BTreeSet, sync::Arc};
type Names = Arc<Vec<String>>;
static AUR: std::sync::Mutex<Option<Names>> = std::sync::Mutex::new(None);
#[derive(Default)]
struct Feed {
    busy: bool,
    status: String,
    added: Vec<String>,
    updates: Vec<String>,
    ui: Option<glib::WeakRef<Panel>>,
}
thread_local! {
 static ARCH:RefCell<Feed>=RefCell::default();
 static FLAT:RefCell<Feed>=RefCell::default();
 static EXTRA:RefCell<Vec<App>>=const{RefCell::new(vec![])};
}
pub fn extra() -> Vec<App> {
    EXTRA.with_borrow(Clone::clone)
}
fn path(k: &str) -> PathBuf {
    glib::user_cache_dir().join(format!("orbit-store/index-{k}"))
}
fn previous(k: &str) -> Vec<String> {
    fs::read_to_string(path(k))
        .unwrap_or_default()
        .lines()
        .filter(|x| valid(x))
        .map(String::from)
        .collect()
}
pub fn aur() -> Option<Names> {
    if let Some(v) = AUR.lock().ok()?.clone() {
        return Some(v);
    }
    let mut data = previous("AUR");
    if data.is_empty() {
        data = fetch_aur()?
    }
    let mut cache = AUR.lock().ok()?;
    Some(cache.get_or_insert_with(|| Arc::new(data)).clone())
}
fn fetch_aur() -> Option<Vec<String>> {
    let d = get("https://aur.archlinux.org/packages.gz")?;
    let data = if d.starts_with(&[31, 139]) {
        let o = pipe("gzip", &["-dc"], &d)?;
        if !o.status.success() {
            return None;
        }
        o.stdout
    } else {
        d
    };
    let names: Vec<_> = String::from_utf8(data)
        .ok()?
        .lines()
        .filter(|s| valid(s))
        .map(String::from)
        .collect();
    (names.len() > 100).then_some(names)
}
pub(super) fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new("timeout")
        .args(["60", program])
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}
fn aur_updates(names: &BTreeSet<&str>) -> Option<Vec<String>> {
    let installed = output("pacman", &["-Qm"])?;
    let packages: Vec<_> = installed
        .lines()
        .filter_map(|l| l.split_once(' '))
        .filter(|(n, _)| names.contains(n))
        .collect();
    let mut updates = vec![];
    for group in packages.chunks(50) {
        let q = group
            .iter()
            .map(|(id, _)| format!("arg%5B%5D={}", id.replace('+', "%2B")))
            .collect::<Vec<_>>()
            .join("&");
        let data = json(&format!("https://aur.archlinux.org/rpc/v5/info?{q}"));
        let rows = data["results"].as_array()?;
        for &(name, local) in group {
            if let Some(ver) = rows
                .iter()
                .find(|v| v["Name"] == name)
                .and_then(|v| v["Version"].as_str())
            {
                if output("vercmp", &[ver, local])?.trim() == "1" {
                    updates.push(format!("{name}   {local} → {ver}"))
                }
            }
        }
    }
    Some(updates)
}
fn delta(before: &[String], now: &[String]) -> Vec<String> {
    if before.is_empty() {
        return vec![];
    }
    let known: BTreeSet<_> = before.iter().collect();
    now.iter()
        .filter(|id| !known.contains(id))
        .cloned()
        .collect()
}
type Report = (
    usize,
    Vec<String>,
    Option<Vec<String>>,
    Vec<(String, String)>,
);
fn scan(k: &str) -> Option<Report> {
    let old = previous(k);
    let mut details = vec![];
    let (names, updates) = if k == "AUR" {
        let names = fetch_aur()?;
        let updates = aur_updates(&names.iter().map(String::as_str).collect());
        *AUR.lock().ok()? = Some(Arc::new(names.clone()));
        (names, updates)
    } else {
        let mut ids = BTreeSet::new();
        let mut updates = BTreeSet::new();
        let mut ok = true;
        for flag in ["--user", "--system"] {
            let remotes = output("flatpak", &["remotes", flag, "--columns=name"])?;
            if remotes.trim().is_empty() {
                continue;
            }
            if remotes.lines().any(|l| l.trim() == "flathub") {
                let data = output(
                    "flatpak",
                    &[
                        "remote-ls",
                        flag,
                        "--app",
                        "--columns=application,name",
                        "flathub",
                    ],
                )?;
                for line in data.lines() {
                    let (id, name) = line.split_once('\t').unwrap_or((line, line));
                    if valid(id) && ids.insert(id.to_string()) {
                        details.push((id.into(), name.into()))
                    }
                }
            }
            if let Some(out) = output(
                "flatpak",
                &[
                    "remote-ls",
                    flag,
                    "--updates",
                    "--app",
                    "--columns=application",
                ],
            ) {
                for id in out.lines().filter(|id| valid(id)) {
                    updates.insert(format!("{id}   {flag}"));
                }
            } else {
                ok = false
            }
        }
        if ids.is_empty() {
            return None;
        }
        (
            ids.into_iter().collect(),
            ok.then(|| updates.into_iter().collect()),
        )
    };
    let added = delta(&old, &names);
    let _ = fs::create_dir_all(path(k).parent()?);
    let _ = glib::file_set_contents(path(k), names.join("\n").as_bytes());
    Some((names.len(), added, updates, details))
}
fn state(k: &str) -> &'static std::thread::LocalKey<RefCell<Feed>> {
    if k == "AUR" {
        &ARCH
    } else {
        &FLAT
    }
}
fn draw(k: &'static str) {
    state(k).with_borrow(|s| {
        let Some(p) = s.ui.as_ref().and_then(|w| w.upgrade()) else {
            return;
        };
        while let Some(w) = p.first_child() {
            p.remove(&w)
        }
        let row = Panel::new(Horizontal, 8);
        let title = label(
            &format!("{k}  ·  {}", if s.busy { "…" } else { &s.status }),
            "strong",
        );
        title.set_hexpand(true);
        title.set_wrap(true);
        row.append(&title);
        let b = button("Проверить снова", move || check(k));
        b.set_sensitive(!s.busy);
        row.append(&b);
        p.append(&row);
        for (title, items) in [("Обновления", &s.updates), ("Новинки", &s.added)] {
            if items.is_empty() {
                continue;
            }
            let exp = gtk::Expander::new(Some(&format!("{} · {}", tr(title), items.len())));
            let content = label(&items.join("\n"), "hint");
            content.set_selectable(true);
            let scroll = gtk::ScrolledWindow::builder()
                .height_request(145)
                .child(&content)
                .build();
            exp.set_child(Some(&scroll));
            p.append(&exp)
        }
    })
}
pub fn controls(p: &Panel) {
    for k in ["AUR", "Flatpak"] {
        let panel = Panel::new(Vertical, 6);
        p.append(&panel);
        state(k).with_borrow_mut(|s| s.ui = Some(panel.downgrade()));
        draw(k)
    }
}
fn check(k: &'static str) {
    if state(k).with_borrow_mut(|s| std::mem::replace(&mut s.busy, true)) {
        return;
    }
    draw(k);
    task(
        move || scan(k),
        move |report| {
            let mut changed = false;
            state(k).with_borrow_mut(|s| {
                s.busy = false;
                let Some((count, added, updates, details)) = report else {
                    s.status = "Источник недоступен или не настроен".into();
                    return;
                };
                let first = s.status.is_empty();
                s.status = format!(
                    "{count} {} · {}",
                    tr("пакетов"),
                    updates
                        .as_ref()
                        .map(|v| format!("{} · {}", tr("Обновления"), v.len()))
                        .unwrap_or_else(|| "Нет данных об обновлениях".into())
                );
                if k == "Flatpak" {
                    let known: BTreeSet<_> = extended().iter().map(|a| a.flat).collect();
                    let apps = details
                        .iter()
                        .filter(|(id, _)| !known.contains(id.as_str()))
                        .map(|(id, name)| App {
                            flat: inventory::save(id),
                            name: inventory::save(name),
                            cat: "Утилиты",
                            site: "flathub.org",
                            desc: "Flatpak",
                            ..App::default()
                        })
                        .collect();
                    EXTRA.replace(apps);
                }
                changed = first || !added.is_empty();
                if !added.is_empty() {
                    if let Some(app) = gio::Application::default() {
                        let n = gio::Notification::new(&format!("Orbit · {k} · +{}", added.len()));
                        n.set_body(Some(
                            &added.iter().take(3).cloned().collect::<Vec<_>>().join(", "),
                        ));
                        if background::pref("notify-news", 1) == 1 {
                            app.send_notification(Some(k), &n);
                        }
                    }
                    s.added = added;
                }
                s.updates = updates.unwrap_or_default();
            });
            draw(k);
            if changed {
                projects::refresh()
            }
        },
    )
}
pub fn init() {
    for k in ["AUR", "Flatpak"] {
        if (k == "Flatpak" && exists("flatpak")) || (k == "AUR" && exists("pacman")) {
            check(k);
        }
    }
}
#[test]
fn first_sync() {
    let now = ["a".into(), "b".into()];
    assert!(delta(&[], &now).is_empty());
    assert_eq!(delta(&now[..1], &now), ["b"])
}
#[test]
#[ignore]
fn online() {
    for k in ["AUR", "Flatpak"] {
        let (n, _, updates, _) = scan(k).unwrap();
        println!("{k}: {n}, updates {:?}", updates.map(|u| u.len()));
    }
}
pub fn pending_aur() -> Option<Vec<String>> {
    let names = aur()?;
    aur_updates(&names.iter().map(String::as_str).collect())
}
