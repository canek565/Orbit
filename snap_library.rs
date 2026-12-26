use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
struct Versions {
    active: Option<String>,
    saved: Vec<(u32, String)>,
}
fn parse(text: &str) -> BTreeMap<String, Versions> {
    let mut out = BTreeMap::<String, Versions>::new();
    for line in text.lines() {
        let fields = line.split_whitespace().collect::<Vec<_>>();
        let [id, version, revision, channel, .., notes] = fields.as_slice() else {
            continue;
        };
        if !snaps::valid_id(id)
            || notes.split(',').any(|s| {
                matches!(
                    s,
                    "base" | "snapd" | "kernel" | "gadget" | "core" | "broken"
                )
            })
        {
            continue;
        }
        let Ok(rev) = revision.parse::<u32>() else {
            continue;
        };
        if rev == 0 {
            continue;
        }
        let pkg = out.entry(id.to_string()).or_default();
        if notes.split(',').any(|n| n == "disabled") {
            pkg.saved.push((rev, format!("{version} · r{rev}")));
        } else {
            pkg.active = Some(format!("{version} · r{rev} · {channel}"));
        }
    }
    out.retain(|_, pkg| pkg.active.is_some());
    out
}
fn desktop_apps() -> BTreeMap<String, gio::DesktopAppInfo> {
    let mut launchers = BTreeMap::new();
    if let Ok(files) = std::fs::read_dir("/var/lib/snapd/desktop/applications") {
        for f in files.flatten() {
            let Some(app) = gio::DesktopAppInfo::from_filename(f.path()) else {
                continue;
            };
            if !app.should_show() {
                continue;
            }
            if let Some(id) = app
                .string("X-SnapInstanceName")
                .map(|s| s.to_string())
                .or_else(|| {
                    f.file_name()
                        .to_str()?
                        .split_once('_')
                        .map(|p| p.0.to_owned())
                })
            {
                launchers.entry(id).or_insert(app);
            }
        }
    }
    launchers
}
type Binding = (String, glib::WeakRef<Button>, String, glib::WeakRef<Panel>);
thread_local! {
    static INSTALLED:std::cell::RefCell<std::collections::BTreeSet<String>>=Default::default();
    static LAUNCHERS:std::cell::RefCell<BTreeMap<String,gio::DesktopAppInfo>>=Default::default();
    static BUTTONS:std::cell::RefCell<Vec<Binding>>=Default::default();
    static VIEW:std::cell::RefCell<Option<(glib::WeakRef<Panel>,String)>>=const{std::cell::RefCell::new(None)};
}
fn sync_button(b: &Button, id: &str, caption: &str, controls: &Panel) {
    let installed = INSTALLED.with_borrow(|set| set.contains(id));
    b.set_sensitive(!installed);
    b.set_visible(!installed);
    controls.set_visible(installed);
    while let Some(child) = controls.first_child() {
        controls.remove(&child)
    }
    if installed {
        let confirm = Panel::new(Vertical, 4);
        let actions = Panel::new(Horizontal, 5);
        if let Some(app) = LAUNCHERS.with_borrow(|map| map.get(id).cloned()) {
            let weak = confirm.downgrade();
            let launch = button("Запустить", move || {
                if let Err(e) = app.launch(&[], None::<&gio::AppLaunchContext>) {
                    if let Some(c) = weak.upgrade() {
                        c.set_visible(true);
                        c.append(&label(&e.to_string(), "hint"))
                    }
                }
            });
            launch.add_css_class("primary");
            actions.append(&launch);
        }
        actions.append(&action(id, "refresh", None, &confirm));
        actions.append(&action(id, "remove", None, &confirm));
        controls.append(&actions);
        controls.append(&confirm);
    }
    b.set_label(if installed {
        tr("Установлено")
    } else {
        caption
    });
}
pub fn track(id: &str, b: &Button, controls: &Panel) {
    let caption = b.label().unwrap_or_default().to_string();
    sync_button(b, id, &caption, controls);
    BUTTONS.with_borrow_mut(|all| {
        all.push((id.to_string(), b.downgrade(), caption, controls.downgrade()))
    });
}
fn sync_catalog(apps: &BTreeMap<String, Versions>) {
    INSTALLED.with_borrow_mut(|set| *set = apps.keys().cloned().collect());
    BUTTONS.with_borrow_mut(|all| {
        all.retain(|(id, weak, caption, holder)| {
            if let (Some(b), Some(c)) = (weak.upgrade(), holder.upgrade()) {
                sync_button(&b, id, caption, &c);
                true
            } else {
                false
            }
        })
    });
}
pub fn mount(p: &Panel, q: &str) {
    if std::path::Path::new("/.flatpak-info").exists() {
        return;
    }
    BUTTONS.with_borrow_mut(|all| all.clear());
    let holder = Panel::new(Vertical, 4);
    p.append(&holder);
    VIEW.with_borrow_mut(|v| *v = Some((holder.downgrade(), q.into())));
    refresh();
}
pub fn refresh() {
    let Some((weak, q)) = VIEW.with_borrow(Clone::clone) else {
        return;
    };
    let Some(holder) = weak.upgrade() else { return };
    if !exists("snap") {
        return;
    }
    let expanded = holder
        .first_child()
        .and_then(|w| w.downcast::<gtk::Expander>().ok())
        .is_some_and(|e| e.is_expanded());
    while let Some(c) = holder.first_child() {
        holder.remove(&c)
    }
    let exp = gtk::Expander::new(Some("Установленные Snap…"));
    holder.append(&exp);
    let weak = exp.downgrade();
    task(
        || maintenance::read("snap", &["list", "--all"]).map(|s| parse(&s)),
        move |result| {
            let Some(exp) = weak.upgrade() else { return };
            let list = Panel::new(Vertical, 6);
            exp.set_child(Some(&list));
            let mut apps = match result {
                Ok(m) => m,
                Err(e) => {
                    exp.set_label(Some("Не удалось проверить установленные Snap"));
                    let msg = label(&e, "hint");
                    msg.set_wrap(true);
                    list.append(&msg);
                    list.append(&button("Проверить снова", refresh));
                    return;
                }
            };
            let mut launchers = desktop_apps();
            LAUNCHERS.with_borrow_mut(|m| *m = launchers.clone());
            sync_catalog(&apps);
            apps.retain(|id, _| id.contains(&q));
            exp.set_label(Some(&format!(
                "{} · {}",
                tr("Установленные Snap"),
                apps.len()
            )));
            if apps.is_empty() {
                exp.set_visible(false);
                return;
            }
            exp.set_expanded(expanded || !q.is_empty());
            let group = snap_group::Group::mount(&list, true);
            for (id, pkg) in apps {
                card(&list, &id, pkg, launchers.remove(&id), &group)
            }
        },
    );
}
fn card(
    list: &Panel,
    id: &str,
    pkg: Versions,
    app: Option<gio::DesktopAppInfo>,
    group: &snap_group::Group,
) {
    let card = Panel::new(Vertical, 6);
    card.add_css_class("card");
    let row = Panel::new(Horizontal, 6);
    row.append(&group.check(id, ""));
    let title = label(id, "strong");
    title.set_hexpand(true);
    row.append(&title);
    let msg = label("", "hint");
    msg.set_wrap(true);
    msg.set_visible(false);
    if let Some(app) = app {
        let err = msg.clone();
        row.append(&button("Запустить", move || {
            if let Err(e) = app.launch(&[], None::<&gio::AppLaunchContext>) {
                err.set_text(&e.to_string());
                err.set_visible(true)
            }
        }));
    }
    let controls = Panel::new(Vertical, 6);
    let confirm = Panel::new(Vertical, 6);
    let update = action(id, "refresh", None, &confirm);
    row.append(&update);
    row.append(&action(id, "remove", None, &confirm));
    card.append(&row);
    let version = label(pkg.active.as_deref().unwrap_or_default(), "hint");
    version.set_ellipsize(gtk::pango::EllipsizeMode::End);
    card.append(&version);
    if !pkg.saved.is_empty() {
        let versions = gtk::Expander::new(Some(tr("Сохранённые версии")));
        for (rev, name) in pkg.saved {
            let line = Panel::new(Horizontal, 6);
            let l = label(&name, "hint");
            l.set_hexpand(true);
            line.append(&l);
            line.append(&action(id, "revert", Some((rev, name)), &confirm));
            controls.append(&line);
        }
        versions.set_child(Some(&controls));
        card.append(&versions);
    }
    card.append(&msg);
    card.append(&confirm);
    list.append(&card);
}
fn action(id: &str, op: &'static str, rev: Option<(u32, String)>, box_: &Panel) -> Button {
    let mut cmd = vec!["sudo".to_string(), "snap".into(), op.into(), id.into()];
    let (text, prompt) = match rev {
        Some((n, name)) => {
            cmd.push(format!("--revision={n}"));
            ("Откатить",format!("Вернуть {id} к {name}? Изменения данных текущей версии могут быть потеряны. Закройте программу перед откатом."))
        }
        None if op == "remove" => (
            "Удалить",
            format!("Удалить Snap-пакет {id} со всеми его ревизиями?"),
        ),
        None => ("Обновить", String::new()),
    };
    let weak = box_.downgrade();
    let b = button(text, move || {
        let Some(panel) = weak.upgrade() else { return };
        panel.set_visible(true);
        while let Some(c) = panel.first_child() {
            panel.remove(&c)
        }
        if jobs::busy() {
            panel.append(&label("Дождитесь завершения операции", "hint"));
            return;
        }
        if prompt.is_empty() {
            jobs::start(cmd.clone());
            return;
        }
        panel.set_visible(true);
        let note = label(&prompt, "hint");
        note.set_wrap(true);
        panel.append(&note);
        let line = Panel::new(Horizontal, 6);
        let target = weak.clone();
        let args = cmd.clone();
        line.append(&button("Подтвердить", move || {
            if let Some(panel) = target.upgrade() {
                if jobs::busy() {
                    return;
                }
                panel.set_visible(false);
                jobs::start(args.clone())
            }
        }));
        let target = weak.clone();
        line.append(&button("Отмена", move || {
            if let Some(p) = target.upgrade() {
                p.set_visible(false)
            }
        }));
        panel.append(&line)
    });
    b.set_sensitive(exists("pkexec"));
    b
}
#[test]
fn revisions() {
    let apps=parse("Name Version Rev Tracking Publisher Notes\ncode 1.0 40 latest/stable ms disabled,classic\ncode 1.1 42 latest/stable ms classic\ncode 1.0 39 latest/stable ms disabled\nfoo 2 1 latest/stable dev disabled\ncore22 1 200 latest/stable dev base\n--bad v 1 c dev -\nbad v x2 c dev -");
    assert_eq!(apps.len(), 1);
    assert_eq!(
        apps["code"].active.as_deref(),
        Some("1.1 · r42 · latest/stable")
    );
    assert_eq!(apps["code"].saved.len(), 2);
}

