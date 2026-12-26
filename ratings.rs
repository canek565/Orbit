use super::*;
use std::{cell::RefCell, collections::HashMap};
type Scores = HashMap<String, (f64, u64)>;
#[derive(Default)]
struct State {
    scores: Scores,
    waiting: Vec<(App, glib::WeakRef<Label>, bool)>,
    loading: bool,
    refresh: Option<Box<dyn FnOnce()>>,
}
thread_local! {static STATE:RefCell<State>=RefCell::default();}
fn parse(data: &[u8]) -> Option<Scores> {
    let raw: Value = serde_json::from_slice(data).ok()?;
    let mut scores = Scores::new();
    for (key, v) in raw.as_object()? {
        let (mut sum, mut count) = (0u64, 0u64);
        for stars in 1..=5 {
            let n = v[format!("star{stars}")]
                .as_u64()
                .unwrap_or(0)
                .min(u32::MAX as u64);
            sum += n * stars;
            count += n;
        }
        if count > 0 {
            let id = key.trim_end_matches(".desktop").to_ascii_lowercase();
            if scores.get(&id).is_none_or(|&(_, old)| count > old) {
                scores.insert(id, (sum as f64 / count as f64, count));
            }
        }
    }
    (!scores.is_empty()).then_some(scores)
}
pub fn init() {
    let path = glib::user_cache_dir().join("orbit-store/odrs.json");
    let cached = fs::read(&path).ok().and_then(|d| parse(&d));
    let fresh = cached.is_some()
        && path
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|t| t.as_secs() < 86400);
    STATE.with_borrow_mut(|s| {
        s.scores = cached.unwrap_or_default();
        s.loading = !fresh
    });
    if fresh {
        return;
    }
    task(
        move || {
            let data = get("https://odrs.gnome.org/1.0/reviews/api/ratings")?;
            let scores = parse(&data)?;
            let _ = fs::create_dir_all(path.parent()?);
            let _ = glib::file_set_contents(path, &data);
            Some(scores)
        },
        |scores| {
            STATE.with_borrow_mut(|s| {
                if let Some(scores) = scores {
                    s.scores = scores
                }
                s.loading = false;
                if let Some(refresh) = s.refresh.take() {
                    glib::idle_add_local_once(refresh);
                }
                for (a, w, detail) in s.waiting.drain(..) {
                    if let Some(l) = w.upgrade() {
                        show(&l, a, detail, &s.scores)
                    }
                }
            })
        },
    );
}
fn score(a: App, scores: &Scores) -> Option<(f64, u64)> {
    [a.flat, a.arch, a.exe]
        .into_iter()
        .filter(|id| !id.is_empty())
        .find_map(|id| scores.get(&id.to_ascii_lowercase()).copied())
}
fn rank(list: &mut [App], scores: &Scores) {
    list.sort_by_cached_key(|a| {
        std::cmp::Reverse(score(*a, scores).map(|(avg, n)| (avg.to_bits(), n)))
    });
}
pub fn sort(list: &mut [App], votes: bool, refresh: impl FnOnce() + 'static) {
    STATE.with_borrow_mut(|s| {
        if votes {
            list.sort_by_cached_key(|a| {
                std::cmp::Reverse(score(*a, &s.scores).map(|(avg, n)| (n, avg.to_bits())))
            })
        } else {
            rank(list, &s.scores);
        }
        if s.loading {
            s.refresh = Some(Box::new(refresh))
        }
    })
}
fn show(l: &Label, a: App, detail: bool, scores: &Scores) {
    let Some((avg, n)) = score(a, scores) else {
        l.set_text("☆ —");
        l.set_tooltip_text(Some(tr("Нет данных об оценках")));
        return;
    };
    let full = format!("★ {avg:.1} / 5  ·  {n}  ·  GNOME ODRS");
    l.set_tooltip_text(Some(&full));
    if detail {
        l.set_text(&full)
    } else {
        l.set_text(&format!("★ {avg:.1}"))
    }
}
pub fn badge(a: App, detail: bool) -> Label {
    let l = label("", "rating");
    STATE.with_borrow_mut(|s| {
        show(&l, a, detail, &s.scores);
        if s.loading {
            s.waiting.push((a, l.downgrade(), detail))
        }
    });
    l
}
#[test]
fn votes() {
    let s = parse(br#"{"A.desktop":{"star0":10,"star1":1,"star5":3},"b":{"star0":2}}"#).unwrap();
    assert_eq!(s["a"], (4., 4));
    assert!(!s.contains_key("b"));
}

#[test]
fn highest_first_then_votes_then_alphabetical() {
    let scores =
        parse(br#"{"a":{"star4":3},"c":{"star5":1},"d":{"star4":6},"e":{"star4":3}}"#).unwrap();
    let mut apps = ["A", "B", "C", "D", "E"].map(|flat| App {
        flat,
        ..App::default()
    });
    rank(&mut apps, &scores);
    assert_eq!(apps.map(|a| a.flat), ["C", "D", "A", "E", "B"]);
}
