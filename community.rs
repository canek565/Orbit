use super::*;
use std::{collections::HashSet, rc::Rc};

struct Review {
    stars: u64,
    date: i64,
    score: i64,
    author: String,
    title: String,
    text: String,
}
fn parse(v: &Value, id: &str) -> Option<Vec<Review>> {
    let mut seen = HashSet::new();
    Some(
        v.as_array()?
            .iter()
            .take(100)
            .filter_map(|r| {
                let field = |k: &str, n| {
                    r[k].as_str()
                        .unwrap_or("")
                        .trim()
                        .chars()
                        .filter(|c| !c.is_control() || *c == '\n')
                        .take(n)
                        .collect::<String>()
                };
                let text = field("description", 4000);
                let title = field("summary", 180);
                let rating = r["rating"].as_u64()?;
                if !r["app_id"]
                    .as_str()?
                    .trim_end_matches(".desktop")
                    .eq_ignore_ascii_case(id.trim_end_matches(".desktop"))
                    || !(1..=100).contains(&rating)
                    || (text.is_empty() && title.is_empty())
                    || !seen.insert(r["review_id"].as_u64()?)
                {
                    return None;
                }
                Some(Review {
                    stars: ((rating + 10) / 20).max(1),
                    date: r["date_created"].as_f64().unwrap_or_default() as i64,
                    score: r["score"].as_i64().unwrap_or_default(),
                    author: field("user_display", 60),
                    text,
                    title,
                })
            })
            .collect(),
    )
}
fn fetch(id: &str) -> Option<Vec<Review>> {
    let locale = glib::language_names()
        .first()
        .map(|l| l.split('.').next().unwrap_or("en_US").to_owned())
        .unwrap_or_else(|| "en_US".into());
    let body = serde_json::json!({"app_id":id,"locale":locale,"distro":"Linux","version":"unknown","limit":100,"user_hash":"0000000000000000000000000000000000000000"});
    let out = pipe(
        "curl",
        &[
            "-q",
            "-fsS",
            "--max-time",
            "15",
            "--max-filesize",
            "2097152",
            "-H",
            "Content-Type: application/json",
            "--data-binary",
            "@-",
            "https://odrs.gnome.org/1.0/reviews/api/fetch",
        ],
        body.to_string().as_bytes(),
    )?;
    if !out.status.success() {
        return None;
    }
    parse(&serde_json::from_slice(&out.stdout).ok()?, id)
}
fn select<'a>(rows: &'a [Review], query: &str, stars: u32, order: u32) -> Vec<&'a Review> {
    let q = query.trim().to_lowercase();
    let mut found: Vec<_> = rows
        .iter()
        .filter(|r| {
            (stars == 0 || r.stars == stars as u64)
                && (q.is_empty()
                    || [&r.title, &r.text, &r.author]
                        .iter()
                        .any(|v| v.to_lowercase().contains(&q)))
        })
        .collect();
    found.sort_by_key(|r| {
        std::cmp::Reverse(match order {
            1 => r.score,
            2 => r.stars as i64,
            3 => -(r.stars as i64),
            _ => r.date,
        })
    });
    found
}
fn display(p: &Panel, rows: Vec<Review>) {
    if rows.is_empty() {
        p.append(&label("Нет публичных отзывов", "hint"));
        return;
    }
    let tools = Panel::new(Horizontal, 6);
    let search = gtk::SearchEntry::new();
    search.set_hexpand(true);
    let stars = gtk::DropDown::from_strings(&[tr("Все"), "5 ★", "4 ★", "3 ★", "2 ★", "1 ★"]);
    let order = gtk::DropDown::from_strings(&[
        tr("Сначала новые"),
        tr("По полезности"),
        "★ 5 → 1",
        "★ 1 → 5",
    ]);
    tools.append(&search);
    tools.append(&stars);
    tools.append(&order);
    p.append(&tools);
    let output = Panel::new(Vertical, 8);
    p.append(&output);
    let (s, f, o) = (search.downgrade(), stars.downgrade(), order.downgrade());
    let render = Rc::new(move || {
        let (Some(s), Some(f), Some(o)) = (s.upgrade(), f.upgrade(), o.upgrade()) else {
            return;
        };
        while let Some(c) = output.first_child() {
            output.remove(&c)
        }
        let star = match f.selected() {
            0 => 0,
            x => 6 - x,
        };
        let found = select(&rows, &s.text(), star, o.selected());
        output.append(&label(
            &format!(
                "{}  ·  {} / {}",
                tr("Показано отзывов"),
                found.len(),
                rows.len()
            ),
            "hint",
        ));
        for r in found {
            let card = Panel::new(Vertical, 4);
            card.add_css_class("card");
            let date = (r.date > 0)
                .then(|| glib::DateTime::from_unix_local(r.date))
                .transpose()
                .ok()
                .flatten()
                .and_then(|d| d.format("%d.%m.%Y").ok())
                .unwrap_or_default();
            for (t, style) in [
                (
                    &format!("{}   {}   {}", "★".repeat(r.stars as usize), r.author, date),
                    "rating",
                ),
                (&r.title, "strong"),
                (&r.text, "hint"),
            ] {
                if t.is_empty() {
                    continue;
                }
                let l = label("", style);
                l.set_text(t);
                l.set_wrap(true);
                l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
                l.set_selectable(true);
                card.append(&l)
            }
            output.append(&card)
        }
    });
    render();
    for menu in [stars, order] {
        let update = render.clone();
        menu.connect_selected_notify(move |_| update());
    }
    search.connect_search_changed(move |_| render());
}
pub fn detail(p: &Panel, a: App) {
    let Some(id) = [a.flat, a.arch, a.exe].into_iter().find(|v| valid(v)) else {
        return;
    };
    let exp = gtk::Expander::builder()
        .label(format!("{}  ·  GNOME ODRS", tr("Публичные отзывы")))
        .build();
    let body = Panel::new(Vertical, 8);
    let b = Button::with_label(tr("Загрузить отзывы"));
    b.set_tooltip_text(Some(&format!("GNOME ODRS · {id} · ≤ 100")));
    let panel = Panel::new(Vertical, 6);
    let weak = panel.downgrade();
    b.connect_clicked(move |b| {
        let Some(p) = weak.upgrade() else { return };
        b.set_sensitive(false);
        while let Some(c) = p.first_child() {
            p.remove(&c)
        }
        let spinner = gtk::Spinner::new();
        spinner.start();
        p.append(&spinner);
        let btn = b.downgrade();
        let target = p.downgrade();
        task(
            move || fetch(id),
            move |result| {
                if let (Some(b), Some(p)) = (btn.upgrade(), target.upgrade()) {
                    b.set_sensitive(true);
                    b.set_label(tr("Проверить снова"));
                    while let Some(c) = p.first_child() {
                        p.remove(&c)
                    }
                    if let Some(rows) = result {
                        display(&p, rows)
                    } else {
                        p.append(&label("Не удалось загрузить отзывы", "hint"))
                    }
                }
            },
        )
    });
    body.append(&b);
    body.append(&panel);
    exp.set_child(Some(&body));
    p.append(&exp)
}
#[test]
fn filter_reviews() {
    let v = serde_json::json!([{"app_id":"Test.desktop","review_id":1,"rating":100,"description":"Отлично","date_created":2.0},{"app_id":"test","review_id":2,"rating":20,"summary":"Ошибка","score":12},{"app_id":"test","review_id":2,"rating":20,"summary":"duplicate"},{"app_id":"other","rating":90,"review_id":3,"summary":"wrong"}]);
    let r = parse(&v, "test").unwrap();
    assert_eq!(r.len(), 2);
    assert_eq!(r[0].date, 2);
    assert_eq!(select(&r, "ОТЛ", 5, 0).len(), 1);
    assert!(select(&r, "ошибка", 5, 0).is_empty());
    assert_eq!(select(&r, "", 0, 1)[0].stars, 1);
    assert_eq!(select(&r, "", 0, 0)[0].stars, 5)
}
#[test]
#[ignore]
fn live() {
    let list = fetch("org.mozilla.firefox").unwrap();
    println!("{} reviews", list.len());
    assert!(!list.is_empty())
}
