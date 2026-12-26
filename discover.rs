use super::*;
use std::{
    cell::RefCell,
    cmp::Reverse,
    collections::{HashMap, HashSet},
};
#[derive(Clone, Copy, Default)]
struct Info {
    verified: bool,
    license: &'static str,
    date: i64,
    version: &'static str,
}
thread_local! {
 static DATA:RefCell<HashMap<String,Info>>=RefCell::default();
 static DISK:RefCell<HashMap<String,u64>>=RefCell::default();
 static SIZES:RefCell<HashMap<String,u64>>=RefCell::default();
 static FILTER:RefCell<HashMap<&'static str,u8>>=RefCell::default();
}
fn open_license(s: &str) -> bool {
    matches!(
        s,
        "MIT"
            | "Apache-2.0"
            | "MPL-2.0"
            | "BSD-2-Clause"
            | "BSD-3-Clause"
            | "ISC"
            | "Unlicense"
            | "Zlib"
            | "Artistic-2.0"
            | "BSL-1.0"
            | "EPL-2.0"
    ) || [
        "GPL-2.0", "GPL-3.0", "LGPL-2.0", "LGPL-2.1", "LGPL-3.0", "AGPL-3.0",
    ]
    .iter()
    .any(|prefix| {
        matches!(
            s.strip_prefix(prefix),
            Some("" | "+" | "-only" | "-or-later")
        )
    })
}
fn metadata(root: roxmltree::Node, arch: bool) -> Info {
    let mut item = Info::default();
    for n in root.descendants().filter(|n| n.is_element()) {
        match n.tag_name().name() {
            "project_license" => {
                item.license =
                    inventory::save(n.text().unwrap_or("").split('=').next().unwrap_or(""))
            }
            "value"
                if !arch
                    && n.attribute("key") == Some("flathub::verification::verified")
                    && n.text() == Some("true") =>
            {
                item.verified = true
            }
            "release" if n.attribute("type").unwrap_or("stable") == "stable" => {
                let time = n
                    .attribute("timestamp")
                    .and_then(|s| s.parse().ok())
                    .or_else(|| {
                        glib::DateTime::from_iso8601(
                            &format!("{}T00:00:00Z", n.attribute("date")?),
                            None,
                        )
                        .ok()
                        .map(|t| t.to_unix())
                    })
                    .unwrap_or_default();
                if time > item.date {
                    item.date = time;
                    item.version = inventory::save(n.attribute("version").unwrap_or(""))
                }
            }
            _ => (),
        }
    }
    item
}
pub fn record(id: &str, root: roxmltree::Node, arch: bool) {
    let value = metadata(root, arch);
    DATA.with_borrow_mut(|m| m.insert(id.to_string(), value));
}
fn info(a: App) -> Info {
    DATA.with_borrow(|m| {
        m.get(if a.flat.is_empty() { a.arch } else { a.flat })
            .copied()
            .unwrap_or_default()
    })
}
pub(crate) fn bytes(s: &str) -> Option<u64> {
    let mut t = s.split_whitespace();
    let n = t.next()?.parse::<f64>().ok()?;
    let factor = match t.next()? {
        "bytes" | "byte" | "B" => 1,
        "kB" | "KB" => 1000,
        "MB" => 1000000,
        "GB" => 1000000000,
        _ => return None,
    };
    (n > 0. && n.is_finite()).then_some((n * factor as f64) as u64)
}
pub fn load() {
    if !exists("flatpak") {
        return;
    }
    task(
        || {
            let mut sizes = HashMap::new();
            let mut disk = HashMap::new();
            for scope in ["--system", "--user"] {
                if let Some(out) = feeds::output(
                    "flatpak",
                    &[
                        "remote-ls",
                        scope,
                        "--cached",
                        "--app",
                        "--columns=application,download-size,installed-size",
                        "flathub",
                    ],
                ) {
                    for line in out.lines() {
                        let mut cols = line.split('\t');
                        if let (Some(id), Some(s), Some(d)) =
                            (cols.next(), cols.next(), cols.next())
                        {
                            if let Some(n) = bytes(d) {
                                disk.insert(id.to_owned(), n);
                            }
                            if let Some(n) = bytes(s) {
                                sizes.insert(id.to_string(), n);
                            }
                        }
                    }
                }
            }
            (sizes, disk)
        },
        |(sizes, disk)| {
            DISK.replace(disk);
            SIZES.replace(sizes);
        },
    );
}
fn size(a: App) -> Option<u64> {
    SIZES.with_borrow(|s| s.get(a.flat).copied())
}
pub fn details(p: &Panel, a: App) {
    let m = info(a);
    let mut parts = vec![];
    if m.verified {
        parts.push("✓ Flathub".to_string())
    }
    if !m.license.is_empty() {
        parts.push(m.license.to_string())
    }
    if m.date > 0 {
        if let Some(d) = glib::DateTime::from_unix_utc(m.date)
            .ok()
            .and_then(|v| v.format("%d.%m.%Y").ok())
        {
            parts.push(format!("{}  {}", m.version, d))
        }
    }
    if let Some(n) = size(a) {
        parts.push(format!("Flatpak ↓ {:.1} MB", n as f64 / 1e6))
    }
    if !parts.is_empty() {
        let l = label(&parts.join("   ·   "), "hint");
        l.set_wrap(true);
        l.set_max_width_chars(48);
        p.append(&l)
    }
}
pub fn matches(page: &str, a: App) -> bool {
    let mask = FILTER.with_borrow(|m| m.get(page).copied().unwrap_or(0));
    (mask & 1 == 0 || info(a).verified)
        && (mask & 2 == 0 || open_license(info(a).license))
        && (mask & 4 == 0 || size(a).is_some_and(|n| n <= 100_000_000))
}
pub fn controls(p: &Panel, page: &'static str, refresh: impl Fn() + 'static) {
    let row = gtk::FlowBox::builder()
        .max_children_per_line(3)
        .min_children_per_line(1)
        .selection_mode(gtk::SelectionMode::None)
        .build();
    let refresh = std::rc::Rc::new(refresh);
    for (bit, text) in [
        (1, "Проверено Flathub"),
        (2, "Открытый код"),
        (4, "Flatpak ≤ 100 MB"),
    ] {
        let b = gtk::ToggleButton::with_label(tr(text));
        b.add_css_class("chip");
        b.set_active(FILTER.with_borrow(|m| m.get(page).copied().unwrap_or(0) & bit != 0));
        let f = refresh.clone();
        b.connect_toggled(move |b| {
            FILTER.with_borrow_mut(|m| {
                let n = m.entry(page).or_default();
                if b.is_active() {
                    *n |= bit
                } else {
                    *n &= !bit
                }
            });
            f()
        });
        row.insert(&b, -1)
    }
    p.append(&row)
}
pub fn sort(list: &mut [App], mode: u32) {
    match mode {
        8 => DISK.with_borrow(|map| {
            list.sort_by_cached_key(|a| map.get(a.flat).copied().unwrap_or(u64::MAX))
        }),
        4 => list.sort_by_cached_key(|a| Reverse(info(*a).date)),
        5 => list.sort_by_cached_key(|a| size(*a).unwrap_or(u64::MAX)),
        6 => list.sort_by_cached_key(|a| Reverse(size(*a).unwrap_or(0))),
        _ => (),
    }
}
fn typo(q: &str, name: &str) -> bool {
    let a: Vec<_> = q.chars().collect();
    let b: Vec<_> = name.chars().collect();
    if !(4..=48).contains(&a.len()) || a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let i = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    match a.len().cmp(&b.len()) {
        std::cmp::Ordering::Greater => a[i + 1..] == b[i..],
        std::cmp::Ordering::Less => a[i..] == b[i + 1..],
        _ => {
            i < a.len()
                && (a[i + 1..] == b[i + 1..]
                    || (i + 1 < a.len()
                        && a[i] == b[i + 1]
                        && a[i + 1] == b[i]
                        && a[i + 2..] == b[i + 2..]))
        }
    }
}
pub fn similar(q: &str, a: App) -> bool {
    typo(q, &a.name.to_lowercase())
}
pub fn personal(p: &Panel, popular: &[App]) {
    let mut counts = HashMap::new();
    let mut installed = HashSet::new();
    let flats: HashSet<_> = [
        glib::user_data_dir().join("flatpak/app"),
        PathBuf::from("/var/lib/flatpak/app"),
    ]
    .into_iter()
    .flat_map(|p| fs::read_dir(p).into_iter().flatten().flatten())
    .filter(|d| d.path().join("current").exists())
    .filter_map(|d| d.file_name().into_string().ok())
    .collect();
    for a in extended() {
        if inventory::arch(a.arch)
            || inventory::arch(a.aur)
            || flats.contains(a.flat)
            || (!a.exe.is_empty() && exists(a.exe))
        {
            installed.insert(a.name.to_lowercase());
            *counts.entry(category(*a)).or_insert(0usize) += 1;
        }
    }
    let mut choices = Vec::new();
    let mut cats = HashSet::new();
    for a in popular.iter().skip(3) {
        let cat = category(*a);
        if let Some(&weight) = counts.get(cat) {
            if !cats.contains(cat) && !installed.contains(&a.name.to_lowercase()) && !a.installed()
            {
                cats.insert(cat);
                choices.push((weight, *a))
            }
        }
    }
    choices.sort_by_key(|(n, _)| Reverse(*n));
    if choices.is_empty() {
        return;
    }
    p.append(&label("Для вас", "head"));
    let g = grid();
    for (_, a) in choices.into_iter().take(3) {
        let b = card(a);
        b.set_tooltip_text(Some(&format!(
            "{} · {}",
            tr("По установленным приложениям"),
            tr(category(a))
        )));
        g.insert(&b, -1)
    }
    p.append(&g)
}
#[test]
fn detection() {
    assert!(typo("firefx", "firefox"));
    assert!(typo("fireofx", "firefox"));
    assert!(typo("firefoxx", "firefox"));
    assert!(!typo("firm", "firefox"));
    assert!(!typo("abc", "abc"));
    assert_eq!(bytes("1.2 GB"), Some(1200000000));
    assert_eq!(bytes("?"), None);
    assert!(open_license("GPL-3.0-or-later"));
    assert!(!open_license("MIT AND LicenseRef-private"));
    let doc=roxmltree::Document::parse(r#"<component><custom><value key="flathub::verification::verified">true</value></custom><releases><release timestamp="5" version="a"/><release type="development" timestamp="10"/><release date="2025-06-01" version="b"/></releases></component>"#).unwrap();
    let m = metadata(doc.root_element(), false);
    assert!(m.verified);
    assert_eq!(m.version, "b");
    assert!(!metadata(doc.root_element(), true).verified)
}
