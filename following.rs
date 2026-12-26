use super::*;
use std::{cell::RefCell, collections::BTreeMap};
thread_local! {
static APPS:RefCell<Vec<App>>=const{RefCell::new(vec![])};
static VIEW:RefCell<Option<glib::WeakRef<Panel>>>=const{RefCell::new(None)};
static STATUS:RefCell<String>=const{RefCell::new(String::new())};
static RECHECK:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
static BUSY:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
}
type Map = BTreeMap<String, String>;
fn path(name: &str) -> PathBuf {
    config().with_file_name(name)
}
fn read(name: &str) -> Map {
    fs::read(path(name))
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or_default()
}
fn save(name: &str, m: &Map) -> bool {
    let _ = fs::create_dir_all(path(name).parent().unwrap());
    glib::file_set_contents(path(name), &serde_json::to_vec(m).unwrap()).is_ok()
}
pub(super) fn login(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 39
        && !s.starts_with('-')
        && !s.ends_with('-')
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
pub fn apps() -> Vec<App> {
    APPS.with_borrow(Clone::clone)
}
fn load() {
    let users = read("following.json");
    let mut list = vec![];
    for (repo, desc) in read("followed-apps.json") {
        let Some((owner, name)) = repo.split_once('/') else {
            continue;
        };
        if !users.contains_key(owner) || !login(owner) || !valid(name) {
            continue;
        }
        list.push(App {
            repo: inventory::save(&repo),
            name: inventory::save(name),
            desc: inventory::save(&desc),
            cat: inventory::save(&format!("@{owner}")),
            ..App::default()
        })
    }
    APPS.replace(list);
}
fn tag(repo: &str) -> Option<String> {
    let xml = get(&format!("https://github.com/{repo}/releases.atom"))?;
    let doc = roxmltree::Document::parse(std::str::from_utf8(&xml).ok()?).ok()?;
    let entry = doc.descendants().find(|n| n.has_tag_name("entry"))?;
    let url = entry
        .children()
        .find(|n| n.has_tag_name("link"))?
        .attribute("href")?;
    let (prefix, version) = url.rsplit_once("/releases/tag/")?;
    prefix
        .eq_ignore_ascii_case(&format!("https://github.com/{repo}"))
        .then(|| version.to_string())
}
fn scan() -> (Vec<String>, usize, usize) {
    let mut feeds = read("github-tags.json");
    let mut extras = read("followed-apps.json");
    let mut changes = vec![];
    let mut checked = 0;
    let mut failed = 0;
    let mut targets = catalog()
        .iter()
        .filter(|a| !a.repo.is_empty())
        .map(|a| a.repo.to_ascii_lowercase())
        .collect::<Vec<_>>();
    let favorites = library::read("favorites.json");
    for key in &favorites {
        if let Some(repo) = key.strip_prefix("git:").filter(|s| github::repository(s)) {
            if !targets.iter().any(|s| s.eq_ignore_ascii_case(repo)) {
                targets.push(repo.to_string())
            }
        }
    }
    for user in read("following.json").keys().filter(|u| login(u)) {
        let v = json(&format!(
            "https://api.github.com/users/{user}/repos?per_page=100&sort=pushed"
        ));
        let Some(rows) = v.as_array() else {
            failed += 1;
            continue;
        };
        for r in rows
            .iter()
            .filter(|r| r["fork"] == false && r["archived"] == false)
            .take(10)
        {
            let Some(name) = r["name"].as_str().filter(|s| valid(s)) else {
                continue;
            };
            let repo = format!("{user}/{name}");
            if !targets.contains(&repo.to_ascii_lowercase()) {
                targets.push(repo)
            }
        }
    }
    for repo in targets {
        let Some(latest) = tag(&repo) else { continue };
        checked += 1;
        let old = feeds.get(&repo);
        let changed = old != Some(&latest);
        if changed
            && !favorites.contains(&format!("git:{repo}"))
            && !catalog().iter().any(|a| a.repo.eq_ignore_ascii_case(&repo))
        {
            let v = downloads::fetch_history(&repo, true);
            if !v.is_array() {
                failed += 1;
                continue;
            }
            if projects::published(&v) {
                extras.insert(repo.clone(), format!("GitHub · {latest}"));
            } else {
                continue;
            }
        }
        if changed && old.is_some() {
            changes.push(format!("{repo} · {latest}"))
        }
        feeds.insert(repo, latest);
    }
    save("github-tags.json", &feeds);
    save("followed-apps.json", &extras);
    (changes, checked, failed)
}
pub fn check() {
    if BUSY.replace(true) {
        RECHECK.set(true);
        return;
    }
    STATUS.replace("GitHub · …".into());
    redraw();
    task(scan, |(changes, count, failed)| {
        BUSY.set(false);
        let prev = apps();
        load();
        let mut messages = changes;
        for a in apps() {
            if !prev.iter().any(|b| b.repo == a.repo) {
                messages.push(a.repo.into())
            }
        }
        if !messages.is_empty() {
            if let Some(app) = gio::Application::default() {
                let n = gio::Notification::new("Orbit · GitHub");
                n.set_body(Some(&messages.join(", ")));
                if background::pref("notify-news", 1) == 1 {
                    app.send_notification(Some("orbit-following"), &n);
                }
            }
            projects::refresh()
        }
        STATUS.replace(
            format!(
                "GitHub · {} {}{}\n{}",
                count,
                tr("релизов проверено"),
                if failed > 0 || count == 0 {
                    " · ⚠"
                } else {
                    ""
                },
                messages.join("\n")
            )
            .trim()
            .into(),
        );
        redraw();
        if RECHECK.replace(false) {
            check()
        }
    })
}
pub fn init() {
    load();
    check();
}
fn toggle(user: &str) {
    let mut users = read("following.json");
    if users.remove(user).is_none() {
        users.insert(user.into(), String::new());
    }
    if !save("following.json", &users) {
        STATUS.replace("Ошибка сохранения".into());
        redraw();
        return;
    }
    load();
    redraw();
    projects::refresh();
    check()
}
pub fn button_for(user: &str) -> Button {
    let u = user.to_lowercase();
    let caption = |u: &str| {
        format!(
            "{} @{u}",
            if read("following.json").contains_key(u) {
                "−"
            } else {
                "+"
            }
        )
    };
    let b = Button::with_label(&caption(&u));
    b.connect_clicked(move |b| {
        toggle(&u);
        b.set_label(&caption(&u))
    });
    b
}
fn redraw() {
    let Some(p) = VIEW.with_borrow(|w| w.as_ref().and_then(|x| x.upgrade())) else {
        return;
    };
    while let Some(c) = p.first_child() {
        p.remove(&c)
    }
    let l = label(&STATUS.with_borrow(Clone::clone), "hint");
    l.set_wrap(true);
    p.append(&l);
    for u in read("following.json").keys() {
        p.append(&button_for(u))
    }
}
pub fn controls(p: &Panel) {
    let row = Panel::new(Horizontal, 8);
    let entry = gtk::Entry::new();
    entry.set_hexpand(true);
    entry.set_placeholder_text(Some("GitHub · @username"));
    row.append(&entry);
    row.append(&button("Подписаться", move || {
        let u = entry.text().trim().trim_start_matches('@').to_lowercase();
        if !login(&u) || u == "canek565" || read("following.json").contains_key(&u) {
            entry.add_css_class("error");
            return;
        }
        entry.remove_css_class("error");
        entry.set_text("");
        toggle(&u)
    }));
    row.append(&button("Проверить снова", check));
    p.append(&row);
    let list = Panel::new(Vertical, 5);
    p.append(&list);
    VIEW.replace(Some(list.downgrade()));
    redraw()
}
#[test]
fn handles() {
    assert!(login("obsproject"));
    assert!(!login("bad/url"));
    assert!(!login(""))
}
#[test]
#[ignore]
fn public_release() {
    assert!(tag("obsproject/obs-studio").is_some());
}

fn repository(url: &str) -> Option<&str> {
    let path = url
        .trim()
        .strip_prefix("https://github.com/")?
        .trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let (owner, name) = path.split_once('/')?;
    (login(owner)
        && valid(name)
        && !matches!(
            owner.to_ascii_lowercase().as_str(),
            "flathub" | "topics" | "orgs" | "users" | "sponsors" | "marketplace" | "features"
        ))
    .then_some(path)
}
pub fn metadata(root: roxmltree::Node<'_, '_>) -> &'static str {
    for key in ["vcs-browser", "homepage"] {
        if let Some(repo) = root
            .children()
            .filter(|n| n.has_tag_name("url") && n.attribute("type") == Some(key))
            .filter_map(|n| repository(n.text()?))
            .next()
        {
            return inventory::save(repo);
        }
    }
    ""
}
#[test]
fn github_metadata() {
    let doc=roxmltree::Document::parse(r#"<component><url type="homepage">https://github.com/old/web</url><url type="vcs-browser">https://github.com/KDE/kate.git</url></component>"#).unwrap();
    assert_eq!(metadata(doc.root_element()), "KDE/kate");
    for s in [
        "https://github.com/flathub/org.kde.kate",
        "https://github.com/u/r/issues",
        "https://github.com.fake/a/b",
        "https://github.com/users/test",
    ] {
        assert_eq!(repository(s), None)
    }
}
