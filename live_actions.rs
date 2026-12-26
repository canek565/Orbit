use super::*;

type Refresh = (glib::WeakRef<Panel>, Box<dyn Fn(&Panel)>);
thread_local! {
    static SECTIONS:std::cell::RefCell<Vec<Refresh>>=const{std::cell::RefCell::new(Vec::new())};
}

// Replace only the action group. Weak references held by older asynchronous
// lookups then expire without affecting the gallery, focus or scroll position.
pub fn bind(parent: &Panel, build: impl Fn(&Panel) + 'static) {
    let slot = Panel::new(Vertical, 0);
    parent.append(&slot);
    let weak = slot.downgrade();
    let render = move |slot: &Panel| {
        if let Some(child) = slot.first_child() {
            slot.remove(&child)
        }
        let group = Panel::new(Vertical, 8);
        slot.append(&group);
        build(&group);
    };
    render(&slot);
    SECTIONS.with_borrow_mut(|sections| {
        sections.retain(|(weak, _)| weak.upgrade().is_some());
        sections.push((weak, Box::new(render)));
    });
}
pub fn refresh() {
    inventory::reset();
    SECTIONS.with_borrow_mut(|sections| {
        sections.retain(|(weak, render)| {
            if let Some(slot) = weak.upgrade() {
                render(&slot);
                true
            } else {
                false
            }
        })
    });
}

#[test]
#[ignore = "requires isolated XDG_DATA_HOME and GTK"]
fn flatpak_actions() {
    gtk::init().unwrap();
    let root = glib::user_data_dir();
    assert_eq!(
        root,
        std::path::PathBuf::from(std::env::var_os("ORBIT_TEST_DATA").unwrap())
    );
    let a = App {
        name: "OrbitFixture",
        flat: "org.example.OrbitFixture",
        ..App::default()
    };
    let marker = root.join("flatpak/app").join(a.flat).join("current");
    let panel = Panel::new(Vertical, 0);
    bind(&panel, move |p| profiles::remove_controls(p, a));
    fn buttons(w: gtk::Widget, out: &mut Vec<String>) {
        if let Some(b) = w.downcast_ref::<Button>() {
            out.push(b.label().unwrap_or_default().into())
        }
        let mut child = w.first_child();
        while let Some(c) = child {
            child = c.next_sibling();
            buttons(c, out)
        }
    }
    let labels = || {
        let mut out = Vec::new();
        buttons(panel.clone().upcast(), &mut out);
        out
    };
    assert!(labels().is_empty());
    fs::create_dir_all(&marker).unwrap();
    refresh();
    refresh();
    for text in ["Запустить", "Удалить", "Обновить"] {
        assert_eq!(
            labels().iter().filter(|s| s.as_str() == tr(text)).count(),
            1
        )
    }
    fs::remove_dir(&marker).unwrap();
    refresh();
    assert!(labels().is_empty());
    drop(panel);
    refresh();
    assert!(SECTIONS.with_borrow(|s| s.is_empty()));
}
