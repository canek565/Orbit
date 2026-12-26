use super::*;
use std::{collections::HashMap, rc::Rc};

fn key(a: App) -> String {
    a.name
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub fn group(apps: Vec<App>) -> Vec<Vec<App>> {
    let mut groups: Vec<Vec<App>> = Vec::new();
    let mut indices = HashMap::new();
    for app in apps {
        let i = *indices.entry(key(app)).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[i].push(app);
    }
    groups
}
fn caption(a: App) -> String {
    let mut values = Vec::new();
    for (kind, id) in [
        ("Flatpak", a.flat),
        ("Arch", a.arch),
        ("AUR", a.aur),
        ("GitHub", a.repo),
        ("AppImage", a.local_image),
    ] {
        if !id.is_empty() {
            values.push(format!("{kind} · {id}"))
        }
    }
    if values.is_empty() {
        values.push(
            if a.desktop.is_empty() {
                a.desc
            } else {
                a.desktop
            }
            .into(),
        )
    }
    values.join("   /   ")
}
pub fn picker(panel: &Panel, stack: &gtk::Stack, variants: Rc<Vec<App>>, index: usize) {
    if variants.len() < 2 {
        return;
    }
    let row = Panel::new(Horizontal, 8);
    row.append(&label("Варианты", "strong"));
    let items = variants.iter().map(|a| caption(*a)).collect::<Vec<_>>();
    let choices =
        gtk::DropDown::from_strings(&items.iter().map(String::as_str).collect::<Vec<_>>());
    choices.set_hexpand(true);
    choices.set_selected(index as u32);
    choices.set_enable_search(true);
    let weak = stack.downgrade();
    choices.connect_selected_notify(move |menu| {
        let i = menu.selected() as usize;
        if i == index || i >= variants.len() {
            return;
        }
        let Some(stack) = weak.upgrade() else { return };
        let variants = variants.clone();
        let weak = menu.downgrade();
        glib::idle_add_local_once(move || {
            if weak
                .upgrade()
                .is_some_and(|m| m.is_ancestor(&stack) && m.selected() == i as u32)
            {
                if let Some(old) = stack.child_by_name("detail") {
                    stack.remove(&old)
                }
                detail_variant(variants, i, &stack);
            }
        });
    });
    row.append(&choices);
    panel.append(&row);
}
#[test]
fn duplicates() {
    let flat = App {
        name: "Hatari",
        flat: "org.example.Hatari",
        ..App::default()
    };
    let other = App {
        name: " HATARI ",
        repo: "test/hatari",
        ..App::default()
    };
    let different = App {
        name: "Hatari Beta",
        ..App::default()
    };
    let out = group(vec![flat, different, other]);
    assert_eq!(out.len(), 2);
    assert_eq!(out[0][1].repo, other.repo);
    assert_eq!(out[1][0].name, different.name);
}
#[test]
#[ignore = "requires GTK"]
fn switch_source() {
    gtk::init().unwrap();
    let stack = gtk::Stack::new();
    let body = Panel::new(Vertical, 0);
    stack.add_named(&body, Some("detail"));
    let items = Rc::new(vec![
        App {
            name: "Fixture",
            desc: "One",
            ..App::default()
        },
        App {
            name: "Fixture",
            desc: "Two",
            ..App::default()
        },
    ]);
    picker(&body, &stack, items, 0);
    let menu = body
        .first_child()
        .unwrap()
        .last_child()
        .unwrap()
        .downcast::<gtk::DropDown>()
        .unwrap();
    menu.set_selected(1);
    let ctx = glib::MainContext::default();
    for _ in 0..30 {
        ctx.iteration(false);
        if stack.child_by_name("detail").unwrap() != body {
            break;
        }
    }
    assert!(stack
        .child_by_name("detail")
        .unwrap()
        .is::<gtk::ScrolledWindow>());
}
