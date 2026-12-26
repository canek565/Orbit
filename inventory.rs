use super::*;
use std::{cell::RefCell, collections::HashSet};
thread_local! {
 static IDS:RefCell<Option<HashSet<String>>>=const{RefCell::new(None)};
 static ARCH:RefCell<Option<HashSet<String>>>=const{RefCell::new(None)};
 static STRINGS:RefCell<HashSet<&'static str>>=RefCell::new(HashSet::new());
}
pub fn save(s: &str) -> &'static str {
    STRINGS.with_borrow_mut(|set| {
        if let Some(v) = set.get(s) {
            return *v;
        }
        let v: &'static str = Box::leak(s.to_string().into_boxed_str());
        set.insert(v);
        v
    })
}
pub fn reset() {
    IDS.with_borrow_mut(|s| *s = None);
    ARCH.with_borrow_mut(|a| *a = None)
}
pub fn arch(id: &str) -> bool {
    valid(id) && ARCH.with_borrow_mut(|s| s.get_or_insert_with(installed_arch).contains(id))
}
pub fn desktop(a: App) -> Option<gio::DesktopAppInfo> {
    for key in [a.desktop, a.flat, a.exe, a.arch] {
        if key.is_empty() {
            continue;
        }
        let id = format!("{}.desktop", key.trim_end_matches(".desktop"));
        if !IDS.with_borrow_mut(|s| {
            s.get_or_insert_with(|| {
                gio::AppInfo::all()
                    .into_iter()
                    .filter_map(|d| d.id().map(|id| id.to_string()))
                    .collect()
            })
            .contains(&id)
        }) {
            continue;
        }
        if let Some(d) = gio::DesktopAppInfo::new(&id).filter(|d| d.string("X-Flatpak").is_none()) {
            return Some(d);
        }
    }
    None
}
pub fn list() -> Vec<App> {
    let mut items: Vec<_> = projects::all()
        .iter()
        .copied()
        .filter(|a| a.installed())
        .collect();
    let mut known = HashSet::new();
    for a in &items {
        for key in [profiles::flat_id(*a), a.exe, a.desktop, a.arch] {
            if !key.is_empty() {
                known.insert(key.trim_end_matches(".desktop").to_string());
            }
        }
        if let Some(d) = desktop(*a).and_then(|d| d.id()) {
            known.insert(d.trim_end_matches(".desktop").to_string());
        }
    }
    let mut images = HashSet::new();
    for info in gio::AppInfo::all() {
        if !info.should_show() {
            continue;
        }
        let Some(id) = info.id() else { continue };
        let key = id.trim_end_matches(".desktop");
        let Some(d) = gio::DesktopAppInfo::new(&id) else {
            continue;
        };
        let flat = d.string("X-Flatpak").filter(|s| valid(s));
        if !known.insert(flat.as_deref().unwrap_or(key).to_owned()) {
            continue;
        }
        let mut a = App::default();
        a.name = save(&info.display_name());
        a.desc = save(info.description().as_deref().unwrap_or(key));
        a.desktop = save(&id);
        let path = info.executable();
        if path.parent() == Some(downloads::folder("AppImage").as_path())
            && downloads::matches_file(&path, "AppImage")
            && !path.is_symlink()
        {
            a.local_image = save(&path.to_string_lossy());
            images.insert(path);
        }
        a.cat = "Утилиты";
        if let Some(id) = flat {
            a.flat = save(&id)
        }
        items.push(a)
    }
    for root in [
        glib::user_data_dir().join("flatpak/app"),
        PathBuf::from("/var/lib/flatpak/app"),
    ] {
        for file in fs::read_dir(root).into_iter().flatten().flatten() {
            let id = file.file_name().to_string_lossy().into_owned();
            if valid(&id) && file.path().join("current").exists() && known.insert(id.clone()) {
                items.push(App {
                    name: save(id.rsplit('.').next().unwrap_or(&id)),
                    flat: save(&id),
                    cat: "Утилиты",
                    ..App::default()
                });
            }
        }
    }
    for entry in fs::read_dir(downloads::folder("AppImage"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let path = entry.path();
        if !images.contains(&path)
            && !path.is_symlink()
            && path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("appimage"))
            && downloads::matches_file(&path, "AppImage")
        {
            if let Some(file) = path.to_str() {
                items.push(App {
                    local_image: save(file),
                    name: save(&entry.file_name().to_string_lossy()),
                    cat: "Утилиты",
                    ..App::default()
                });
            }
        }
    }
    items.sort_by_cached_key(|a| a.name.to_lowercase());
    items
}
pub fn owner(path: &std::path::Path) -> Option<(&'static str, String)> {
    if !path.starts_with("/usr/share/applications") {
        return None;
    }
    for (bin, flags) in [
        ("pacman", &["-Qqo"][..]),
        ("dpkg-query", &["-S"][..]),
        ("rpm", &["-qf", "--qf", "%{NAME}"][..]),
    ] {
        if !exists(bin) {
            continue;
        }
        let Ok(out) = Command::new(bin).args(flags).arg(path).output() else {
            continue;
        };
        if !out.status.success() {
            continue;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let name = text.trim().split(':').next()?;
        if valid(name) {
            return Some((bin, name.into()));
        }
    }
    None
}
pub fn local(p: &Panel, a: App) {
    if !a.local_image.is_empty() {
        let file = PathBuf::from(a.local_image);
        if !file.is_file() {
            return;
        }
        let row = Panel::new(Horizontal, 8);
        let launch = Button::with_label(tr("Запустить"));
        launch.add_css_class("primary");
        launch.connect_clicked(move |b| {
            if let Err(e) = Command::new(a.local_image).spawn() {
                b.set_label(&e.to_string())
            }
        });
        row.append(&launch);
        let trash = Button::with_label(tr("Удалить"));
        let ask = std::cell::Cell::new(false);
        trash.connect_clicked(move |b| {
            if !ask.replace(true) {
                b.set_label(tr("В корзину"));
                return;
            }
            match gio::File::for_path(&file).trash(None::<&gio::Cancellable>) {
                Ok(_) => {
                    launchers::remove(&file);
                    live_actions::refresh()
                }
                Err(e) => b.set_label(&e.to_string()),
            }
        });
        row.append(&trash);
        p.append(&row);
        return;
    }
    let Some(d) = desktop(a) else { return };
    let Some(path) = d.filename() else { return };
    if let Some((manager, id)) = owner(&path) {
        if manager == "pacman" {
            if id != a.arch && id != a.aur {
                profiles::pacman(p, &id)
            }
            return;
        }
        if manager == "dpkg-query" {
            profiles::deb(p, &id);
            return;
        }
        if manager == "rpm" {
            if let Some(tool) = ["dnf", "zypper"].into_iter().find(|m| exists(m)) {
                profiles::rpm(p, tool, &id, d);
                return;
            }
        }
    }
    if arch(a.arch) || arch(a.aur) || a.exe == "youtify-linux" {
        return;
    }
    let b = Button::with_label(&format!("{}  ·  {}", tr("Запустить"), d.display_name()));
    b.add_css_class("primary");
    b.set_halign(gtk::Align::Start);
    b.connect_clicked(move |b| {
        if let Err(e) = d.launch(&[], None::<&gio::AppLaunchContext>) {
            b.set_label(&e.to_string())
        }
    });
    p.append(&b);
}

#[test]
#[ignore]
fn local_inventory() {
    let l = list();
    println!(
        "{} apps, {} AppImages",
        l.len(),
        l.iter().filter(|a| !a.local_image.is_empty()).count()
    );
    assert_eq!(
        l.iter()
            .filter(|a| profiles::flat_id(**a) == "io.github.canek565.Vido")
            .count(),
        1
    );
    assert!(l.iter().any(|a| a.arch == "discord"));
    assert!(l.iter().any(|a| a.repo == "canek565/DriverRadar"));
    assert!(l.iter().any(|a| !a.local_image.is_empty()));
}
pub fn native_ids(list: &mut [App]) {
    for app in list.iter_mut().filter(|a| a.arch.is_empty()) {
        match app.flat {
            "com.valvesoftware.Steam" if arch("steam") => {
                app.arch = "steam";
                app.desktop = "steam.desktop"
            }
            "org.winehq.Wine" => {
                app.arch = ["wine", "wine-cachyos", "wine-staging"]
                    .into_iter()
                    .find(|id| arch(id))
                    .unwrap_or("")
            }
            _ => (),
        }
    }
}
