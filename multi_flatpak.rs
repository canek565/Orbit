use super::*;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Item {
    name: String,
    reference: String,
    scope: &'static str,
    installed: bool,
    size: Option<u64>,
}
impl Item {
    fn caption(&self) -> String {
        format!(
            "{}  ·  {}  ·  {}{}",
            self.name,
            self.reference,
            tr(if self.scope == "--user" {
                "Для меня"
            } else {
                "Для всех пользователей"
            }),
            self.size
                .map(|n| format!(" · {}", disk_plan::amount(n)))
                .unwrap_or_default()
        )
    }
    fn command(&self, op: &str) -> Option<Vec<String>> {
        if !matches!(self.scope, "--user" | "--system") {
            return None;
        }
        let mut args = vec!["flatpak", op, self.scope, "--app"];
        match (self.installed, op) {
            (false, "install") if valid(&self.reference) => args.push("flathub"),
            (true, "uninstall" | "update") if parse_ref(&self.reference).is_some() => (),
            _ => return None,
        }
        args.push(&self.reference);
        Some(args.into_iter().map(String::from).collect())
    }
}
fn parse_ref(s: &str) -> Option<&str> {
    let mut fields = s.split('/');
    let id = fields.next()?;
    (valid(id)
        && id.contains('.')
        && valid(fields.next()?)
        && valid(fields.next()?)
        && fields.next().is_none())
    .then_some(id)
}
fn inventory() -> Result<Vec<Item>, String> {
    let mut items = Vec::new();
    for scope in ["--user", "--system"] {
        let data = maintenance::read(
            "flatpak",
            &["list", scope, "--app", "--columns=ref,size,name"],
        )?;
        for line in data.lines() {
            let mut columns = line.splitn(3, '\t');
            let (Some(reference), Some(size), Some(name)) =
                (columns.next(), columns.next(), columns.next())
            else {
                continue;
            };
            let reference = reference.strip_prefix("app/").unwrap_or(reference);
            if parse_ref(reference).is_some() {
                items.push(Item {
                    name: name.into(),
                    reference: reference.into(),
                    scope,
                    installed: true,
                    size: discover::bytes(size),
                })
            }
        }
    }
    Ok(items)
}
fn choices(
    apps: &[App],
    installed: Vec<Item>,
    scope: Option<&'static str>,
) -> (Vec<Item>, Vec<Item>) {
    let mut by_id = BTreeMap::<String, Vec<Item>>::new();
    for item in installed {
        if let Some(id) = parse_ref(&item.reference) {
            by_id.entry(id.into()).or_default().push(item)
        }
    }
    let (mut available, mut local) = (vec![], vec![]);
    let mut seen = BTreeSet::new();
    for a in apps {
        let id = profiles::flat_id(*a);
        if !valid(id) || !id.contains('.') || !seen.insert(id) {
            continue;
        }
        if let Some(mut rows) = by_id.remove(id) {
            local.append(&mut rows)
        } else if let Some(scope) = scope.filter(|_| !a.flat.is_empty()) {
            available.push(Item {
                name: a.name.into(),
                reference: id.into(),
                scope,
                installed: false,
                size: None,
            })
        }
    }
    (available, local)
}
fn clear(p: &Panel) {
    while let Some(c) = p.first_child() {
        p.remove(&c)
    }
}
type Finish = Rc<dyn Fn()>;
pub fn show(
    parent: &Panel,
    apps: Vec<App>,
    only_local: bool,
    count: Label,
    finish: impl Fn() + 'static,
) {
    if std::path::Path::new("/.flatpak-info").exists() {
        parent.append(&label(
            "Для управления пакетами нужна нативная версия Orbit.",
            "hint",
        ));
        return;
    }
    if !exists("flatpak") {
        if !flatpak_setup::offer(parent) {
            parent.append(&label("Flatpak недоступен", "hint"))
        }
        return;
    }
    let area = Panel::new(Vertical, 8);
    parent.append(&area);
    area.append(&label("Проверка…", "hint"));
    let weak = area.downgrade();
    task(
        move || {
            inventory()
                .map(|installed| choices(&apps, installed, flatpak_setup::scope().ok().flatten()))
        },
        move |res| {
            let Some(area) = weak.upgrade() else { return };
            clear(&area);
            let (available, local) = match res {
                Ok(v) => v,
                Err(e) => {
                    let msg = label(&e, "hint");
                    msg.set_wrap(true);
                    area.append(&msg);
                    return;
                }
            };
            if !only_local
                && available.is_empty()
                && flatpak_setup::scope().ok().flatten().is_none()
            {
                flatpak_setup::offer(&area);
            }
            let modes = Panel::new(Horizontal, 8);
            area.append(&modes);
            modes.append(&label("Flatpak", "strong"));
            let body = Panel::new(Vertical, 8);
            area.append(&body);
            let finish: Finish = Rc::new(finish);
            if only_local {
                count.set_text(&format!("Flatpak · {}", local.len()));
                if local.is_empty() {
                    body.append(&label("В каталоге нет совпадений", "hint"))
                } else {
                    build(&body, Rc::new(local), finish)
                }
                return;
            }
            let start_local = available.is_empty();
            for (installed, entries) in [(false, available), (true, local)] {
                let mode = gtk::ToggleButton::with_label(&format!(
                    "{} · {}",
                    tr(if installed {
                        "Установлено"
                    } else {
                        "Доступно"
                    }),
                    entries.len()
                ));
                if let Some(first) = modes
                    .last_child()
                    .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
                {
                    mode.set_group(Some(&first))
                }
                modes.append(&mode);
                let body = body.clone();
                let count = count.clone();
                let finish = finish.clone();
                let entries = Rc::new(entries);
                mode.connect_toggled(move |b| {
                    if !b.is_active() {
                        return;
                    }
                    clear(&body);
                    count.set_text(&format!("Flatpak · {}", entries.len()));
                    if entries.is_empty() {
                        body.append(&label("В каталоге нет совпадений", "hint"));
                        return;
                    }
                    build(&body, entries.clone(), finish.clone());
                });
                if installed == start_local {
                    mode.set_active(true)
                }
            }
        },
    );
}
fn build(p: &Panel, entries: Rc<Vec<Item>>, finish: Finish) {
    let toolbar = Panel::new(Horizontal, 8);
    p.append(&toolbar);
    let selected = Rc::new(RefCell::new(BTreeSet::<usize>::new()));
    let checks = Rc::new(RefCell::new(Vec::<glib::WeakRef<gtk::CheckButton>>::new()));
    let preview = Panel::new(Vertical, 6);
    p.append(&preview);
    let count = label(&format!("{} · 0", tr("Выбрано")), "strong");
    toolbar.append(&count);
    let ops: &[(&str, &str)] = if entries[0].installed {
        &[("Обновить", "update"), ("Удалить", "uninstall")]
    } else {
        &[("Установить", "install")]
    };
    let mut actions = Vec::new();
    for &(text, op) in ops {
        let preview = preview.clone();
        let entries = entries.clone();
        let selected = selected.clone();
        let finish = finish.clone();
        let b = button(text, move || {
            clear(&preview);
            let rows = selected
                .borrow()
                .iter()
                .map(|i| entries[*i].clone())
                .collect::<Vec<_>>();
            if rows.is_empty() {
                return;
            }
            if rows[0].installed {
                if let Some(total) = rows
                    .iter()
                    .try_fold(0u64, |sum, item| sum.checked_add(item.size?))
                {
                    preview.append(&label(
                        &format!(
                            "{} ≈ {}",
                            tr("Размер выбранных приложений"),
                            disk_plan::amount(total)
                        ),
                        "strong",
                    ));
                }
            }
            let note = label(
                &format!(
                    "{} · {}\n{}",
                    tr(text),
                    rows.len(),
                    rows.iter()
                        .map(Item::caption)
                        .collect::<Vec<_>>()
                        .join("\n")
                ),
                "normal",
            );
            note.set_wrap(true);
            note.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            let sc = gtk::ScrolledWindow::builder()
                .child(&note)
                .propagate_natural_height(true)
                .max_content_height(130)
                .hscrollbar_policy(gtk::PolicyType::Never)
                .build();
            preview.append(&sc);
            if op == "install" {
                disk_plan::show(
                    &preview,
                    rows[0].scope,
                    rows.iter().map(|r| r.reference.clone()).collect(),
                );
            }
            if op == "uninstall" {
                let warning = label(
                    "Удаляются только отмеченные приложения. Данные приложений сохраняются.",
                    "hint",
                );
                warning.set_wrap(true);
                preview.append(&warning);
            }
            let buttons = Panel::new(Horizontal, 8);
            let target = preview.downgrade();
            let done = finish.clone();
            let confirm = Button::with_label(tr("Подтвердить"));
            confirm.add_css_class(if op == "uninstall" {
                "destructive-action"
            } else {
                "primary"
            });
            confirm.connect_clicked(move |b| {
                if jobs::busy() {
                    b.set_label(tr("Очередь занята · повторить"));
                    return;
                }
                let Some(cmds) = rows
                    .iter()
                    .map(|r| r.command(op))
                    .collect::<Option<Vec<_>>>()
                else {
                    b.set_label("Некорректный пакет");
                    return;
                };
                let done = done.clone();
                let weak = target.clone();
                b.set_sensitive(false);
                if let Some(parent) = weak
                    .upgrade()
                    .and_then(|p| p.parent())
                    .and_then(|p| p.parent())
                {
                    parent.set_sensitive(false);
                }
                jobs::package_group(cmds, tr(text), move || {
                    if weak.upgrade().is_some_and(|p| p.root().is_some()) {
                        done()
                    }
                });
            });
            buttons.append(&confirm);
            let weak = preview.downgrade();
            buttons.append(&button("Отмена", move || {
                if let Some(p) = weak.upgrade() {
                    clear(&p)
                }
            }));
            preview.append(&buttons)
        });
        b.set_sensitive(false);
        b.add_css_class(if op == "uninstall" {
            "destructive-action"
        } else {
            "primary"
        });
        toolbar.append(&b);
        actions.push(b);
    }
    if entries[0].installed && entries.iter().any(|r| r.scope == "--user") {
        let controls = checks.clone();
        let local = entries.clone();
        let mine = button("Только мои", move || {
            for (i, w) in controls.borrow().iter().enumerate() {
                if let Some(check) = w.upgrade() {
                    check.set_active(local[i].scope == "--user")
                }
            }
        });
        toolbar.append(&mine);
    }
    let reset = checks.clone();
    toolbar.append(&button("Сбросить", move || {
        for weak in reset.borrow().iter() {
            if let Some(b) = weak.upgrade() {
                b.set_active(false)
            }
        }
    }));
    let list = Panel::new(Vertical, 4);
    let sc = gtk::ScrolledWindow::builder()
        .child(&list)
        .min_content_height(250)
        .max_content_height(420)
        .propagate_natural_height(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    p.append(&sc);
    let all_local = entries[0].installed;
    let more = Button::new();
    let weak = list.downgrade();
    let offset = std::cell::Cell::new(0);
    more.connect_clicked(move |b| {
        let Some(list) = weak.upgrade() else { return };
        let end = if all_local {
            entries.len()
        } else {
            (offset.get() + 40).min(entries.len())
        };
        for i in offset.get()..end {
            let cb = gtk::CheckButton::with_label(&entries[i].caption());
            if let Some(title) = cb.last_child().and_then(|w| w.downcast::<Label>().ok()) {
                title.set_wrap(true);
                title.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            }
            cb.add_css_class("card");
            checks.borrow_mut().push(cb.downgrade());
            let selected = selected.clone();
            let preview = preview.clone();
            let actions = actions.clone();
            let count = count.clone();
            cb.connect_toggled(move |cb| {
                clear(&preview);
                let mut set = selected.borrow_mut();
                if cb.is_active() {
                    set.insert(i);
                } else {
                    set.remove(&i);
                }
                count.set_text(&format!("{} · {}", tr("Выбрано"), set.len()));
                for action in &actions {
                    action.set_sensitive(!set.is_empty())
                }
            });
            list.append(&cb);
            offset.set(i + 1);
        }
        b.set_sensitive(offset.get() < entries.len())
    });
    autoload(&list, more)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(scope: &'static str) -> Item {
        Item {
            name: "Test".into(),
            reference: "org.example.Test/x86_64/stable".into(),
            scope,
            installed: true,
            size: Some(10_000_000),
        }
    }
    #[test]
    fn scoped_operations() {
        let first = App {
            name: "Test",
            flat: "org.example.Test",
            ..App::default()
        };
        let other = App {
            name: "Test",
            flat: "org.example.Other",
            ..App::default()
        };
        let (available, local) = choices(
            &[first, other, first],
            vec![item("--user"), item("--system")],
            Some("--user"),
        );
        assert_eq!(available.len(), 1);
        assert_eq!(local.len(), 2);
        assert!(available[0].command("uninstall").is_none());
        assert_eq!(
            available[0].command("install").unwrap(),
            [
                "flatpak",
                "install",
                "--user",
                "--app",
                "flathub",
                "org.example.Other"
            ]
        );
        for row in local {
            assert_eq!(
                row.command("uninstall").unwrap(),
                [
                    "flatpak",
                    "uninstall",
                    row.scope,
                    "--app",
                    "org.example.Test/x86_64/stable"
                ]
            );
            assert_eq!(row.command("update").unwrap()[2], row.scope);
            assert!(row.command("install").is_none())
        }
        assert!(item("--user").command("remove").is_none());
        assert!(item("--unused").command("uninstall").is_none());
        for bad in [
            "--unused",
            "org.example.Test//stable",
            "org.example.Test/x86_64/--all",
            "foo/bar/baz/extra",
        ] {
            assert!(parse_ref(bad).is_none())
        }
    }
    #[test]
    #[ignore = "requires installed Flatpak applications"]
    fn installed() {
        let rows = inventory().unwrap();
        assert!(!rows.is_empty());
        let (_, shown) = choices(&inventory::list(), rows.clone(), None);
        assert_eq!(rows.len(), shown.len());
        println!(
            "{} user, {} system",
            shown.iter().filter(|r| r.scope == "--user").count(),
            shown.iter().filter(|r| r.scope == "--system").count()
        );
    }
    #[test]
    #[ignore = "requires GTK"]
    fn preview() {
        gtk::init().unwrap();
        let body = Panel::new(Vertical, 8);
        build(
            &body,
            Rc::new(vec![item("--user"), item("--system")]),
            Rc::new(|| {}),
        );
        let toolbar = body.first_child().unwrap();
        let preview = toolbar.next_sibling().unwrap();
        let list = preview
            .next_sibling()
            .unwrap()
            .downcast::<gtk::ScrolledWindow>()
            .unwrap()
            .child()
            .unwrap()
            .first_child()
            .unwrap();
        let first = list
            .first_child()
            .unwrap()
            .downcast::<gtk::CheckButton>()
            .unwrap();
        let second = first
            .next_sibling()
            .unwrap()
            .downcast::<gtk::CheckButton>()
            .unwrap();
        let reset = toolbar.last_child().unwrap().downcast::<Button>().unwrap();
        let mine = reset.prev_sibling().unwrap().downcast::<Button>().unwrap();
        let remove = mine.prev_sibling().unwrap().downcast::<Button>().unwrap();
        assert!(!remove.is_sensitive());
        first.set_active(true);
        second.set_active(true);
        assert!(remove.is_sensitive());
        remove.emit_clicked();
        let cancel = preview
            .last_child()
            .unwrap()
            .last_child()
            .unwrap()
            .downcast::<Button>()
            .unwrap();
        cancel.emit_clicked();
        assert!(preview.first_child().is_none());
        remove.emit_clicked();
        mine.emit_clicked();
        assert!(first.is_active());
        assert!(!second.is_active());
        assert!(preview.first_child().is_none());
        reset.emit_clicked();
        assert!(!remove.is_sensitive());
        assert!(!jobs::busy());
    }
}
