use super::*;
use std::{
    io::{Read, Write},
    path::Path,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};
type Cache = Mutex<std::collections::HashMap<String, Arc<Mutex<Option<(Instant, Value)>>>>>;
pub fn history(repo: &str) -> Value {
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
        if time.elapsed() < Duration::from_secs(300) {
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
fn platform(n: &str, tag: &str) -> &'static str {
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
            || n.ends_with(".pkg.tar.zst") && exists("pacman")
        {
            1
        } else if archive(&n) {
            5
        } else {
            3
        }
    });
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
        let target = if os == "Linux" && !archive(name) {
            primary = true;
            panel
        } else {
            &others
        };
        target.append(&label(&format!("{os}   ·   {tag}"), "hint"));
        target.append(&download(name, url, a["size"].as_u64(), None));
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
    result
}
fn transfer(
    url: &str,
    dest: &Path,
    size: Option<u64>,
    bytes: Arc<std::sync::atomic::AtomicU64>,
) -> std::io::Result<()> {
    use std::process::Stdio;
    let name = dest.file_name().unwrap().to_string_lossy();
    if dest.exists() {
        return Err(std::io::Error::other("Файл уже есть в библиотеке"));
    }
    let tmp = std::env::temp_dir().join(format!("orbit-{}", glib::uuid_string_random()));
    let mut file = fs::File::create_new(&tmp)?;
    let result = (|| {
        for attempt in 0..3 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_secs(attempt));
                file.set_len(0)?;
                std::io::Seek::rewind(&mut file)?;
                bytes.store(0, std::sync::atomic::Ordering::Relaxed);
            }
            let mut child = Command::new("curl")
                .args([
                    "-q",
                    "-fsSL",
                    "--proto",
                    "=https",
                    "--connect-timeout",
                    "15",
                    "--speed-limit",
                    "128",
                    "--speed-time",
                    "40",
                    "--max-time",
                    "900",
                    "--max-filesize",
                    "4294967296",
                    url,
                ])
                .stdout(Stdio::piped())
                .spawn()?;
            let mut buf = [0; 65536];
            let mut pipe = child.stdout.take().unwrap();
            let mut total = 0;
            loop {
                let n = pipe.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                file.write_all(&buf[..n])?;
                total += n as u64;
                bytes.store(total, std::sync::atomic::Ordering::Relaxed)
            }
            let status = child.wait()?;
            if status.success() && size.is_none_or(|n| n == total) {
                return store(&tmp, dest, kind(&name));
            }
            if attempt == 2 || status.code() == Some(22) {
                return Err(std::io::Error::other(if status.success() {
                    format!("Неполный файл · {total} байт")
                } else {
                    format!("Ошибка загрузки · curl {status}")
                }));
            }
        }
        unreachable!()
    })();
    let _ = fs::remove_file(tmp);
    result
}
pub fn installer(path: &Path) -> Option<Vec<String>> {
    if Path::new("/.flatpak-info").exists() {
        return None;
    }
    let n = path.file_name()?.to_str()?.to_lowercase();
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
) -> Panel {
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
    let progress = gtk::ProgressBar::new();
    progress.set_show_text(true);
    progress.set_visible(false);
    p.append(&progress);
    b.connect_clicked(move |b| {
        b.set_sensitive(false);
        progress.set_visible(true);
        let bytes = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let count = bytes.clone();
        let bar = progress.clone();
        let id = glib::timeout_add_local(Duration::from_millis(120), move || {
            let n = count.load(std::sync::atomic::Ordering::Relaxed);
            if let Some(total) = size.filter(|n| *n != 0) {
                bar.set_fraction((n as f64 / total as f64).min(1.))
            } else {
                bar.pulse()
            }
            let mut msg = format!("{:.1} MiB", n as f64 / 1048576.);
            if let Some(total) = size.filter(|t| *t > 0) {
                msg.push_str(&format!(
                    " / {:.1} MiB · {:.0}%",
                    total as f64 / 1048576.,
                    bar.fraction() * 100.
                ))
            }
            bar.set_text(Some(&msg));
            glib::ControlFlow::Continue
        });
        let (u, d, bar, b, c, page) = (
            url.clone(),
            dest.clone(),
            progress.clone(),
            b.clone(),
            cmd.clone(),
            page.clone(),
        );
        let path = d.clone();
        task(
            move || transfer(&u, &d, size, bytes),
            move |res| {
                id.remove();
                match res {
                    Err(e) => {
                        bar.set_text(Some(&e.to_string()));
                        b.set_sensitive(true)
                    }
                    Ok(()) => {
                        bar.set_fraction(1.);
                        bar.set_text(Some(&path.display().to_string()));
                        if let Some(cmd) = c {
                            let action = terminal_owned(cmd);
                            action.emit_clicked();
                            if !action.is_sensitive() {
                                bar.set_text(Some("Файл скачан. Менеджер пакетов недоступен."))
                            }
                        }
                        if let Some(panel) = page.and_then(|w| w.upgrade()) {
                            while let Some(c) = panel.first_child() {
                                panel.remove(&c)
                            }
                            portable_page(
                                &panel,
                                "",
                                kind(path.file_name().unwrap().to_str().unwrap()),
                            )
                        }
                    }
                }
            },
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
    transfer(
        a["browser_download_url"].as_str().unwrap(),
        &dest,
        a["size"].as_u64(),
        Default::default(),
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
    fs::remove_file(dest).unwrap();
    fs::remove_file(src).unwrap();
    fs::remove_dir(dir).unwrap();
}