#[test]
#[ignore = "requires GTK display"]
fn install_state() {
    gtk::init().unwrap();
    let b = Button::with_label("Install");
    let controls = Panel::new(Vertical, 4);
    track("demo", &b, &controls);
    assert!(b.is_sensitive());
    sync_catalog(&parse("demo 1.2 100 latest/stable test -"));
    assert!(!b.is_sensitive());
    assert!(controls.first_child().is_some());
    sync_catalog(&parse(""));
    assert!(b.is_sensitive());
    assert_eq!(b.label().as_deref(), Some("Install"));
    assert!(controls.first_child().is_none());
    let panel = Panel::new(Vertical, 4);
    let rollback = action("demo", "revert", Some((17, "2.4 · r17".into())), &panel);
    rollback.emit_clicked();
    assert!(panel
        .first_child()
        .unwrap()
        .downcast::<Label>()
        .unwrap()
        .text()
        .contains("2.4 · r17"));
    panel
        .last_child()
        .unwrap()
        .last_child()
        .unwrap()
        .downcast::<Button>()
        .unwrap()
        .emit_clicked();
    assert!(!panel.is_visible());
    assert!(!jobs::busy());
}
#[test]
fn history() {
    let args = ["sudo", "snap", "revert", "demo", "--revision=17"].map(String::from);
    assert_eq!(library::summary(&args), "Откатить · Snap · demo · r17");
}
