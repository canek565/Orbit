use super::*;
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    path::Path,
};
const STEAM: &str = "com.valvesoftware.Steam";
const LUTRIS: &str = "net.lutris.Lutris";
const HEROIC: &str = "com.heroicgameslauncher.hgl";
thread_local! {
 static EMUS:RefCell<HashSet<String>>=RefCell::default();
 static TAB:Cell<usize>=const{Cell::new(0)};
}
pub fn mark(id: &str) {
    EMUS.with_borrow_mut(|set| set.insert(id.to_string()));
}
struct Game {
    name: String,
    id: u32,
    steam: bool,
    flat: bool,
    cover: Option<PathBuf>,
    bytes: u64,
    time: u64,
}
fn field<'a>(s: &'a str, k: &str) -> Option<&'a str> {
    s.lines().find_map(|l| {
        let mut it = l.split('"');
        it.next()?;
        if it.next()? != k {
            return None;
        }
        it.nth(1)
    })
}
fn game(text: &str, dir: &Path, root: &Path, flat: bool) -> Option<Game> {
    let id = field(text, "appid")?.parse::<u32>().ok()?;
    let name = field(text, "name")?;
    if id == 0
        || name.is_empty()
        || name.starts_with("Steam Linux Runtime")
        || name.starts_with("Proton ")
        || name.starts_with("Proton Hotfix")
        || matches!(
            name,
            "Steamworks Common Redistributables"
                | "Legacy Steam Runtime"
                | "Source SDK"
                | "SteamVR"
                | "OBS Studio"
        )
        || field(text, "StateFlags")?.parse::<u64>().ok()? & 4 == 0
    {
        return None;
    }
    let install = field(text, "installdir")?;
    if install.is_empty()
        || install.contains('/')
        || matches!(install, "." | "..")
        || !dir.join("common").join(install).is_dir()
    {
        return None;
    }
    let cache = root.join("appcache/librarycache");
    let cover = [
        cache.join(format!("{id}/header.jpg")),
        cache.join(format!("{id}_header.jpg")),
    ]
    .into_iter()
    .find(|f| f.is_file());
    Some(Game {
        name: name.into(),
        id,
        flat,
        steam: true,
        cover,
        bytes: field(text, "SizeOnDisk")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
        time: field(text, "LastPlayed")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
    })
}
fn roots_for(app: &str) -> [(PathBuf, bool); 2] {
    [
        (glib::user_data_dir(), false),
        (
            glib::home_dir().join(".var/app").join(app).join("data"),
            true,
        ),
    ]
}
fn library() -> Vec<Game> {
    let mut games = vec![];
    let mut ids = HashSet::new();
    for (base, flat) in roots_for(STEAM) {
        let root = base.join("Steam");
        let initial = root.join("steamapps");
        let mut dirs = vec![initial.clone()];
        if let Ok(s) = fs::read_to_string(initial.join("libraryfolders.vdf")) {
            for line in s.lines() {
                if let Some(path) = field(line, "path").filter(|p| p.starts_with('/')) {
                    let dir = PathBuf::from(path).join("steamapps");
                    if !dirs.contains(&dir) {
                        dirs.push(dir)
                    }
                }
            }
        }
        for dir in dirs {
            for item in fs::read_dir(&dir).into_iter().flatten().flatten() {
                let path = item.path();
                if !item
                    .file_name()
                    .to_string_lossy()
                    .starts_with("appmanifest_")
                    || path.extension().is_none_or(|e| e != "acf")
                    || !item.file_type().is_ok_and(|t| t.is_file())
                    || !item.metadata().is_ok_and(|m| m.len() < 2_000_000)
                {
                    continue;
                }
                if let Some(g) = fs::read_to_string(path)
                    .ok()
                    .and_then(|s| game(&s, &dir, &root, flat))
                {
                    if ids.insert(g.id) {
                        games.push(g)
                    }
                }
            }
        }
    }
    for (base, flat) in roots_for(LUTRIS) {
        let dir = base.join("lutris");
        let db = dir.join("pga.db");
        if !db.is_file() {
            continue;
        }
        let Ok(o) = Command::new("sqlite3")
            .args(["-init", "/dev/null", "-readonly", "-json"])
            .arg(db)
            .arg("SELECT id,name,slug FROM games WHERE installed=1 LIMIT 5000")
            .output()
        else {
            continue;
        };
        if let Ok(Value::Array(rows)) = serde_json::from_slice(&o.stdout) {
            for v in rows {
                let Some(id) = v["id"]
                    .as_u64()
                    .and_then(|v| u32::try_from(v).ok())
                    .filter(|v| *v > 0)
                else {
                    continue;
                };
                let Some(name) = v["name"].as_str() else {
                    continue;
                };
                let cover = v["slug"]
                    .as_str()
                    .filter(|s| valid(s))
                    .map(|s| dir.join(format!("coverart/{s}.png")))
                    .filter(|p| p.is_file());
                games.push(Game {
                    name: name.to_owned(),
                    steam: false,
                    flat,
                    id,
                    cover,
                    bytes: 0,
                    time: 0,
                });
            }
        }
    }
    games.sort_by_cached_key(|g| (std::cmp::Reverse(g.time), g.name.to_lowercase()));
    games
}
fn command(g: &Game) -> Vec<String> {
    let (exe, id, uri) = if g.steam {
        ("steam", STEAM, format!("steam://rungameid/{}", g.id))
    } else {
        ("lutris", LUTRIS, format!("lutris:rungameid/{}", g.id))
    };
    if g.flat {
        vec!["flatpak".into(), "run".into(), id.into(), uri]
    } else {
        vec![exe.into(), uri]
    }
}
fn compat(id: u32) -> String {
    let s = json(&format!(
        "https://store.steampowered.com/api/appdetails?appids={id}&filters=platforms"
    ));
    let p = json(&format!(
        "https://www.protondb.com/api/v1/reports/summaries/{id}.json"
    ));
    let native = match s[id.to_string()]["data"]["platforms"]["linux"].as_bool() {
        Some(true) => "✓",
        Some(false) => "✗",
        None => "?",
    };
    let tier = p["tier"].as_str().unwrap_or("—");
    let count = p["total"]
        .as_u64()
        .map(|n| format!(" ({n})"))
        .unwrap_or_default();
    format!("Linux {native}  ·  ProtonDB {tier}{count}")
}
fn tile(g: Game) -> Panel {
    let p = Panel::new(Vertical, 8);
    p.add_css_class("card");
    if let Some(pic) = g
        .cover
        .as_ref()
        .and_then(|f| gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(f, 336, 150, true).ok())
    {
        let view = gtk::Picture::for_pixbuf(&pic);
        view.set_height_request(115);
        p.append(&view)
    } else {
        let i = gtk::Image::from_icon_name("applications-games-symbolic");
        i.set_pixel_size(52);
        i.set_height_request(115);
        p.append(&i)
    }
    let l = label(&g.name, "strong");
    l.set_tooltip_text(Some(&g.name));
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    l.set_max_width_chars(24);
    p.append(&l);
    let source = if g.steam { "Steam" } else { "Lutris" };
    p.append(&label(
        &if g.bytes > 0 {
            format!("{source}  ·  {:.1} GiB", g.bytes as f64 / 1073741824.)
        } else {
            source.into()
        },
        "hint",
    ));
    let row = Panel::new(Horizontal, 5);
    let args = command(&g);
    let run = Button::with_label(tr("Запустить"));
    run.set_hexpand(true);
    run.add_css_class("primary");
    run.connect_clicked(move |b| {
        if let Err(e) = Command::new(&args[0]).args(&args[1..]).spawn() {
            b.set_label(&e.to_string())
        }
    });
    row.append(&run);
    p.append(&row);
    if g.steam {
        let id = g.id;
        let check = Button::with_label("Linux ?");
        check.set_tooltip_text(Some(tr("Проверить совместимость")));
        row.append(&check);
        row.append(&link("↗", format!("https://www.protondb.com/app/{id}")));
        let result = label("", "hint");
        result.set_wrap(true);
        result.set_visible(false);
        p.append(&result);
        check.connect_clicked(move |b| {
            b.set_sensitive(false);
            let b = b.clone();
            let r = result.clone();
            r.set_visible(true);
            r.set_text(tr("Проверка…"));
            task(
                move || compat(id),
                move |s| {
                    r.set_text(&s);
                    b.set_sensitive(true)
                },
            )
        });
    }
    p
}
fn show_games(p: &Panel, q: String) {
    let status = label(tr("Проверка…"), "hint");
    p.append(&status);
    let weak = p.downgrade();
    task(library, move |games| {
        let Some(panel) = weak.upgrade() else { return };
        let matches: Vec<_> = games
            .into_iter()
            .filter(|g| g.name.to_lowercase().contains(&q))
            .collect();
        let n = matches.len();
        let steam = matches.iter().filter(|g| g.steam).count();
        status.set_text(&format!(
            "Steam  {steam}    ·    Lutris  {}    ·    Steam  {:.1} GiB",
            n - steam,
            matches.iter().map(|g| g.bytes as f64).sum::<f64>() / 1073741824.
        ));
        if n == 0 {
            panel.append(&label("В каталоге нет совпадений", "hint"));
            return;
        }
        let grid = grid();
        grid.set_homogeneous(false);
        panel.append(&grid);
        let iter = RefCell::new(matches.into_iter());
        let more = Button::new();
        more.connect_clicked(move |b| {
            let mut rows = iter.borrow_mut();
            for g in rows.by_ref().take(12) {
                grid.insert(&tile(g), -1)
            }
            b.set_sensitive(rows.len() > 0)
        });
        autoload(&panel, more)
    })
}
fn tools(p: &Panel, q: &str) {
    let g = grid();
    for (id, name, exe) in [
        (STEAM, "Steam", "steam"),
        (LUTRIS, "Lutris", "lutris"),
        (HEROIC, "Heroic Games Launcher", "heroic"),
        ("com.vysp3r.ProtonPlus", "ProtonPlus", "protonplus"),
        ("net.davidotek.pupgui2", "ProtonUp-Qt", "protonup-qt"),
    ] {
        if !name.to_lowercase().contains(q) {
            continue;
        }
        let mut a = extended()
            .iter()
            .find(|a| a.flat == id)
            .copied()
            .unwrap_or(App {
                flat: id,
                name,
                cat: "Игры",
                desc: "Flatpak",
                ..App::default()
            });
        if inventory::arch(exe) {
            a.arch = exe
        }
        let col = Panel::new(Vertical, 4);
        col.append(&card(a));
        if exists(exe) || a.flat_installed() {
            let run = Button::with_label(tr("Запустить"));
            run.connect_clicked(move |b| {
                let result = if exists(exe) {
                    Command::new(exe).spawn()
                } else {
                    Command::new("flatpak").args(["run", id]).spawn()
                };
                if let Err(e) = result {
                    b.set_label(&e.to_string())
                }
            });
            col.append(&run)
        }
        g.insert(&col, -1)
    }
    p.append(&g);
    p.append(&label("GE-Proton", "head"));
    for (base, _) in roots_for(STEAM) {
        for d in fs::read_dir(base.join("Steam/compatibilitytools.d"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = d.file_name().to_string_lossy().to_string();
            if name.starts_with("GE-Proton") && d.path().join("proton").is_file() {
                p.append(&label(&format!("✓ {name}"), "brand"))
            }
        }
    }
    p.append(&link(
        "GE-Proton · GitHub ↗",
        "https://github.com/GloriousEggroll/proton-ge-custom/releases".into(),
    ));
}
pub fn page(p: &Panel, q: &str) {
    let h = Panel::new(Horizontal, 10);
    let title = label("Игры", "title");
    title.set_hexpand(true);
    h.append(&title);
    p.append(&h);
    for (index, name) in ["Библиотека", "Лаунчеры", "Эмуляторы"].iter().enumerate()
    {
        let weak = p.downgrade();
        let query = q.to_owned();
        let b = button(name, move || {
            if let Some(p) = weak.upgrade() {
                TAB.set(index);
                while let Some(w) = p.first_child() {
                    p.remove(&w)
                }
                page(&p, &query)
            }
        });
        b.add_css_class(if TAB.get() == index {
            "primary"
        } else {
            "chip"
        });
        h.append(&b)
    }
    let q = q.to_lowercase();
    match TAB.get() {
        0 => {
            let body = Panel::new(Vertical, 10);
            p.append(&body);
            show_games(&body, q)
        }
        1 => tools(p, &q),
        _ => {
            let g = grid();
            let mut n = 0;
            for a in extended() {
                if EMUS.with_borrow(|set| set.contains(a.arch) || set.contains(a.flat))
                    && a.name.to_lowercase().contains(&q)
                {
                    g.insert(&card(*a), -1);
                    n += 1
                }
            }
            if n == 0 {
                p.append(&label("В каталоге нет совпадений", "hint"))
            }
            p.append(&g)
        }
    }
}
#[test]
fn steam_manifest() {
    let s="\"AppState\"\n \"appid\" \"101\"\n \"name\" \"Test\"\n \"StateFlags\" \"6\"\n \"installdir\" \"example\"";
    let root = std::env::temp_dir().join(glib::uuid_string_random().as_str());
    fs::create_dir_all(root.join("common/example")).unwrap();
    let g = game(s, &root, &root, false).unwrap();
    assert_eq!(command(&g), ["steam", "steam://rungameid/101"]);
    assert!(game(&s.replace("example", ".."), &root, &root, false).is_none());
    assert!(game(&s.replace("\"6\"", "\"2\""), &root, &root, false).is_none());
    fs::remove_dir_all(root).unwrap()
}
#[test]
#[ignore]
fn local_games() {
    let games = library();
    println!("games {}", games.len());
    assert!(games.iter().any(|g| g.steam));
    assert!(games.iter().any(|g| !g.steam));
}
