use super::*;
use std::collections::BTreeSet;
pub const FILE: &str = "collection.json";
pub fn allowed(id: &str) -> bool {
    if let Some(repo) = id.strip_prefix("git:") {
        github::repository(repo) && following::login(repo.split('/').next().unwrap_or(""))
    } else {
        portable_settings::portable(id)
    }
}
fn repo_key(input: &str) -> Option<String> {
    let raw = input.trim().trim_end_matches('/');
    let repo = raw.strip_prefix("https://github.com/").unwrap_or(raw);
    let id = format!("git:{}", repo.strip_suffix(".git").unwrap_or(repo));
    allowed(&id).then_some(id)
}
fn same(a: &str, b: &str) -> bool {
    a == b || a.starts_with("git:") && a.eq_ignore_ascii_case(b)
}
fn update(id: &str, add: bool) -> Result<(), String> {
    if !allowed(id) {
        return Err("Некорректный идентификатор".into());
    }
    let mut ids = library::read(FILE);
    ids.retain(|k| !same(k, id));
    if add {
        ids.push(id.into())
    }
    library::write(FILE, &ids)
}
pub fn control(p: &Panel, a: App) {
    let key = library::key(a);
    if !allowed(&key) {
        return;
    }
    let b = Button::new();
    let set = |b: &Button, yes| {
        b.set_label(tr(if yes {
            "Убрать из каталога"
        } else {
            "+ В мой каталог"
        }))
    };
    set(&b, library::read(FILE).iter().any(|s| same(s, &key)));
    b.connect_clicked(move |b| {
        let add = !library::read(FILE).iter().any(|s| same(s, &key));
        match update(&key, add) {
            Ok(()) => set(b, add),
            Err(e) => b.set_label(&e),
        }
    });
    p.append(&b)
}
pub fn page(p: &Panel, q: &str) {
    let ids: BTreeSet<_> = library::read(FILE)
        .into_iter()
        .filter(|s| allowed(s))
        .collect();
    let header = Panel::new(Horizontal, 10);
    let title = label(&format!("{} · {}", tr("Мой каталог"), ids.len()), "title");
    title.set_hexpand(true);
    header.append(&title);
    header.append(&button("Настройки", || home::go("Настройки")));
    p.append(&header);
    developer::section(p);
    let form = Panel::new(Horizontal, 10);
    let input = gtk::Entry::new();
    input.set_hexpand(true);
    input.set_placeholder_text(Some("https://github.com/owner/project"));
    let add = Button::with_label(tr("Добавить GitHub"));
    add.add_css_class("primary");
    form.append(&input);
    form.append(&add);
    p.append(&form);
    let msg = label("", "hint");
    msg.set_visible(false);
    p.append(&msg);
    let weak = add.downgrade();
    input.connect_activate(move |_| {
        if let Some(b) = weak.upgrade() {
            b.emit_clicked()
        }
    });
    add.connect_clicked(move |_| {
        let Some(id) = repo_key(&input.text()) else {
            msg.set_text("Введите owner/project или ссылку на репозиторий GitHub");
            msg.set_visible(true);
            return;
        };
        match update(&id, true) {
            Ok(()) => home::go("Мой каталог"),
            Err(e) => {
                msg.set_text(&e);
                msg.set_visible(true)
            }
        }
    });
    if ids.is_empty() {
        let help=label("Сохраняйте приложения из карточек кнопкой «+ В мой каталог» или добавьте ссылку GitHub. Для переноса выберите «Настройки» → «Перенос настроек между устройствами».","hint");
        help.set_wrap(true);
        help.set_max_width_chars(72);
        p.append(&help);
        return;
    }
    let query = q.to_lowercase();
    let mut resolved = vec![];
    let normalized = |key: &str| {
        if key.starts_with("git:") {
            key.to_ascii_lowercase()
        } else {
            key.to_owned()
        }
    };
    let mut apps = std::collections::HashMap::new();
    for a in projects::all() {
        apps.entry(normalized(&library::key(a))).or_insert(a);
    }
    let mut seen = BTreeSet::new();
    for id in ids {
        if !seen.insert(normalized(&id)) {
            continue;
        }
        let found = apps.get(&normalized(&id)).copied().or_else(|| {
            id.strip_prefix("git:").map(|r| App {
                repo: inventory::save(r),
                name: inventory::save(r),
                cat: "GitHub",
                desc: "GitHub",
                ..App::default()
            })
        });
        if let Some(a) = found {
            if format!("{} {} {}", a.name, a.desc, id)
                .to_lowercase()
                .contains(&query)
            {
                resolved.push(a)
            }
        } else if id.to_lowercase().contains(&query) {
            let row = Panel::new(Horizontal, 10);
            let name = label(&format!("{id} · недоступно в текущих источниках"), "hint");
            name.set_hexpand(true);
            name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            row.append(&name);
            row.append(&button("Убрать из каталога", move || {
                if update(&id, false).is_ok() {
                    home::go("Мой каталог")
                }
            }));
            p.append(&row)
        }
    }
    let filters = Panel::new(Horizontal, 8);
    let sources = gtk::DropDown::from_strings(&[
        tr("Все источники"),
        "GitHub",
        "Flatpak",
        "Arch",
        "AUR",
        "AppImage",
    ]);
    let status = gtk::DropDown::from_strings(&[tr("Все"), tr("Установлено"), tr("Не установлено")]);
    let order = gtk::DropDown::from_strings(&[tr("По алфавиту"), "Z → A", tr("Сначала новые")]);
    let count = label("", "hint");
    count.set_hexpand(true);
    count.set_xalign(1.);
    let options = [sources, status, order];
    for (idx, menu) in options.iter().enumerate() {
        menu.set_selected(FILTERS.with(|f| f.get()[idx]));
        filters.append(menu)
    }
    filters.append(&count);
    p.append(&filters);
    let area = Panel::new(Vertical, 8);
    p.append(&area);
    let saved = library::read(FILE);
    let mut saved_order = std::collections::HashMap::new();
    for (i, k) in saved.iter().enumerate() {
        saved_order.insert(normalized(k), i);
    }
    let draw = std::rc::Rc::new(move || {
        let [source, state, sort] = FILTERS.with(|f| f.get());
        let name = ["", "GitHub", "Flatpak", "Arch", "AUR", "AppImage"][source as usize];
        let mut rows: Vec<_> = resolved
            .iter()
            .copied()
            .filter(|a| {
                (source == 0 || a.sources().contains(&name))
                    && (state == 0 || a.installed() == (state == 1))
            })
            .collect();
        rows.sort_by_cached_key(|a| a.name.to_lowercase());
        if sort == 1 {
            rows.reverse()
        } else if sort == 2 {
            rows.sort_by_key(|a| {
                std::cmp::Reverse(
                    saved_order
                        .get(&normalized(&library::key(*a)))
                        .copied()
                        .unwrap_or_default(),
                )
            })
        }
        while let Some(c) = area.first_child() {
            area.remove(&c)
        }
        count.set_text(&format!("{} / {}", rows.len(), resolved.len()));
        if rows.is_empty() {
            area.append(&label("В каталоге нет совпадений", "hint"));
            return;
        }
        let g = grid();
        for app in rows {
            g.insert(&card(app), -1)
        }
        area.append(&g)
    });
    draw();
    for (idx, menu) in options.iter().enumerate() {
        let callback = draw.clone();
        menu.connect_selected_notify(move |menu| {
            let i = menu.selected();
            if i >= [6, 3, 3][idx] {
                return;
            }
            FILTERS.with(|f| {
                let mut v = f.get();
                v[idx] = i;
                f.set(v)
            });
            callback()
        });
    }
}
thread_local! {static FILTERS:std::cell::Cell<[u32;3]>=const{std::cell::Cell::new([0;3])};}
#[test]
fn links() {
    assert_eq!(
        repo_key("https://github.com/canek565/Orbit.git/").as_deref(),
        Some("git:canek565/Orbit")
    );
    assert!(same("git:Org/App", "git:org/app"));
    assert!(!same("flat:Org.App", "flat:org.app"));
    for invalid in [
        "../x",
        "https://evil.test/owner/app",
        "user/../app",
        "user/app?x=1",
        "file:///tmp/test",
        "org/--x/a",
    ] {
        assert!(repo_key(invalid).is_none())
    }
    assert!(!catalog()
        .iter()
        .any(|a| a.repo.eq_ignore_ascii_case("canek565/izupro")));
}
