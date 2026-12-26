use super::*;
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};
type Items = BTreeMap<String, String>;
#[derive(Clone, Copy, PartialEq)]
enum Action {
    Install,
    Refresh,
    Remove,
}
impl Action {
    fn title(self) -> &'static str {
        match self {
            Self::Install => "Установить",
            Self::Refresh => "Обновить",
            Self::Remove => "Удалить",
        }
    }
    fn plan(self, items: &Items, mut setup: Vec<Vec<String>>) -> Option<Vec<Vec<String>>> {
        if items.is_empty() || self != Self::Install && !setup.is_empty() {
            return None;
        }
        for (id, mode) in items {
            if !snaps::valid_id(id) {
                return None;
            }
            setup.push(match self {
                Self::Install => snaps::install_command(id, mode)?,
                Self::Refresh | Self::Remove => [
                    "sudo",
                    "snap",
                    if self == Self::Refresh {
                        "refresh"
                    } else {
                        "remove"
                    },
                    id,
                ]
                .map(String::from)
                .to_vec(),
            })
        }
        Some(setup)
    }
}
#[derive(Clone, Default)]
pub struct Group {
    items: Rc<RefCell<Items>>,
    checks: Rc<RefCell<Vec<glib::WeakRef<gtk::CheckButton>>>>,
    preview: glib::WeakRef<Panel>,
    bar: glib::WeakRef<Panel>,
    count: glib::WeakRef<Label>,
}
fn clear(p: &Panel) {
    while let Some(c) = p.first_child() {
        p.remove(&c)
    }
}
impl Group {
    pub fn mount(parent: &Panel, installed: bool) -> Self {
        let bar = Panel::new(Horizontal, 8);
        let preview = Panel::new(Vertical, 6);
        let count = label("", "strong");
        count.set_hexpand(true);
        bar.append(&count);
        let group = Self {
            preview: preview.downgrade(),
            bar: bar.downgrade(),
            count: count.downgrade(),
            ..Default::default()
        };
        let g = group.clone();
        bar.append(&button("Сбросить", move || g.reset()));
        for &op in if installed {
            &[Action::Refresh, Action::Remove][..]
        } else {
            &[Action::Install][..]
        } {
            let g = group.clone();
            bar.append(&button(op.title(), move || g.review(op)))
        }
        bar.set_visible(false);
        parent.append(&bar);
        parent.append(&preview);
        group
    }
    pub fn check(&self, id: &str, mode: &str) -> gtk::CheckButton {
        let check = gtk::CheckButton::new();
        check.set_tooltip_text(Some(&format!("{} · {id}", tr("Выбрать"))));
        let g = self.clone();
        let id = id.to_owned();
        let mode = mode.to_owned();
        check.connect_toggled(move |c| {
            if c.is_active() {
                g.items.borrow_mut().insert(id.clone(), mode.clone());
            } else {
                g.items.borrow_mut().remove(&id);
            }
            if let Some(panel) = g.preview.upgrade() {
                clear(&panel)
            }
            let n = g.items.borrow().len();
            if let Some(bar) = g.bar.upgrade() {
                bar.set_visible(n > 0)
            }
            if let Some(count) = g.count.upgrade() {
                count.set_text(&format!("{} · {n}", tr("Выбрано")))
            }
        });
        check.connect_visible_notify(|c| {
            if !c.is_visible() {
                c.set_active(false)
            }
        });
        self.checks.borrow_mut().push(check.downgrade());
        check
    }
    fn reset(&self) {
        for c in self.checks.borrow().iter().filter_map(|w| w.upgrade()) {
            c.set_active(false)
        }
    }
    fn review(&self, op: Action) {
        let Some(p) = self.preview.upgrade() else {
            return;
        };
        clear(&p);
        let items = self.items.borrow().clone();
        let steps = if op == Action::Install {
            match snaps::setup() {
                Ok(v) => v,
                Err(e) => {
                    p.append(&label(e, "hint"));
                    return;
                }
            }
        } else {
            vec![]
        };
        let setup = !steps.is_empty();
        let Some(cmds) = op.plan(&items, steps) else {
            return;
        };
        let titles = items
            .iter()
            .map(|(id, mode)| {
                if mode == "classic" {
                    format!("{id} (Classic)")
                } else {
                    id.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        let message = |text: &str| {
            let l = label(text, "hint");
            l.set_wrap(true);
            l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            p.append(&l)
        };
        message(&format!("{} · Snap · {titles}", tr(op.title())));
        if setup {
            message("Перед установкой Orbit настроит snapd.")
        }
        if op == Action::Remove {
            message("Будут удалены все ревизии выбранных Snap.")
        }
        if items.values().any(|m| m == "classic") {
            message(snaps::CLASSIC_NOTICE)
        }
        let buttons = Panel::new(Horizontal, 8);
        let g = self.clone();
        let err = label("Дождитесь завершения текущей операции", "hint");
        err.set_visible(false);
        p.append(&err);
        buttons.append(&button("Подтвердить", move || {
            if jobs::busy() {
                err.set_visible(true);
                return;
            }
            if *g.items.borrow() != items {
                return;
            }
            g.reset();
            jobs::package_group(cmds.clone(), tr(op.title()), || {})
        }));
        let weak = p.downgrade();
        buttons.append(&button("Отмена", move || {
            if let Some(p) = weak.upgrade() {
                clear(&p)
            }
        }));
        p.append(&buttons)
    }
}
#[test]
fn grouped_install() {
    let mut items = Items::from([
        ("code".into(), "classic".into()),
        ("gimp".into(), "strict".into()),
    ]);
    let plan = Action::Install
        .plan(&items, vec![vec!["setup".into()]])
        .unwrap();
    assert_eq!(plan.len(), 3);
    assert_eq!(plan[0], ["setup"]);
    assert_eq!(plan[1], ["sudo", "snap", "install", "--classic", "code"]);
    assert_eq!(plan[2], ["sudo", "snap", "install", "gimp"]);
    items.insert("foo".into(), "devmode".into());
    assert!(Action::Install.plan(&items, vec![]).is_none())
}
#[test]
fn installed_actions() {
    let items = Items::from([("gimp".into(), "".into()), ("code".into(), "".into())]);
    for (op, verb) in [(Action::Refresh, "refresh"), (Action::Remove, "remove")] {
        let cmds = op.plan(&items, vec![]).unwrap();
        assert_eq!(cmds.len(), 2);
        assert_eq!(cmds[0], ["sudo", "snap", verb, "code"]);
        assert_eq!(cmds[1], ["sudo", "snap", verb, "gimp"]);
        assert!(op.plan(&Items::new(), vec![]).is_none());
        assert!(op
            .plan(&Items::from([("--all".into(), "".into())]), vec![])
            .is_none())
    }
}
