use super::*;
use std::{cell::RefCell, collections::HashMap};
#[derive(Clone, Copy, Eq, PartialEq, Hash, Debug)]
pub enum Source {
    GitLab,
    Codeberg,
}
use Source::*;
const ALL: [Source; 2] = [GitLab, Codeberg];
impl Source {
    pub fn from_page(page: &str) -> Option<Self> {
        ALL.into_iter().find(|s| s.title() == page)
    }
    fn title(self) -> &'static str {
        match self {
            GitLab => "GitLab",
            Codeberg => "Codeberg",
        }
    }
    fn base(self) -> &'static str {
        match self {
            GitLab => "https://gitlab.com/",
            Codeberg => "https://codeberg.org/",
        }
    }
    fn path(self, input: &str) -> Option<&str> {
        let path = input
            .strip_prefix(self.base())
            .unwrap_or(input)
            .trim_end_matches('/');
        let path = path.split("/-/").next()?;
        let path = path.strip_suffix(".git").unwrap_or(path);
        let n = path.split('/').count();
        (path.len() < 160 && n >= 2 && (self == GitLab || n == 2) && path.split('/').all(valid))
            .then_some(path)
    }
    fn api(self, r: &str) -> String {
        match self {
            GitLab => format!(
                "https://gitlab.com/api/v4/projects/{}",
                glib::Uri::escape_string(r, None, false)
            ),
            Codeberg => format!("https://codeberg.org/api/v1/repos/{r}"),
        }
    }
    fn releases(self, r: &str) -> String {
        format!(
            "{}/releases?{}",
            self.api(r),
            if self == GitLab {
                "per_page=5"
            } else {
                "limit=5"
            }
        )
    }
    fn archive(self, r: &str) -> String {
        match self {
            GitLab => format!("{}/repository/archive.zip", self.api(r)),
            Codeberg => format!("{}{r}/archive/HEAD.zip", self.base()),
        }
    }
    fn search(self, q: &str) -> String {
        let q = glib::Uri::escape_string(q, None, false);
        match self {
            GitLab => format!(
                "https://gitlab.com/api/v4/projects?search={q}&per_page=15&order_by=star_count"
            ),
            Codeberg => format!("https://codeberg.org/api/v1/repos/search?q={q}&limit=15"),
        }
    }
    fn file<'a>(self, r: &str, v: &'a Value) -> Option<(&'a str, &'a str)> {
        let (key, segment) = match self {
            GitLab => ("url", "-/"),
            Codeberg => ("browser_download_url", "releases/download/"),
        };
        let url = v[key].as_str()?;
        let tail = url.strip_prefix(&format!("{}{r}/{segment}", self.base()))?;
        if !tail.split('/').all(valid) {
            return None;
        }
        let name = tail.rsplit('/').next()?;
        let low = name.to_ascii_lowercase();
        [
            ".deb",
            ".rpm",
            ".zip",
            ".appimage",
            ".flatpak",
            ".flatpakref",
            ".tar.gz",
            ".tar.xz",
            ".tar.zst",
            ".tgz",
            "-linux-amd64",
            "-linux-arm64",
        ]
        .iter()
        .any(|ext| low.ends_with(ext))
        .then_some((name, url))
    }
}
thread_local! {static INDEX:RefCell<HashMap<(bool,Source),HashMap<String,&'static str>>>=RefCell::default();}
pub fn record(id: &str, root: roxmltree::Node<'_, '_>, arch: bool) {
    for s in ALL {
        for kind in ["vcs-browser", "homepage", "bugtracker"] {
            if let Some(r) = root
                .children()
                .filter(|n| n.has_tag_name("url") && n.attribute("type") == Some(kind))
                .filter_map(|n| n.text())
                .filter(|u| u.starts_with(s.base()))
                .find_map(|u| {
                    let u = u.trim_end_matches('/');
                    s.path(u.strip_suffix("/issues").unwrap_or(u))
                })
            {
                INDEX.with_borrow_mut(|m| {
                    m.entry((arch, s))
                        .or_default()
                        .insert(id.into(), inventory::save(r));
                });
                break;
            }
        }
    }
}
pub fn repo(a: App, s: Source) -> Option<&'static str> {
    INDEX.with_borrow(|m| {
        [(false, a.flat), (true, a.arch)]
            .into_iter()
            .find_map(|(arch, id)| m.get(&(arch, s))?.get(id).copied())
    })
}
fn request(p: &Panel, title: &str, url: String, render: impl Fn(&Panel, Value) + 'static) {
    let render = std::rc::Rc::new(render);
    let out = Panel::new(Vertical, 6);
    let weak = out.downgrade();
    let b = Button::with_label(title);
    b.connect_clicked(move |b| {
        let Some(out) = weak.upgrade() else { return };
        while let Some(c) = out.first_child() {
            out.remove(&c)
        }
        out.append(&label("…", "dim-label"));
        b.set_sensitive(false);
        let render = render.clone();
        let btn = b.downgrade();
        let target = out.downgrade();
        let url = url.clone();
        task(
            move || json(&url),
            move |v| {
                if let (Some(b), Some(out)) = (btn.upgrade(), target.upgrade()) {
                    b.set_sensitive(true);
                    while let Some(c) = out.first_child() {
                        out.remove(&c)
                    }
                    render(&out, v)
                }
            },
        )
    });
    p.append(&b);
    p.append(&out)
}
fn project(p: &Panel, s: Source, r: &str) {
    let exp = gtk::Expander::builder()
        .label(format!("{}   ·   {r}", s.title()))
        .build();
    let body = Panel::new(Vertical, 6);
    pad(&body, 8);
    let url = s.releases(r);
    let path = r.to_string();
    request(
        &body,
        "Загрузить выпуски",
        url,
        move |out, v| {
            if !v.is_array() {
                out.append(&label(
                    "Проверьте адрес проекта и повторите запрос",
                    "dim-label",
                ));
                return;
            };
            let path = path.clone();
            versions::picker(out, v, false, move |out, selected| {
                let mut count = 0;
                for rel in selected.as_array().into_iter().flatten() {
                    let assets = &rel["assets"];
                    let files = if s == GitLab {
                        &assets["links"]
                    } else {
                        assets
                    };
                    let mut first = true;
                    for item in files.as_array().into_iter().flatten().take(40) {
                        if let Some((name, link)) = s.file(&path, item) {
                            if first {
                                out.append(&label(
                                    rel["tag_name"].as_str().unwrap_or(""),
                                    "heading",
                                ));
                                first = false
                            }
                            out.append(&downloads::download(
                                name,
                                link,
                                item["size"].as_u64(),
                                None,
                                None,
                            ));
                            count += 1;
                        }
                    }
                }
                if count == 0 {
                    out.append(&label(
                        "Подходящих файлов в последних выпусках нет",
                        "dim-label",
                    ))
                }
            });
        },
    );
    body.append(&downloads::download(
        &format!("source-{}.zip", r.replace('/', "-")),
        &s.archive(r),
        None,
        None,
        None,
    ));
    exp.set_child(Some(&body));
    p.append(&exp)
}
pub fn details(p: &Panel, a: App) {
    for s in ALL {
        if let Some(r) = repo(a, s) {
            project(p, s, r)
        }
    }
}
pub fn online(p: &Panel, s: Source, q: &str) {
    if let Some(r) = s.path(q) {
        project(p, s, r);
        return;
    }
    if q.len() < 2 || q.len() > 120 || q.contains('/') {
        p.append(&label(
            "Введите название, автор/проект или ссылку на проект",
            "dim-label",
        ));
        return;
    }
    request(
        p,
        &format!("Искать в {}", s.title()),
        s.search(q),
        move |out, v| {
            let (rows, key) = if s == GitLab {
                (&v, "path_with_namespace")
            } else {
                (&v["data"], "full_name")
            };
            let Some(rows) = rows.as_array() else {
                out.append(&label(
                    "Поиск недоступен. Введите автор/проект",
                    "dim-label",
                ));
                return;
            };
            for row in rows.iter().take(15) {
                if let Some(r) = row[key].as_str().and_then(|r| s.path(r)) {
                    project(out, s, r)
                }
            }
            if out.first_child().is_none() {
                out.append(&label("Ничего не найдено", "dim-label"))
            }
        },
    )
}
#[test]
fn paths() {
    assert_eq!(
        GitLab.path("https://gitlab.com/team/sub/App/-/issues"),
        Some("team/sub/App")
    );
    for bad in [
        "https://codeberg.org.evil/a/b",
        "a/../b",
        "user//repo",
        "a/b?x",
    ] {
        assert!(Codeberg.path(bad).is_none())
    }
    assert!(Codeberg.path("a/b/c").is_none());
    for host in ["evil.org", "codeberg.org"] {
        let v = serde_json::json!({"browser_download_url":format!("https://{host}/a/b/releases/download/v1/test.deb")});
        assert_eq!(Codeberg.file("a/b", &v).is_some(), host == "codeberg.org")
    }
}
#[test]
#[ignore]
fn local() {
    let list = extended();
    for s in ALL {
        let n = list.iter().filter(|a| repo(**a, s).is_some()).count();
        println!("{s:?} {n}");
        assert!(n > 0)
    }
}
#[test]
#[ignore]
fn live() {
    for (s, r) in [(GitLab, "inkscape/inkscape"), (Codeberg, "forgejo/forgejo")] {
        assert!(json(&s.releases(r)).is_array(), "{s:?}")
    }
}
