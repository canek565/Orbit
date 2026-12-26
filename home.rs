use super::*;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
};
thread_local! {
static NAV:RefCell<HashMap<&'static str,glib::WeakRef<Button>>>=RefCell::new(HashMap::new());
static SLIDE:Cell<usize>=const{Cell::new(0)};
}
pub fn remember(name: &'static str, b: &Button) {
    NAV.with_borrow_mut(|m| m.insert(name, b.downgrade()));
}
pub fn go(name: &str) {
    if let Some(b) = NAV.with_borrow(|m| m.get(name).and_then(|w| w.upgrade())) {
        b.emit_clicked()
    }
}
fn features() -> Vec<App> {
    let mut items = projects::extra()
        .into_iter()
        .filter(|a| a.cat == "canek565")
        .collect::<Vec<_>>();
    for name in [
        "DriverRadar",
        "Krita",
        "Youtify",
        "OBS Studio",
        "Kate",
        "Blender",
    ] {
        if let Some(a) = extended().iter().find(|a| a.name == name) {
            items.push(*a)
        }
    }
    items
}
fn banner(panel: &Panel, apps: &[App]) {
    while let Some(w) = panel.first_child() {
        panel.remove(&w)
    }
    let current = SLIDE.get() % apps.len();
    let app = apps[current];
    let text = Panel::new(Vertical, 9);
    text.set_hexpand(true);
    text.append(&label(
        &format!(
            "ORBIT   /   {}     {:02}  ·  {:02}",
            tr("Выбор редакции").to_uppercase(),
            current + 1,
            apps.len()
        ),
        "strong",
    ));
    text.append(&label(app.name, "title"));
    let desc = label(app.desc, "normal");
    desc.set_wrap(true);
    desc.set_max_width_chars(45);
    text.append(&desc);
    let actions = Panel::new(Horizontal, 8);
    let open = Button::with_label(tr("Подробнее"));
    open.add_css_class("primary");
    open.connect_clicked(move |b| {
        if let Some(stack) = b
            .ancestor(gtk::Stack::static_type())
            .and_then(|w| w.downcast::<gtk::Stack>().ok())
        {
            detail(app, &stack)
        }
    });
    actions.append(&open);
    for (name, step) in [("‹", apps.len() - 1), ("›", 1)] {
        let weak = panel.downgrade();
        let slides = apps.to_vec();
        let b = button(name, move || {
            if let Some(p) = weak.upgrade() {
                SLIDE.set((current + step) % slides.len());
                banner(&p, &slides)
            }
        });
        b.set_width_request(40);
        actions.append(&b)
    }
    text.append(&actions);
    panel.append(&text);
    let icon = app.icon();
    if let Some(im) = icon.downcast_ref::<gtk::Image>() {
        im.set_pixel_size(94)
    }
    icon.set_margin_end(24);
    panel.append(&icon)
}
pub fn show(p: &Panel) {
    let hero = Panel::new(Horizontal, 16);
    hero.add_css_class("hero");
    let items = features();
    if !items.is_empty() {
        banner(&hero, &items);
        p.append(&hero)
    }
    let links = Panel::new(Horizontal, 10);
    links.set_homogeneous(true);
    for name in ["Обзор", "Установлено", "Избранное", "Обновления"]
    {
        let b = button("", move || go(name));
        let r = Panel::new(Horizontal, 8);
        r.set_halign(gtk::Align::Center);
        r.append(&nav_icon(name));
        r.append(&label(name, "strong"));
        b.set_child(Some(&r));
        links.append(&b)
    }
    p.append(&links);
    let mut popular: Vec<_> = extended()
        .iter()
        .copied()
        .filter(|a| popularity(a.flat).is_some())
        .collect();
    popular.sort_by_cached_key(|a| std::cmp::Reverse(popularity(a.flat)));
    discover::personal(p, &popular);
    if !popular.is_empty() {
        p.append(&label("Популярно на Flathub", "head"));
        let g = grid();
        for app in popular.into_iter().take(3) {
            g.insert(&card(app), -1)
        }
        p.append(&g)
    }
}
