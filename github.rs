use super::*;
use std::cell::{Cell, RefCell};
thread_local! {
 static FEED:RefCell<Vec<App>>=const{RefCell::new(Vec::new())};
 static BUSY:Cell<bool>=const{Cell::new(false)};
 static STATUS:RefCell<String>=RefCell::new("GitHub".into());
 static VIEW:RefCell<Option<glib::WeakRef<Label>>>=const{RefCell::new(None)};
}
pub fn repository(s: &str) -> bool {
    s.split_once('/').is_some_and(|(u, r)| {
        !u.is_empty()
            && u.len() <= 39
            && u.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && r.len() <= 100
            && r != "."
            && r != ".."
            && !r.is_empty()
            && r.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    })
}
fn parse(v: &Value) -> Option<App> {
    let name = v["full_name"].as_str().filter(|s| repository(s))?;
    if v["private"] == true || v["disabled"] == true {
        return None;
    }
    Some(App {
        repo: inventory::save(name),
        name: inventory::save(name),
        cat: "GitHub",
        desc: inventory::save(
            &v["description"]
                .as_str()
                .unwrap_or("GitHub")
                .chars()
                .take(220)
                .collect::<String>(),
        ),
        ..App::default()
    })
}
fn search(q: &str, page: u32, recent: bool) -> Value {
    let q = q
        .trim()
        .trim_start_matches("https://github.com/")
        .trim_end_matches('/');
    if repository(q) {
        let v = json(&format!("https://api.github.com/repos/{q}"));
        if v["full_name"].is_string() {
            return serde_json::json!({"items":[v],"total_count":1});
        }
        return Value::Null;
    }
    let escaped = glib::Uri::escape_string(q, None, false);
    let suffix = if recent {
        "&sort=updated&order=desc&per_page=100"
    } else {
        "&per_page=30"
    };
    json(&format!(
        "https://api.github.com/search/repositories?q={escaped}&page={page}{suffix}"
    ))
}
fn path() -> PathBuf {
    glib::user_cache_dir().join("orbit-store/public-releases.json")
}
fn cache() -> Vec<Value> {
    fs::read(path())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
fn scan() -> Option<(Vec<Value>, usize, usize)> {
    let mut old = cache();
    let cursor = path().with_file_name("public-cursor");
    let turn = fs::read_to_string(&cursor)
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(0)
        % 100;
    let topics = [
        "desktop-app",
        "linux",
        "windows",
        "appimage",
        "desktop-application",
    ];
    let q = format!("topic:{} archived:false", topics[turn % topics.len()]);
    let data = search(&q, 1, true);
    let rows = data["items"].as_array()?;
    let mut checked = 0;
    let mut added = 0;
    for r in rows
        .iter()
        .filter(|r| r["fork"] != true && r["archived"] != true)
        .cycle()
        .skip((turn / topics.len()) * 6)
        .take(rows.len().min(6))
    {
        let Some(repo) = r["full_name"].as_str().filter(|s| repository(s)) else {
            continue;
        };
        let releases = json(&format!(
            "https://api.github.com/repos/{repo}/releases?per_page=5"
        ));
        let Some(items) = releases.as_array() else {
            continue;
        };
        checked += 1;
        let Some(v) = items
            .iter()
            .find(|v| projects::published(&serde_json::json!([v])))
        else {
            continue;
        };
        let Some(tag) = v["tag_name"].as_str() else {
            continue;
        };
        if old
            .iter()
            .any(|v| v["full_name"] == repo && v["tag"] == tag)
        {
            continue;
        }
        old.retain(|v| v["full_name"] != repo);
        old.insert(
            0,
            serde_json::json!({"full_name":repo,"description":r["description"],"tag":tag}),
        );
        added += 1;
    }
    if checked == 0 {
        return None;
    }
    old.truncate(500);
    let _ = fs::create_dir_all(path().parent()?);
    let _ = glib::file_set_contents(path(), &serde_json::to_vec(&old).ok()?);
    let _ = fs::write(cursor, ((turn + 1) % 100).to_string());
    Some((old, checked, added))
}
fn status(value: String) {
    VIEW.with_borrow(|w| {
        if let Some(l) = w.as_ref().and_then(|w| w.upgrade()) {
            l.set_text(&value)
        }
    });
    STATUS.replace(value);
}
pub fn apps() -> Vec<App> {
    FEED.with_borrow(Clone::clone)
}
pub fn init() {
    FEED.replace(cache().iter().filter_map(parse).collect());
}
pub fn check() {
    if BUSY.replace(true) {
        return;
    }
    status(format!("GitHub · {}", tr("Проверка…")));
    task(scan, |out| {
        BUSY.set(false);
        if let Some((rows, checked, added)) = out {
            FEED.replace(rows.iter().filter_map(parse).collect());
            status(format!(
                "GitHub · {} · {} {} · +{}",
                tr("Публичные проекты"),
                checked,
                tr("релизов проверено"),
                added
            ));
            if added > 0 {
                projects::refresh()
            }
        } else {
            status(format!(
                "GitHub · {}",
                tr("GitHub недоступен или исчерпан лимит запросов")
            ))
        }
    });
}
pub fn controls(p: &Panel) {
    let r = Panel::new(Horizontal, 10);
    let l = label(&STATUS.with_borrow(Clone::clone), "strong");
    l.set_hexpand(true);
    l.set_wrap(true);
    VIEW.replace(Some(l.downgrade()));
    r.append(&l);
    r.append(&button("Проверить снова", || {
        projects::check();
        following::check()
    }));
    p.append(&r);
    let note=label("Новые выпуски разных авторов, ваши подписки и проекты canek565. Проверка проходит партиями.","hint");
    note.set_wrap(true);
    p.append(&note)
}
pub fn online(p: &Panel, q: &str) {
    let term = q.trim().to_owned();
    if term.is_empty() {
        let l = label(
            "Введите название или автор/проект для поиска по GitHub",
            "hint",
        );
        l.set_wrap(true);
        p.append(&l);
        return;
    }
    let b = Button::with_label(tr("Искать по всему GitHub"));
    b.add_css_class("primary");
    let out = Panel::new(Vertical, 6);
    let msg = label("", "hint");
    msg.set_wrap(true);
    let row = Panel::new(Horizontal, 10);
    row.append(&b);
    row.append(&msg);
    p.append(&row);
    p.append(&out);
    let page = std::rc::Rc::new(Cell::new(1u32));
    let weak = out.downgrade();
    b.connect_clicked(move |b| {
        let Some(out) = weak.upgrade() else { return };
        let i = page.get();
        let term = term.clone();
        let b = b.clone();
        let msg = msg.clone();
        let page = page.clone();
        b.set_sensitive(false);
        msg.set_text(tr("Проверка…"));
        task(
            move || search(&term, i, false),
            move |v| {
                let Some(items) = v["items"].as_array() else {
                    msg.set_text(tr("GitHub недоступен или исчерпан лимит запросов"));
                    b.set_sensitive(true);
                    return;
                };
                let g = grid();
                for a in items.iter().filter_map(parse) {
                    g.insert(&card(a), -1)
                }
                out.append(&g);
                let total = v["total_count"].as_u64().unwrap_or(0);
                msg.set_text(&format!(
                    "GitHub · {} · {}",
                    total,
                    tr("Наличие файлов проверяется в карточке")
                ));
                if i * 30 < total.min(990) as u32 && items.len() == 30 {
                    page.set(i + 1);
                    b.set_label("GitHub  +30");
                    b.set_sensitive(true)
                } else if items.is_empty() {
                    b.set_sensitive(true)
                }
            },
        );
    });
}
#[test]
fn repo_names() {
    for bad in ["a/../b", "a/..", "a/b?", "a/b#", "/b", "a/b/c"] {
        assert!(!repository(bad))
    }
    assert!(repository("some-one/an_app.git"));
    assert!(parse(&serde_json::json!({"private":true,"full_name":"a/b"})).is_none())
}
#[test]
#[ignore]
fn public() {
    assert!(!search("vlc", 1, false)["items"]
        .as_array()
        .unwrap()
        .is_empty());
    assert_eq!(
        search("rust-lang/rust", 1, false)["items"][0]["full_name"],
        "rust-lang/rust"
    );
}

#[test]
#[ignore]
fn releases_live() {
    let (_, count, added) = scan().unwrap();
    println!("checked {count} added {added}");
    assert!(count > 0)
}
