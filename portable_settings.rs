use super::*;
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Read},
    path::Path,
};
const PREFS: [(&str, usize, usize, usize); 6] = [
    ("theme", 0, 20, 0),
    ("language", 0, 9, 0),
    ("opacity", 75, 100, 100),
    ("motion", 0, 1, 1),
    ("size", 0, 2, 1),
    ("interval", 0, 4, 1),
];
const MAX: u64 = 1024 * 1024;
fn error() -> io::Error {
    io::Error::other("Повреждённый или неподдерживаемый профиль Orbit")
}
fn load(path: &Path) -> io::Result<Value> {
    if !path.is_file() {
        return Err(error());
    }
    let mut buf = Vec::new();
    fs::File::open(path)?.take(MAX + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > MAX {
        return Err(error());
    }
    serde_json::from_slice(&buf).map_err(|_| error())
}
pub(super) fn portable(s: &str) -> bool {
    if s.len() > 300 || s.contains(char::is_control) {
        return false;
    }
    match s.split_once(':') {
        Some(("git", repo)) => repo
            .split_once('/')
            .is_some_and(|(u, r)| following::login(u) && valid(r)),
        Some(("flat" | "desktop" | "arch" | "aur" | "exe", v)) => valid(v),
        Some(("name", v)) => !v.is_empty() && !v.contains('/'),
        _ => false,
    }
}
#[derive(Clone)]
struct Profile {
    prefs: BTreeMap<String, usize>,
    accent: String,
    favorites: BTreeSet<String>,
    users: BTreeSet<String>,
    collection: Option<BTreeSet<String>>,
}
impl Profile {
    fn read(v: Value) -> io::Result<Self> {
        if v["format"] != "orbit-settings-v1" {
            return Err(error());
        }
        let p = Self {
            collection: v
                .get("collection")
                .map(|s| serde_json::from_value(s.clone()))
                .transpose()?,
            prefs: serde_json::from_value(v["settings"].clone()).map_err(|_| error())?,
            accent: v["accent"].as_str().ok_or_else(error)?.into(),
            favorites: serde_json::from_value(v["favorites"].clone()).map_err(|_| error())?,
            users: serde_json::from_value(v["following"].clone()).map_err(|_| error())?,
        };
        if p.prefs.len() != PREFS.len()
            || !PREFS
                .iter()
                .all(|(k, a, b, _)| p.prefs.get(*k).is_some_and(|v| v >= a && v <= b))
            || (!p.accent.is_empty()
                && (p.accent.len() != 6 || !p.accent.bytes().all(|b| b.is_ascii_hexdigit())))
            || p.collection
                .as_ref()
                .is_some_and(|rows| !rows.iter().all(|id| collection::allowed(id)))
            || !p.users.iter().all(|s| following::login(s))
            || !p.favorites.iter().all(|s| portable(s))
        {
            return Err(error());
        }
        Ok(p)
    }
    fn value(&self) -> Value {
        let mut v = json!({"format":"orbit-settings-v1","settings":self.prefs,"favorites":self.favorites,"following":self.users,"accent":self.accent});
        if let Some(rows) = &self.collection {
            v["collection"] = json!(rows)
        }
        v
    }
    fn save(&self, path: &Path) -> io::Result<()> {
        let bytes = serde_json::to_vec_pretty(&self.value())?;
        if bytes.len() as u64 > MAX || path.is_symlink() {
            return Err(error());
        }
        glib::file_set_contents(path, &bytes).map_err(io::Error::other)
    }
}
struct Store {
    config: PathBuf,
    data: PathBuf,
}
impl Store {
    fn local() -> Self {
        Self {
            config: config().parent().unwrap().to_owned(),
            data: glib::user_data_dir().join("orbit-store"),
        }
    }
    fn backup(&self) -> PathBuf {
        self.config.join("before-import.json")
    }
    fn lists(&self) -> io::Result<(BTreeSet<String>, BTreeMap<String, String>)> {
        let fav = self.data.join("favorites.json");
        let users = self.config.join("following.json");
        Ok((
            if fav.exists() {
                serde_json::from_value(load(&fav)?)?
            } else {
                BTreeSet::new()
            },
            if users.exists() {
                serde_json::from_value(load(&users)?)?
            } else {
                BTreeMap::new()
            },
        ))
    }
    fn collection(&self) -> io::Result<BTreeSet<String>> {
        let path = self.data.join(collection::FILE);
        if !path.exists() {
            return Ok(BTreeSet::new());
        }
        Ok(serde_json::from_value(load(&path)?)?)
    }
    fn snapshot(&self) -> io::Result<Profile> {
        let (f, u) = self.lists()?;
        let mut prefs = BTreeMap::new();
        for (k, _, _, default) in PREFS {
            let path = self.config.join(k);
            let n = if path.exists() {
                fs::read_to_string(path)?
                    .trim()
                    .parse()
                    .map_err(|_| error())?
            } else {
                default
            };
            prefs.insert(k.into(), n);
        }
        let accent = self.config.join("accent");
        let p = Profile {
            prefs,
            accent: if accent.exists() {
                fs::read_to_string(accent)?
            } else {
                String::new()
            },
            favorites: f.into_iter().filter(|s| portable(s)).collect(),
            users: u.into_keys().collect(),
            collection: Some(self.collection()?),
        };
        Profile::read(p.value())
    }
    fn apply(&self, p: &Profile, merge: bool) -> io::Result<()> {
        let (mut f, mut users) = self.lists()?;
        if !merge {
            f.retain(|s| !portable(s));
            users.clear()
        }
        f.extend(p.favorites.clone());
        for s in &p.users {
            users.entry(s.clone()).or_default();
        }
        let mut changes: Vec<_> = PREFS
            .iter()
            .map(|(k, ..)| {
                (
                    self.config.join(k),
                    Some(p.prefs[*k].to_string().into_bytes()),
                )
            })
            .collect();
        changes.push((
            self.config.join("accent"),
            (!p.accent.is_empty()).then(|| p.accent.as_bytes().to_vec()),
        ));
        changes.push((
            self.data.join("favorites.json"),
            Some(serde_json::to_vec(&f)?),
        ));
        changes.push((
            self.config.join("following.json"),
            Some(serde_json::to_vec(&users)?),
        ));
        if let Some(rows) = &p.collection {
            let mut ids = if merge {
                self.collection()?
            } else {
                BTreeSet::new()
            };
            ids.extend(rows.clone());
            changes.push((
                self.data.join(collection::FILE),
                Some(serde_json::to_vec(&ids)?),
            ));
        }
        fs::create_dir_all(&self.config)?;
        fs::create_dir_all(&self.data)?;
        let mut old = vec![];
        for (path, _) in &changes {
            if path.is_symlink() {
                return Err(error());
            }
            old.push((
                path.clone(),
                if path.exists() {
                    Some(fs::read(path)?)
                } else {
                    None
                },
            ));
        }
        self.snapshot()?.save(&self.backup())?;
        for (i, (path, bytes)) in changes.iter().enumerate() {
            if let Err(e) = write(path, bytes.as_deref()) {
                for (k, v) in old[..i].iter().rev() {
                    write(k, v.as_deref())?
                }
                return Err(e);
            }
        }
        Ok(())
    }
}
fn write(path: &Path, data: Option<&[u8]>) -> io::Result<()> {
    match data {
        Some(b) => glib::file_set_contents(path, b).map_err(io::Error::other),
        None if path.exists() => fs::remove_file(path),
        None => Ok(()),
    }
}
fn preview(area: &Panel, path: &Path, restore: bool) {
    while let Some(c) = area.first_child() {
        area.remove(&c)
    }
    let p = match load(path).and_then(Profile::read) {
        Ok(p) => p,
        Err(e) => {
            area.append(&label(&e.to_string(), "hint"));
            return;
        }
    };
    let theme = THEMES
        .lines()
        .nth(p.prefs["theme"])
        .and_then(|s| s.split_whitespace().next())
        .unwrap_or("Системная");
    let lang = DICT
        .lines()
        .next()
        .unwrap()
        .split('|')
        .nth(p.prefs["language"])
        .unwrap();
    area.append(&label(
        &format!(
            "{theme} · {lang} · {}%   ♥ {}   GitHub {}",
            p.prefs["opacity"],
            p.favorites.len(),
            p.users.len()
        ),
        "strong",
    ));
    if let Some(rows) = &p.collection {
        area.append(&label(&format!("Мой каталог · {}", rows.len()), "hint"))
    }
    let merge = gtk::CheckButton::with_label("Объединить каталог, избранное и подписки");
    merge.set_active(!restore);
    area.append(&merge);
    if !p.users.is_empty() {
        let l = label(
            &format!(
                "GitHub · {}",
                p.users.iter().cloned().collect::<Vec<_>>().join(", ")
            ),
            "hint",
        );
        l.set_wrap(true);
        l.set_max_width_chars(72);
        area.append(&l)
    }
    let b = Button::with_label(if restore {
        "Восстановить предыдущий профиль"
    } else {
        "Применить профиль"
    });
    b.add_css_class("primary");
    area.append(&b);
    b.connect_clicked(move |b| match Store::local().apply(&p, merge.is_active()) {
        Ok(()) => {
            b.set_sensitive(false);
            b.set_label("Сохранено · полностью перезапустите Orbit")
        }
        Err(e) => b.set_label(&e.to_string()),
    });
}
pub fn settings(parent: &Panel) {
    let exp = gtk::Expander::new(Some("Перенос настроек между устройствами"));
    exp.add_css_class("card");
    let box_ = Panel::new(Vertical, 10);
    let l=label("Сохраните JSON на диск или в общую папку. На другом компьютере откройте этот файл через «Импорт». Перед применением Orbit сохраняет предыдущий профиль.","hint");
    l.set_wrap(true);
    l.set_max_width_chars(80);
    box_.append(&l);
    let row = Panel::new(Horizontal, 8);
    box_.append(&row);
    let area = Panel::new(Vertical, 8);
    box_.append(&area);
    for save in [true, false] {
        let b = Button::with_label(if save {
            "Экспорт"
        } else {
            "Импорт"
        });
        row.append(&b);
        let area = area.clone();
        b.connect_clicked(move |b| {
            let Some(w) = b.root().and_then(|r| r.downcast::<gtk::Window>().ok()) else {
                return;
            };
            let d = gtk::FileChooserNative::new(
                Some("Orbit Store · JSON"),
                Some(&w),
                if save {
                    gtk::FileChooserAction::Save
                } else {
                    gtk::FileChooserAction::Open
                },
                None,
                None,
            );
            if save {
                d.set_current_name("Orbit-settings.json")
            }
            let filter = gtk::FileFilter::new();
            filter.add_pattern("*.json");
            d.add_filter(&filter);
            let area = area.clone();
            d.connect_response(move |d, r| {
                if r == gtk::ResponseType::Accept {
                    if let Some(path) = d.file().and_then(|f| f.path()) {
                        if save {
                            while let Some(c) = area.first_child() {
                                area.remove(&c)
                            }
                            let msg = match Store::local().snapshot().and_then(|p| p.save(&path)) {
                                Ok(()) => "Профиль сохранён".to_string(),
                                Err(e) => e.to_string(),
                            };
                            area.append(&label(&msg, "hint"))
                        } else {
                            preview(&area, &path, false)
                        }
                    }
                }
                d.destroy()
            });
            d.show()
        });
    }
    row.append(&button("Откатить импорт", move || {
        preview(&area, &Store::local().backup(), true)
    }));
    exp.set_child(Some(&box_));
    parent.append(&exp)
}
#[test]
fn portable_roundtrip() {
    let t = std::env::temp_dir().join(glib::uuid_string_random().as_str());
    let s = Store {
        config: t.join("config"),
        data: t.join("data"),
    };
    fs::create_dir_all(&s.data).unwrap();
    fs::write(
        s.data.join("favorites.json"),
        r#"["image:/private/path","flat:org.demo.App"]"#,
    )
    .unwrap();
    let mut p = s.snapshot().unwrap();
    assert!(!p.value().to_string().contains("private"));
    p.users.insert("demo".into());
    p.prefs.insert("theme".into(), 3);
    p.favorites.clear();
    p.collection = Some(BTreeSet::from(["git:canek565/Orbit".into()]));
    let mut legacy = p.value();
    legacy.as_object_mut().unwrap().remove("collection");
    let legacy = Profile::read(legacy).unwrap();
    s.apply(&p, true).unwrap();
    assert_eq!(s.snapshot().unwrap().favorites.len(), 1);
    let prev = Profile::read(load(&s.backup()).unwrap()).unwrap();
    assert_eq!(s.collection().unwrap().len(), 1);
    s.apply(&legacy, false).unwrap();
    assert_eq!(s.collection().unwrap().len(), 1);
    s.apply(&prev, false).unwrap();
    assert!(s.collection().unwrap().is_empty());
    assert_eq!(s.snapshot().unwrap().prefs["theme"], 0);
    assert!(s.snapshot().unwrap().users.is_empty());
    assert_eq!(s.lists().unwrap().0.len(), 2);
    for (k, val) in [
        ("settings", json!({"../file":1})),
        ("accent", json!("red")),
        ("favorites", json!(["image:/private"])),
        ("following", json!(["--arg"])),
    ] {
        let mut v = p.value();
        v[k] = val;
        assert!(Profile::read(v).is_err())
    }
    fs::remove_dir_all(t).unwrap()
}
