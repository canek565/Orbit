use super::*;
use std::{collections::BTreeMap, io, path::Path};
type Entries = BTreeMap<String, (String, u8, String)>;
fn path() -> PathBuf {
    glib::user_data_dir().join("orbit-store/my-reviews.json")
}
fn read(p: &Path) -> io::Result<Entries> {
    let data = match fs::read(p) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Entries::new()),
        Err(e) => return Err(e),
    };
    let records: Entries = serde_json::from_slice(&data)?;
    if records
        .values()
        .any(|(_, stars, _)| !(1..=5).contains(stars))
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(records)
}
fn save(p: &Path, id: &str, name: &str, stars: u8, text: &str) -> io::Result<()> {
    if stars > 5 || text.chars().count() > 1000 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut records = read(p)?;
    if stars == 0 {
        records.remove(id);
    } else {
        records.insert(id.into(), (name.into(), stars, text.trim().into()));
    }
    fs::create_dir_all(p.parent().unwrap())?;
    gio::File::for_path(p)
        .replace_contents(
            &serde_json::to_vec(&records)?,
            None,
            false,
            gio::FileCreateFlags::PRIVATE | gio::FileCreateFlags::REPLACE_DESTINATION,
            None::<&gio::Cancellable>,
        )
        .map_err(io::Error::other)?;
    Ok(())
}
fn key(a: App) -> String {
    if !a.flat.is_empty() {
        format!("flat:{}", a.flat)
    } else {
        library::key(a)
    }
}
pub fn sort(apps: &mut [App]) {
    if let Ok(records) = read(&path()) {
        apps.sort_by_cached_key(|a| std::cmp::Reverse(records.get(&key(*a)).map(|r| r.1)));
    }
}
fn heading(name: &str, n: u8) -> String {
    format!("{name}   {}", "★".repeat(n as usize))
}
fn editor(p: &Panel, id: String, name: String, score: u8, review: String, listed: bool) {
    let title = if listed {
        name.clone()
    } else {
        tr("Моя оценка").into()
    };
    let exp = gtk::Expander::new(Some(&heading(&title, score)));
    let body = Panel::new(Vertical, 7);
    let row = Panel::new(Horizontal, 4);
    let stars = std::rc::Rc::new(std::cell::Cell::new(score));
    let buttons: Vec<_> = (1..=5).map(|_| Button::new()).collect();
    let status = label("", "hint");
    status.set_wrap(true);
    let input = gtk::Entry::new();
    input.set_max_length(1000);
    input.set_placeholder_text(Some(tr("Личный отзыв")));
    input.set_text(&review);
    let render = {
        let buttons = buttons.iter().map(|b| b.downgrade()).collect::<Vec<_>>();
        move |n: u8| {
            for (i, b) in buttons.iter().enumerate() {
                if let Some(b) = b.upgrade() {
                    let active = i < n as usize;
                    b.set_label(if active { "★" } else { "☆" });
                    if active {
                        b.add_css_class("brand")
                    } else {
                        b.remove_css_class("brand")
                    }
                }
            }
        }
    };
    render(score);
    for (i, b) in buttons.iter().enumerate() {
        let n = (i + 1) as u8;
        b.set_tooltip_text(Some(&format!("{n} / 5")));
        let stars = stars.clone();
        let render = render.clone();
        let status = status.clone();
        b.connect_clicked(move |_| {
            stars.set(n);
            render(n);
            status.set_text("")
        });
        row.append(b)
    }
    let store = Button::with_label(tr("Сохранить"));
    store.add_css_class("primary");
    let delete = Button::with_label(tr("Удалить"));
    delete.set_visible(score > 0);
    row.append(&store);
    row.append(&delete);
    body.append(&row);
    body.append(&input);
    body.append(&label("Только на этом устройстве · 1–5 ★", "hint"));
    body.append(&status);
    exp.set_child(Some(&body));
    p.append(&exp);
    let weak = exp.downgrade();
    for (b, remove) in [(store, false), (delete.clone(), true)] {
        let weak = weak.clone();
        let input = input.clone();
        let stars = stars.clone();
        let render = render.clone();
        let status = status.clone();
        let del = delete.downgrade();
        let (id, name, title) = (id.clone(), name.clone(), title.clone());
        b.connect_clicked(move |_| {
            let Some(exp) = weak.upgrade() else { return };
            let n = if remove { 0 } else { stars.get() };
            if !remove && n == 0 {
                status.set_text(tr("Выберите оценку"));
                return;
            }
            match save(&path(), &id, &name, n, &input.text()) {
                Ok(()) => {
                    if remove {
                        stars.set(0);
                        render(0);
                        input.set_text("");
                    }
                    if let Some(del) = del.upgrade() {
                        del.set_visible(!remove)
                    }
                    exp.set_label(Some(&heading(&title, n)));
                    status.set_text(if remove {
                        tr("Удалено")
                    } else {
                        tr("Сохранено")
                    });
                    if listed && remove {
                        exp.set_visible(false)
                    }
                }
                Err(e) => status.set_text(&e.to_string()),
            }
        });
    }
}
pub fn detail(p: &Panel, a: App) {
    let id = key(a);
    match read(&path()) {
        Ok(mut map) => {
            let (_, score, text) = map.remove(&id).unwrap_or_default();
            editor(p, id, a.name.into(), score, text, false)
        }
        Err(e) => p.append(&label(&e.to_string(), "hint")),
    }
}
pub fn list(p: &Panel, q: &str) {
    let Ok(map) = read(&path()) else { return };
    if map.is_empty() {
        return;
    }
    let query = q.to_lowercase();
    let mut rows = map
        .into_iter()
        .filter(|(id, (name, _, text))| {
            format!("{name} {id} {text}")
                .to_lowercase()
                .contains(&query)
        })
        .collect::<Vec<_>>();
    if rows.is_empty() {
        return;
    }
    rows.sort_by_key(|(_, (_, score, _))| std::cmp::Reverse(*score));
    let exp = gtk::Expander::new(Some(tr("Мои оценки и отзывы")));
    let body = Panel::new(Vertical, 6);
    for (id, (name, n, text)) in rows {
        editor(&body, id, name, n, text, true)
    }
    exp.set_child(Some(&body));
    exp.set_expanded(!q.is_empty());
    p.append(&exp)
}
#[test]
fn roundtrip() {
    let root = std::env::temp_dir().join(format!("orbit-review-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let p = root.join("test.json");
    save(&p, "demo", "Пример", 5, " Хорошо ").unwrap();
    assert_eq!(read(&p).unwrap()["demo"].2, "Хорошо");
    assert!(save(&p, "demo", "Пример", 6, "").is_err());
    save(&p, "demo", "Пример", 3, "").unwrap();
    assert_eq!(read(&p).unwrap()["demo"].1, 3);
    save(&p, "demo", "Пример", 0, "").unwrap();
    assert!(read(&p).unwrap().is_empty());
    fs::write(&p, b"bad").unwrap();
    assert!(save(&p, "demo", "", 4, "").is_err());
    assert_eq!(fs::read(&p).unwrap(), b"bad");
    fs::remove_file(p).unwrap();
    fs::remove_dir(root).unwrap();
}
#[test]
#[ignore = "requires GTK and isolated XDG_DATA_HOME"]
fn edit() {
    gtk::init().unwrap();
    assert_eq!(
        glib::user_data_dir(),
        std::path::PathBuf::from(std::env::var_os("ORBIT_TEST_DATA").unwrap())
    );
    let a = App {
        name: "Demo",
        flat: "org.demo.Demo",
        ..App::default()
    };
    let p = Panel::new(Vertical, 0);
    detail(&p, a);
    let exp = p
        .first_child()
        .unwrap()
        .downcast::<gtk::Expander>()
        .unwrap();
    let body = exp.child().unwrap();
    let row = body.first_child().unwrap();
    let input = row
        .next_sibling()
        .unwrap()
        .downcast::<gtk::Entry>()
        .unwrap();
    input.set_text("Моя проверка");
    let mut buttons = Vec::new();
    let mut child = row.first_child();
    while let Some(c) = child {
        child = c.next_sibling();
        buttons.push(c.downcast::<Button>().unwrap())
    }
    buttons[3].emit_clicked();
    buttons[5].emit_clicked();
    assert_eq!(read(&path()).unwrap()[&key(a)].1, 4);
    let mut apps = [
        App {
            name: "Other",
            ..App::default()
        },
        a,
    ];
    sort(&mut apps);
    assert_eq!(apps[0].name, "Demo");
    let matches = Panel::new(Vertical, 0);
    list(&matches, "проверка");
    assert!(matches.first_child().is_some());
    buttons[6].emit_clicked();
    assert!(read(&path()).unwrap().is_empty());
}
