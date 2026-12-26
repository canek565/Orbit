use super::*;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};
#[derive(Default)]
struct Package {
    installed: bool,
    builds: Vec<(String, String)>,
}
type Catalog = BTreeMap<String, Package>;
type Basket = BTreeMap<String, String>;
thread_local! {
 static PICKS:RefCell<Basket>=RefCell::default();
 static SOURCE:RefCell<String>=RefCell::default();
}
fn parse(s: &str) -> Catalog {
    let mut map = Catalog::new();
    for line in s.lines() {
        let mut parts = line.split_whitespace();
        let (Some(repo), Some(name), Some(version)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if !valid(repo) || !valid(name) {
            continue;
        }
        let pkg = map.entry(name.into()).or_default();
        pkg.installed |= parts.next().is_some_and(|s| s.starts_with("[installed"));
        if !pkg.builds.iter().any(|(r, _)| r == repo) {
            pkg.builds.push((repo.into(), version.into()))
        }
    }
    map
}
fn targets(b: &Basket) -> Option<Vec<String>> {
    if b.is_empty() || b.len() > 100 {
        return None;
    }
    b.iter()
        .map(|(n, r)| (valid(n) && valid(r)).then(|| format!("{r}/{n}")))
        .collect()
}
fn preview(ids: &[String]) -> Result<(String, u64), String> {
    let mut args = vec![
        "-Sp",
        "--needed",
        "--noconfirm",
        "--print-format",
        "%r/%n %v %s",
        "--",
    ];
    args.extend(ids.iter().map(String::as_str));
    let data = maintenance::read("pacman", &args)?;
    let mut bytes = 0u64;
    let mut lines = Vec::new();
    for line in data.lines() {
        let Some((name, size)) = line.rsplit_once(' ') else {
            return Err(line.into());
        };
        let n = size.parse::<u64>().map_err(|_| line.to_owned())?;
        bytes = bytes.saturating_add(n);
        lines.push(format!("{name}   ·   {:.2} MiB", n as f64 / 1048576.))
    }
    if lines.is_empty() {
        return Err("Нет пакетов для установки".into());
    }
    Ok((lines.join("\n"), bytes))
}
fn summary(p: &Panel) {
    while let Some(c) = p.first_child() {
        p.remove(&c)
    }
    let Some(ids) = PICKS.with_borrow(targets) else {
        return;
    };
    let row = Panel::new(Horizontal, 8);
    let count = label(&format!("{} · {}", tr("Выбрано"), ids.len()), "strong");
    count.set_hexpand(true);
    row.append(&count);
    let selected = label(&ids.join(", "), "hint");
    selected.set_wrap(true);
    selected.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    let result = Panel::new(Vertical, 6);
    let weak = result.downgrade();
    let b = Button::with_label(tr("Проверить зависимости"));
    b.add_css_class("primary");
    b.connect_clicked(move |b| {
        let Some(out) = weak.upgrade() else { return };
        while let Some(c) = out.first_child() {
            out.remove(&c)
        }
        b.set_sensitive(false);
        out.append(&label("Проверка…", "hint"));
        let target = out.downgrade();
        let btn = b.downgrade();
        let ids = ids.clone();
        let query = ids.clone();
        task(
            move || preview(&query),
            move |res| {
                let (Some(out), Some(b)) = (target.upgrade(), btn.upgrade()) else {
                    return;
                };
                b.set_sensitive(true);
                while let Some(c) = out.first_child() {
                    out.remove(&c)
                }
                match res {
                    Err(e) => {
                        let l = label(&e, "hint");
                        l.set_wrap(true);
                        out.append(&l)
                    }
                    Ok((list, size)) => {
                        out.append(&label(
                            &format!(
                                "{} · {}   ·   {:.2} MiB",
                                tr("Пакеты с зависимостями"),
                                list.lines().count(),
                                size as f64 / 1048576.
                            ),
                            "strong",
                        ));
                        let l = label(&list, "hint");
                        l.set_selectable(true);
                        l.set_wrap(true);
                        l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
                        let sc = gtk::ScrolledWindow::builder()
                            .child(&l)
                            .hscrollbar_policy(gtk::PolicyType::Never)
                            .propagate_natural_height(true)
                            .max_content_height(180)
                            .build();
                        out.append(&sc);
                        let row = Panel::new(Horizontal, 8);
                        let weak = out.downgrade();
                        let install = button("Установить", move || {
                            if jobs::busy() || PICKS.with_borrow(targets).as_ref() != Some(&ids) {
                                return;
                            }
                            let mut cmd = vec![
                                "sudo".into(),
                                "pacman".into(),
                                "-S".into(),
                                "--needed".into(),
                            ];
                            cmd.extend(ids.clone());
                            jobs::start(cmd)
                        });
                        install.set_sensitive(exists("pkexec"));
                        row.append(&install);
                        row.append(&button("Отмена", move || {
                            if let Some(out) = weak.upgrade() {
                                while let Some(c) = out.first_child() {
                                    out.remove(&c)
                                }
                            }
                        }));
                        out.append(&row)
                    }
                }
            },
        )
    });
    row.append(&b);
    p.append(&row);
    p.append(&selected);
    p.append(&result)
}
fn draw(p: &Panel, map: Rc<Catalog>, q: &str, repo: &str) {
    while let Some(c) = p.first_child() {
        p.remove(&c)
    }
    let rows: Vec<_> = map
        .iter()
        .filter(|(name, pkg)| {
            name.contains(q) && (repo.is_empty() || pkg.builds.iter().any(|(s, _)| s == repo))
        })
        .map(|(n, _)| n.clone())
        .collect();
    let head = Panel::new(Horizontal, 8);
    let total = label(&format!("{} {}", rows.len(), tr("пакетов")), "hint");
    total.set_hexpand(true);
    head.append(&total);
    let target = p.downgrade();
    let query = q.to_owned();
    let source = repo.to_owned();
    let catalog = map.clone();
    head.append(&button("Сбросить", move || {
        PICKS.with_borrow_mut(|p| p.clear());
        if let Some(p) = target.upgrade() {
            draw(&p, catalog.clone(), &query, &source)
        }
    }));
    p.append(&head);
    let selection = Panel::new(Vertical, 6);
    summary(&selection);
    p.append(&selection);
    let iter = RefCell::new(rows.into_iter());
    let weak = p.downgrade();
    let source = repo.to_owned();
    let more = Button::new();
    more.connect_clicked(move |b| {
        let Some(panel) = weak.upgrade() else { return };
        let mut it = iter.borrow_mut();
        for name in it.by_ref().take(40) {
            let pkg = &map[&name];
            let row = Panel::new(Horizontal, 10);
            row.add_css_class("card");
            let l = label(&name, "strong");
            l.set_hexpand(true);
            l.set_ellipsize(gtk::pango::EllipsizeMode::End);
            l.set_tooltip_text(Some(&name));
            let names: Vec<_> = pkg
                .builds
                .iter()
                .map(|(s, v)| format!("{s} · {v}"))
                .collect();
            let menu =
                gtk::DropDown::from_strings(&names.iter().map(String::as_str).collect::<Vec<_>>());
            let pick = PICKS.with_borrow(|p| p.get(&name).cloned());
            let preferred = pick.as_deref().unwrap_or(&source);
            menu.set_selected(
                pkg.builds
                    .iter()
                    .position(|(s, _)| s == preferred)
                    .unwrap_or(0) as u32,
            );
            if pkg.installed {
                row.append(&label("✓", "brand"));
                row.append(&l);
                row.append(&label("Установлено", "hint"))
            } else {
                let check = gtk::CheckButton::new();
                check.set_active(pick.is_some());
                check.set_tooltip_text(Some(&name));
                let builds = pkg.builds.clone();
                let weak = selection.downgrade();
                let change = Rc::new(move |active: bool, index: u32| {
                    let Some(p) = weak.upgrade() else {
                        return false;
                    };
                    let accepted = PICKS.with_borrow_mut(|items| {
                        if !active {
                            items.remove(&name);
                            return true;
                        }
                        if items.len() >= 100 && !items.contains_key(&name) {
                            return false;
                        }
                        let Some((r, _)) = builds.get(index as usize) else {
                            return false;
                        };
                        items.insert(name.clone(), r.clone());
                        true
                    });
                    summary(&p);
                    accepted
                });
                let action = change.clone();
                let dropdown = menu.downgrade();
                check.connect_toggled(move |c| {
                    if let Some(m) = dropdown.upgrade() {
                        if !action(c.is_active(), m.selected()) {
                            c.set_active(false)
                        }
                    }
                });
                let weak = check.downgrade();
                menu.connect_selected_notify(move |m| {
                    if weak.upgrade().is_some_and(|c| c.is_active()) {
                        change(true, m.selected());
                    }
                });
                row.append(&check);
                row.append(&l)
            }
            row.append(&menu);
            panel.append(&row)
        }
        b.set_sensitive(it.len() > 0)
    });
    autoload(p, more)
}
pub fn page(p: &Panel, q: &str) {
    p.append(&label("Pacman", "title"));
    let q = q.trim().to_ascii_lowercase();
    live_actions::bind(p, move |p| {
        let weak = p.downgrade();
        let q = q.clone();
        p.append(&label("Проверка…", "hint"));
        glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || {
            if weak.upgrade().is_none() {
                return;
            }
            task(
                || maintenance::read("pacman", &["-Sl"]).map(|s| parse(&s)),
                move |res| {
                    let Some(p) = weak.upgrade() else { return };
                    while let Some(c) = p.first_child() {
                        p.remove(&c)
                    }
                    let map = match res {
                        Ok(m) => Rc::new(m),
                        Err(e) => {
                            p.append(&label(&e, "hint"));
                            return;
                        }
                    };
                    PICKS.with_borrow_mut(|b| {
                        b.retain(|n, s| {
                            map.get(n).is_some_and(|pkg| {
                                !pkg.installed && pkg.builds.iter().any(|(r, _)| r == s)
                            })
                        })
                    });
                    let mut sources = vec![String::new()];
                    sources.extend(
                        map.values()
                            .flat_map(|p| p.builds.iter().map(|(s, _)| s.clone()))
                            .collect::<BTreeSet<_>>(),
                    );
                    let menu = gtk::DropDown::from_strings(
                        &sources
                            .iter()
                            .map(|s| {
                                if s.is_empty() {
                                    tr("Все")
                                } else {
                                    s.as_str()
                                }
                            })
                            .collect::<Vec<_>>(),
                    );
                    menu.set_selected(
                        SOURCE.with_borrow(|s| {
                            sources.iter().position(|r| r == s).unwrap_or(0) as u32
                        }),
                    );
                    p.append(&menu);
                    let list = Panel::new(Vertical, 8);
                    p.append(&list);
                    draw(&list, map.clone(), &q, &sources[menu.selected() as usize]);
                    menu.connect_selected_notify(move |m| {
                        if let Some(s) = sources.get(m.selected() as usize) {
                            SOURCE.with_borrow_mut(|v| *v = s.clone());
                            draw(&list, map.clone(), &q, s)
                        }
                    });
                },
            )
        });
    })
}
#[test]
fn merged() {
    let map =
        parse("chaotic-aur demo 1.1\nextra demo 1.0 [installed: 1.1]\nextra foo 2\nextra ../bad 1");
    assert_eq!(map.len(), 2);
    assert_eq!(map["demo"].builds[0].0, "chaotic-aur");
    assert!(map["demo"].installed);
    assert!(targets(&Basket::from([("--bad".into(), "extra".into())])).is_none())
}
#[test]
#[ignore]
fn local() {
    let map = parse(&maintenance::read("pacman", &["-Sl"]).unwrap());
    println!("{} unique", map.len());
    let ids = vec!["extra/hatari".into(), "extra/hedgewars".into()];
    let (list, size) = preview(&ids).unwrap();
    println!("{size} {}", list.lines().count());
    assert!(size > 0)
}
