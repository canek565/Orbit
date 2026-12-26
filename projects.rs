use super::*;
use std::cell::{Cell, RefCell};
thread_local! {
 static EXTRA:RefCell<Vec<App>>=const{RefCell::new(Vec::new())};
 static BUSY:Cell<bool>=const{Cell::new(false)};
 static REFRESH:RefCell<Option<Box<dyn Fn()>>>=const{RefCell::new(None)};
}
fn path() -> PathBuf {
    glib::user_cache_dir().join("orbit-store/projects.json")
}
pub fn extra() -> Vec<App> {
    let mut apps = EXTRA.with_borrow(Clone::clone);
    apps.extend(following::apps());
    apps
}
pub fn all() -> Vec<App> {
    let mut list = extended().to_vec();
    list.extend(extra());
    list.extend(github::apps());
    list.extend(feeds::extra());
    inventory::native_ids(&mut list);
    list.sort_by_cached_key(|a| a.name.to_lowercase());
    list
}
fn candidate(r: &Value) -> Option<&str> {
    let name = r["name"].as_str()?;
    if !valid(name)
        || ["orbit", "canek565", "izupro"]
            .iter()
            .any(|x| name.eq_ignore_ascii_case(x))
        || r["fork"] == true
        || r["archived"] == true
        || r["private"] == true
        || catalog()
            .iter()
            .any(|a| a.repo.eq_ignore_ascii_case(&format!("canek565/{name}")))
    {
        return None;
    }
    Some(name)
}
pub fn published(v: &Value) -> bool {
    v.as_array().into_iter().flatten().any(|r| {
        r["draft"] != true
            && r["assets"].as_array().into_iter().flatten().any(|a| {
                let n = a["name"].as_str().unwrap_or("").to_ascii_lowercase();
                [
                    "zip",
                    "deb",
                    "rpm",
                    "appimage",
                    "flatpak",
                    "flatpakref",
                    "tar.gz",
                    "tar.xz",
                    "tar.zst",
                    "exe",
                    "dmg",
                    "msi",
                ]
                .iter()
                .any(|ext| n.ends_with(&format!(".{ext}")))
            })
    })
}
fn set(rows: &Value) {
    let mut apps = vec![];
    for r in rows.as_array().into_iter().flatten() {
        if let Some(name) = candidate(r) {
            apps.push(App {
                cat: "canek565",
                desktop: if name.eq_ignore_ascii_case("PulseDesk") {
                    "io.github.canek565.PulseDesk.desktop"
                } else {
                    ""
                },
                name: inventory::save(name),
                repo: inventory::save(&format!("canek565/{name}")),
                desc: inventory::save(r["description"].as_str().unwrap_or("GitHub")),
                ..App::default()
            })
        }
    }
    EXTRA.replace(apps);
}
fn fetch() -> Option<Value> {
    let mut found = vec![];
    for page in 1..=10 {
        let data = json(&format!(
            "https://api.github.com/users/canek565/repos?per_page=100&page={page}&sort=pushed"
        ));
        let repos = data.as_array()?;
        for r in repos {
            if let Some(name) = candidate(r) {
                let v = downloads::fetch_history(&format!("canek565/{name}"), true);
                if !v.is_array() {
                    return None;
                }
                if published(&v) {
                    found.push(serde_json::json!({"name":name,"description":r["description"]}))
                }
            }
        }
        if repos.len() < 100 {
            break;
        }
    }
    let rows = Value::Array(found);
    let _ = fs::create_dir_all(path().parent()?);
    let _ = glib::file_set_contents(path(), &serde_json::to_vec(&rows).ok()?);
    Some(rows)
}
pub fn check() {
    github::check();
    if BUSY.replace(true) {
        return;
    }
    task(fetch, |rows| {
        BUSY.set(false);
        let Some(rows) = rows else {
            return;
        };
        let old = EXTRA.with_borrow(Clone::clone);
        set(&rows);
        let new = EXTRA.with_borrow(Clone::clone);
        let added: Vec<_> = new
            .iter()
            .filter(|a| !old.iter().any(|b| a.repo == b.repo))
            .map(|a| a.name)
            .collect();
        if !added.is_empty() {
            if let Some(app) = gio::Application::default() {
                let n = gio::Notification::new("Orbit Store · canek565");
                n.set_body(Some(&added.join(", ")));
                if background::pref("notify-news", 1) == 1 {
                    app.send_notification(Some("orbit-projects"), &n);
                }
            }
        }
        if !added.is_empty() || old.len() != new.len() {
            REFRESH.with_borrow(|f| {
                if let Some(f) = f {
                    f()
                }
            })
        }
    });
}
pub fn init(refresh: impl Fn() + 'static) {
    github::init();
    REFRESH.replace(Some(Box::new(refresh)));
    if let Ok(data) = fs::read(path()) {
        if let Ok(rows) = serde_json::from_slice(&data) {
            set(&rows)
        }
    }
    check();
}
#[test]
fn detect() {
    assert!(candidate(&serde_json::json!({"name":"NewApp"})).is_some());
    for r in [
        serde_json::json!({"name":"DriverRadar"}),
        serde_json::json!({"name":"IzuPro"}),
        serde_json::json!({"name":"other","fork":true}),
    ] {
        assert!(candidate(&r).is_none())
    }
    assert!(!published(
        &serde_json::json!([{"draft":true,"assets":[{"name":"foo.deb"}]}])
    ));
    assert!(published(
        &serde_json::json!([{"assets":[{"name":"Foo.AppImage"}]}])
    ));
}

pub fn refresh() {
    REFRESH.with_borrow(|f| {
        if let Some(f) = f {
            f()
        }
    })
}
