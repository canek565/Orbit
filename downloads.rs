use super::*;
use std::{
    io::Read,
    path::Path,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};
type Cache = Mutex<std::collections::HashMap<String, Arc<Mutex<Option<(Instant, Value)>>>>>;
pub fn history(repo: &str) -> Value {
    fetch_history(repo, false)
}
pub fn fetch_history(repo: &str, force: bool) -> Value {
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let lock = CACHE
        .get_or_init(Default::default)
        .lock()
        .unwrap()
        .entry(repo.to_owned())
        .or_default()
        .clone();
    let mut cache = lock.lock().unwrap();
    if let Some((time, v)) = &*cache {
        if !force && time.elapsed() < Duration::from_secs(300) {
            return v.clone();
        }
    }
    let v = json(&format!(
        "https://api.github.com/repos/{repo}/releases?per_page=100"
    ));
    if v.is_array() {
        *cache = Some((Instant::now(), v.clone()))
    }
    v
}
pub(crate) fn platform(n: &str, tag: &str) -> &'static str {
    let n = n.to_ascii_lowercase();
    if n == "orbit-store" {
        return "Linux";
    }
    if [
        ".deb",
        ".rpm",
        ".appimage",
        ".flatpak",
        ".flatpakref",
        ".pkg.tar.zst",
        ".snap",
    ]
    .iter()
    .any(|s| n.ends_with(s))
    {
        return "Linux";
    }
    if n.ends_with(".exe") || n.ends_with(".msi") {
        return "Windows";
    }
    if n.ends_with(".dmg") || n.ends_with(".pkg") {
        return "macOS";
    }
    if [".zip", ".tar.gz", ".tar.xz", ".tar.zst", ".tgz"]
        .iter()
        .any(|s| n.ends_with(s))
    {
        let key = format!("{n} {}", tag.to_lowercase());
        if key.contains("linux") {
            return "Linux";
        }
        if key.contains("windows") || key.contains("win64") {
            return "Windows";
        }
        if key.contains("macos") {
            return "macOS";
        }
    }
    ""
}
fn builds(data: &Value) -> Vec<(&str, &str, &Value)> {
    let mut out = vec![];
    for os in ["Linux", "Windows", "macOS"] {
        for pre in [false, true] {
            let mut found = false;
            for r in data
                .as_array()
                .into_iter()
                .flatten()
                .filter(|r| r["draft"] != true && (r["prerelease"] == true) == pre)
            {
                let tag = r["tag_name"].as_str().unwrap_or("");
                for a in r["assets"].as_array().into_iter().flatten() {
                    if let Some(name) = a["name"].as_str() {
                        if platform(name, tag) == os {
                            out.push((os, tag, a));
                            found = true
                        }
                    }
                }
                if found {
                    break;
                }
            }
            if found {
                break;
            }
        }
    }
    out
}
pub fn platforms(a: App, col: &Panel) {
    if a.cat != "canek565" {
        return;
    }
    let l = label("", "brand");
    l.set_visible(false);
    col.append(&l);
    task(
        move || history(a.repo),
        move |v| {
            let mut names = vec![];
            for (os, _, _) in builds(&v) {
                if !names.contains(&os) {
                    names.push(os)
                }
            }
            if !names.is_empty() {
                l.set_text(&names.join("  ·  "));
                l.set_visible(true)
            }
        },
    );
}
pub fn show(panel: &Panel, repo: &str, data: &Value) -> bool {
    let mut entries = builds(data);
    entries.sort_by_key(|(os, _, a)| {
        let n = a["name"].as_str().unwrap_or("").to_ascii_lowercase();
        if *os != "Linux" {
            return 6;
        }
        if n == "orbit-store" || n.ends_with(".appimage") {
            0
        } else if (n.ends_with(".flatpak") || n.ends_with(".flatpakref")) && exists("flatpak")
            || n.ends_with(".deb") && deb::native()
            || n.ends_with(".rpm") && repos::rpm().is_some()
            || n.ends_with(".pkg.tar.zst") && exists("pacman")
        {
            1
        } else if archive(&n) {
            5
        } else {
            3
        }
    });
    let linux = entries.iter().any(|(os, _, _)| *os == "Linux");
    let mut wine_note = false;
    let mut primary = false;
    let others = Panel::new(Vertical, 8);
    for (os, tag, a) in entries {
        let Some(url) = a["browser_download_url"]
            .as_str()
            .filter(|s| s.starts_with(&format!("https://github.com/{repo}/releases/download/")))
        else {
            continue;
        };
        let name = a["name"].as_str().unwrap();
        let target = if (os == "Linux" || os == "Windows" && !linux) && !archive(name) {
            primary = true;
            panel
        } else {
            &others
        };
        let date = data
            .as_array()
            .into_iter()
            .flatten()
            .find(|r| r["tag_name"] == tag)
            .and_then(|r| r["published_at"].as_str())
            .and_then(|s| s.get(..10))
            .unwrap_or("");
        let bytes = a["size"]
            .as_u64()
            .map(|n| format!("  ·  {:.2} MB", n as f64 / 1e6))
            .unwrap_or_default();
        target.append(&label(&format!("{os}   ·   {tag}   {date}{bytes}"), "hint"));
        if os == "Windows" && !archive(name) {
            if !wine_note {
                let note=label("Wine запускает программы Windows с доступом к вашим файлам. Запускайте только доверенные установщики.","hint");
                note.set_wrap(true);
                note.set_max_width_chars(72);
                target.append(&note);
                wine_note = true
            }
            wine::offer(target, repo, name, url, a);
        } else {
            target.append(&download(
                name,
                url,
                a["size"].as_u64(),
                None,
                a["digest"].as_str(),
            ));
        }
    }
    if others.first_child().is_some() {
        let exp = gtk::Expander::new(Some("Архивы и другие платформы"));
        exp.set_expanded(!primary);
        exp.set_child(Some(&others));
        panel.append(&exp);
        return true;
    }
    primary
}
fn archive(n: &str) -> bool {
    let lower = n.to_ascii_lowercase();
    [".zip", ".tar.gz", ".tgz", ".tar.xz", ".tar.zst"]
        .iter()
        .any(|x| lower.ends_with(x))
        && !lower.ends_with(".pkg.tar.zst")
}
pub fn folder(kind: &str) -> PathBuf {
    let root = if Path::new("/.flatpak-info").exists() {
        glib::user_data_dir()
    } else {
        glib::home_dir().join("Applications")
    };
    match kind {
        "AppImage" => root,
        "ZIP" => root.join("ZIP"),
        "RPM" => root.join("RPM"),
        "DEB" => root.join("DEB"),
        _ => root.join("Orbit"),
    }
}
pub fn kind(name: &str) -> &'static str {
    let n = name.to_lowercase();
    if n == "orbit-store" {
        return "Executable";
    }
    if n.ends_with(".zip") {
        "ZIP"
    } else if n.ends_with(".rpm") {
        "RPM"
    } else if n.ends_with(".deb") {
        "DEB"
    } else if n.ends_with(".appimage") {
        "AppImage"
    } else {
        "Orbit"
    }
}
pub fn matches_file(path: &Path, k: &str) -> bool {
    if !path.is_file() {
        return false;
    }
    if k == "AppImage" {
        return appimage(path);
    }
    let mut h = [0; 24];
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    let Ok(n) = f.read(&mut h) else { return false };
    match k {
        "Executable" => n >= 20 && h.starts_with(b"\x7fELF\x02\x01") && h[18..20] == [62, 0],
        "ZIP" => n >= 22 && (h.starts_with(b"PK\x03\x04") || h.starts_with(b"PK\x05\x06")),
        "RPM" => n == 24 && h.starts_with(&[0xed, 0xab, 0xee, 0xdb]),
        "DEB" => h.starts_with(b"!<arch>\ndebian-binary"),
        _ => n > 0,
    }
}
pub fn store(src: &Path, dest: &Path, k: &str) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if !matches_file(src, k) {
        return Err(std::io::Error::other(format!("Неверный формат {k}")));
    }
    let parent = dest.parent().unwrap();
    fs::create_dir_all(parent)?;
    transfers::space(parent, src.metadata()?.len())?;
    let tmp = parent.join(format!(".{}.part", glib::uuid_string_random()));
    let result = (|| {
        let mut f = fs::File::create_new(&tmp)?;
        std::io::copy(&mut fs::File::open(src)?, &mut f)?;
        f.set_permissions(fs::Permissions::from_mode(
            if k == "AppImage" || k == "Executable" {
                0o755
            } else {
                0o644
            },
        ))?;
        fs::hard_link(&tmp, dest)
    })();
    let _ = fs::remove_file(tmp);
    if result.is_ok() && k == "AppImage" {
        launchers::appimage(dest)?;
        launchers::refresh()
    }
    result
}
pub fn installer(path: &Path) -> Option<Vec<String>> {
    if Path::new("/.flatpak-info").exists() {
        return None;
    }
    let n = path.file_name()?.to_str()?.to_lowercase();
    if n.ends_with(".rpm") {
        return repos::rpm_file(path);
    }
    if n.ends_with(".deb") {
        return deb::command(path);
    }
    let mut args = if n.ends_with(".flatpak") && exists("flatpak") {
        vec!["flatpak", "install", "--user", "--bundle"]
    } else if n.ends_with(".flatpakref") && exists("flatpak") {
        vec!["flatpak", "install", "--user", "--from"]
    } else {
        return None;
    };
    args.push(path.to_str()?);
    Some(args.into_iter().map(String::from).collect())
}
pub fn download(
    name: &str,
    url: &str,
    size: Option<u64>,
    page: Option<glib::WeakRef<Panel>>,
    digest: Option<&str>,
) -> Panel {
    let digest = digest.unwrap_or("").to_string();
    let p = Panel::new(Vertical, 4);
    if name.contains('/')
        || name.starts_with('.')
        || name.contains(char::is_control)
        || name.is_empty()
    {
        return p;
    }
    let dest = folder(kind(name)).join(name);
    let cmd = installer(&dest);
    let url = url.to_owned();
    let text = if kind(name) == "Executable" || kind(name) == "AppImage" {
        "Скачать приложение"
    } else if cmd.is_some() && kind(name) == "DEB" && !deb::native() {
        "Скачать и установить в Debian"
    } else if cmd.is_some() {
        "Скачать и установить"
    } else {
        "Скачать"
    };
    let b = Button::with_label(&format!("↓  {text}   ·   {name}"));
    b.set_tooltip_text(Some(&url));
    b.set_halign(gtk::Align::Start);
    p.append(&b);
    b.connect_clicked(move |b| {
        transfers::enqueue(
            b,
            url.clone(),
            dest.clone(),
            size,
            cmd.clone(),
            page.clone(),
            digest.clone(),
        )
    });
    p
}
#[test]
fn separate_tags() {
    let data = serde_json::json!([{"tag_name":"v2","assets":[{"name":"Setup.exe"},{"name":"linux.txt"}]},{"tag_name":"linux-v1","assets":[{"name":"vido.deb"},{"name":"vido.flatpak"}]},{"tag_name":"linux-v0","assets":[{"name":"older.deb"}]}]);
    let list = builds(&data);
    assert_eq!(list.len(), 3);
    assert_eq!(list[0].1, "linux-v1");
    assert_eq!(list[2].0, "Windows");
}
#[test]
#[ignore]
fn live_vido() {
    let v = history("canek565/vido");
    let rows = builds(&v);
    let tmp = std::env::temp_dir().join(format!("orbit-test-{}", glib::uuid_string_random()));
    for (os, tag, a) in &rows {
        println!("{os}: {tag} {}", a["name"])
    }
    let a = rows
        .iter()
        .find(|(_, _, a)| a["name"].as_str().unwrap().ends_with(".deb"))
        .unwrap()
        .2;
    let dest = tmp.join("vido.deb");
    transfers::test_transfer(
        a["browser_download_url"].as_str().unwrap(),
        &dest,
        a["size"].as_u64(),
    )
    .unwrap();
    assert!(matches_file(&dest, "DEB"));
    assert!(!matches_file(&dest, "ZIP"));
    if exists("pacman") {
        assert!(!installer(&dest).is_some_and(|v| v.iter().any(|s| s == "apt")))
    }
    fs::remove_file(dest).unwrap();
    fs::remove_dir(tmp).unwrap();
}
#[test]
fn library_formats() {
    let dir = std::env::temp_dir().join(format!("orbit-test-{}", glib::uuid_string_random()));
    fs::create_dir(&dir).unwrap();
    let src = dir.join("sample");
    let dest = dir.join("copy.zip");
    let mut data = vec![0; 22];
    data[..4].copy_from_slice(b"PK\x05\x06");
    fs::write(&src, data).unwrap();
    assert!(store(&src, &dest, "ZIP").is_ok());
    assert!(store(&src, &dest, "ZIP").is_err());
    assert!(!matches_file(&dest, "DEB"));
    assert!(!matches_file(&dest, "AppImage"));
    assert!(!matches_file(&dest, "RPM"));
    let mut rpm = [0; 96];
    rpm[..4].copy_from_slice(&[0xed, 0xab, 0xee, 0xdb]);
    fs::write(&src, rpm).unwrap();
    let copy = dir.join("package.rpm");
    store(&src, &copy, kind("package.RPM")).unwrap();
    assert!(matches_file(&copy, "RPM"));
    fs::remove_file(copy).unwrap();
    fs::remove_file(dest).unwrap();
    fs::remove_file(src).unwrap();
    fs::remove_dir(dir).unwrap();
}
