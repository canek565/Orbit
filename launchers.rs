use super::*;
use std::{
    io::{self, Read, Write},
    path::Path,
    process::Stdio,
};
const MARK: &str = "X-Orbit-Managed=true";
fn apps() -> PathBuf {
    glib::user_data_dir().join("applications")
}
fn field<'a>(data: &'a str, k: &str) -> Option<&'a str> {
    data.lines()
        .find_map(|s| s.strip_prefix(k)?.strip_prefix('='))
        .filter(|s| !s.is_empty() && !s.contains(char::is_control))
}
fn put(path: &Path, entry: &str) -> io::Result<bool> {
    fs::create_dir_all(path.parent().unwrap())?;
    if path.is_symlink() {
        return Ok(false);
    }
    if let Ok(old) = fs::read_to_string(path) {
        if !old.lines().any(|l| l == MARK) || old == entry {
            return Ok(false);
        }
        glib::file_set_contents(path, entry.as_bytes()).map_err(io::Error::other)?;
    } else {
        fs::File::create_new(path)?.write_all(entry.as_bytes())?
    }
    Ok(true)
}
fn themed_icon(id: &str, source: &Path) -> io::Result<(String, bool)> {
    let png = roots()
        .into_iter()
        .map(|p| p.join(format!("icons/128x128/{id}.png")))
        .find(|p| p.is_file());
    let bytes = if let Some(file) = png {
        fs::read(file)?
    } else {
        let pb = gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(source, 128, 128, true)
            .map_err(io::Error::other)?;
        pb.save_to_bufferv("png", &[]).map_err(io::Error::other)?
    };
    let name = format!("orbit-flatpak-{id}");
    let file = glib::user_data_dir().join(format!("icons/hicolor/128x128/apps/{name}.png"));
    if fs::read(&file).ok().as_ref() == Some(&bytes) {
        return Ok((name, false));
    }
    fs::create_dir_all(file.parent().unwrap())?;
    glib::file_set_contents(file, &bytes).map_err(io::Error::other)?;
    Ok((name, true))
}
fn flatpaks() -> io::Result<usize> {
    let export = glib::user_data_dir().join("flatpak/exports/share");
    let mut count = 0;
    for item in fs::read_dir(export.join("applications"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let file = item.path();
        if file.extension().and_then(|s| s.to_str()) != Some("desktop") {
            continue;
        }
        let Ok(source) = fs::read_to_string(&file) else {
            continue;
        };
        let Some(id) = field(&source, "X-Flatpak").filter(|id| valid(id)) else {
            continue;
        };
        if file.file_stem().and_then(|s| s.to_str()) != Some(id)
            || ["Hidden", "NoDisplay"]
                .iter()
                .any(|k| field(&source, k) == Some("true"))
        {
            continue;
        }
        let Some(icon) = field(&source, "Icon").filter(|i| valid(i)) else {
            continue;
        };
        let Some(image) = ["scalable", "256x256", "128x128", "64x64", "48x48"]
            .into_iter()
            .map(|s| {
                export.join(format!(
                    "icons/hicolor/{s}/apps/{icon}.{}",
                    if s == "scalable" { "svg" } else { "png" }
                ))
            })
            .find(|p| p.is_file())
        else {
            continue;
        };
        let dest = apps().join(item.file_name());
        if dest.is_symlink()
            || dest.exists()
                && !fs::read_to_string(&dest).is_ok_and(|s| s.lines().any(|l| l == MARK))
        {
            continue;
        }
        let (named, changed) =
            themed_icon(id, &image).unwrap_or_else(|_| (image.display().to_string(), false));
        let mut entry = String::new();
        let mut inside = false;
        for line in source.lines() {
            if line.starts_with('[') {
                inside = line == "[Desktop Entry]"
            }
            if inside && line.starts_with("Icon=") {
                entry.push_str(&format!("Icon={named}\n"));
                continue;
            }
            entry.push_str(line);
            entry.push('\n');
            if line == "[Desktop Entry]" {
                entry.push_str(MARK);
                entry.push('\n');
                entry.push_str("X-Orbit-Flatpak=true\n")
            }
        }
        if put(&dest, &entry)? || changed {
            count += 1
        }
    }
    for f in fs::read_dir(apps()).into_iter().flatten().flatten() {
        let file = f.path();
        if file.is_symlink()
            || !file.is_file()
            || export.join("applications").join(f.file_name()).exists()
        {
            continue;
        }
        if let Ok(old) = fs::read_to_string(&file) {
            if old.lines().any(|l| l == MARK) && field(&old, "X-Orbit-Flatpak") == Some("true") {
                fs::remove_file(file)?;
                count += 1
            }
        }
    }
    Ok(count)
}
fn read_asset(path: &Path, member: &str, max: u64) -> Option<Vec<u8>> {
    let mut proc = Command::new("timeout")
        .args(["12", "7z", "x", "-so", "-spd", "--"])
        .arg(path)
        .arg(member)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut bytes = vec![];
    let read = proc.stdout.take()?.take(max + 1).read_to_end(&mut bytes);
    if read.is_err() || bytes.len() as u64 > max {
        let _ = proc.kill();
    }
    let ok = proc.wait().ok()?.success();
    (ok && !bytes.is_empty() && bytes.len() as u64 <= max).then_some(bytes)
}
fn listing(path: &Path) -> Vec<String> {
    let Ok(out) = Command::new("timeout")
        .args(["10", "7z", "l", "-ba", "--"])
        .arg(path)
        .output()
    else {
        return vec![];
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|s| s.split_whitespace().last())
        .filter(|s| s.starts_with("usr/share/") && !s.contains("..") && s.split('/').all(valid))
        .map(String::from)
        .collect()
}
fn key(path: &Path) -> String {
    format!(
        "orbit-appimage-{}",
        glib::compute_checksum_for_data(
            glib::ChecksumType::Sha256,
            path.as_os_str().as_encoded_bytes()
        )
        .unwrap()
    )
}
fn exec(path: &Path) -> Option<String> {
    let s = path.to_str()?;
    if !path.is_absolute() || s.contains(char::is_control) {
        return None;
    }
    let mut out = String::from("\"");
    for c in s.chars() {
        if matches!(c, '"' | '$' | '\\' | '`') {
            out.push('\\')
        }
        if c == '%' {
            out.push('%')
        }
        out.push(c)
    }
    out.push('"');
    Some(out.replace('\\', "\\\\"))
}
pub fn appimage(path: &Path) -> io::Result<bool> {
    if path.is_symlink()
        || !downloads::matches_file(path, "AppImage")
        || Path::new("/.flatpak-info").exists()
    {
        return Ok(false);
    }
    let Some(command) = exec(path) else {
        return Ok(false);
    };
    let id = key(path);
    let launcher = apps().join(format!("{id}.desktop"));
    for f in fs::read_dir(apps()).into_iter().flatten().flatten() {
        if f.path() == launcher || f.path().extension().and_then(|s| s.to_str()) != Some("desktop")
        {
            continue;
        }
        if let Ok(src) = fs::read_to_string(f.path()) {
            if field(&src, "Exec").is_some_and(|s| s == command || s == path.to_string_lossy()) {
                return Ok(false);
            }
        }
    }
    let files = listing(path);
    let metadata = files
        .iter()
        .find(|s| s.starts_with("usr/share/applications/") && s.ends_with(".desktop"))
        .and_then(|s| read_asset(path, s, 65536))
        .and_then(|b| String::from_utf8(b).ok())
        .unwrap_or_default();
    let name = field(&metadata, "Name")
        .unwrap_or_else(|| path.file_stem().unwrap().to_str().unwrap_or("AppImage"))
        .replace('\\', "\\\\");
    let mut icon = String::from("application-x-executable");
    if let Some(base) = field(&metadata, "Icon").filter(|s| valid(s)) {
        for size in [256, 128, 512, 64, 48] {
            let member = format!("usr/share/icons/hicolor/{size}x{size}/apps/{base}.png");
            if !files.contains(&member) {
                continue;
            }
            if let Some(bytes) =
                read_asset(path, &member, 4194304).filter(|s| s.starts_with(b"\x89PNG\r\n\x1a\n"))
            {
                let pic = glib::user_data_dir().join(format!("orbit-store/icons/{id}.png"));
                fs::create_dir_all(pic.parent().unwrap())?;
                glib::file_set_contents(&pic, &bytes).map_err(io::Error::other)?;
                icon = pic.display().to_string();
                break;
            }
        }
    }
    let category = field(&metadata, "Categories")
        .and_then(|s| {
            s.split(';').find(|s| {
                matches!(
                    *s,
                    "Development"
                        | "AudioVideo"
                        | "Network"
                        | "Graphics"
                        | "Game"
                        | "Office"
                        | "Education"
                        | "System"
                )
            })
        })
        .unwrap_or("Utility");
    let mut entry=format!("[Desktop Entry]\nType=Application\nName={name}\nExec={command}\nIcon={icon}\nCategories={category};\nTerminal=false\n{MARK}\n");
    if let Some(wm) = field(&metadata, "StartupWMClass").filter(|s| valid(s)) {
        entry.push_str(&format!("StartupWMClass={wm}\n"))
    }
    put(&launcher, &entry)
}
pub fn remove(path: &Path) {
    let id = key(path);
    let file = apps().join(format!("{id}.desktop"));
    if fs::read_to_string(&file).is_ok_and(|s| s.lines().any(|l| l == MARK)) {
        let _ = fs::remove_file(file);
        let _ = fs::remove_file(glib::user_data_dir().join(format!("orbit-store/icons/{id}.png")));
        task(refresh, |_| {})
    }
}
pub fn refresh() {
    let icons = glib::user_data_dir().join("icons/hicolor");
    if icons.is_dir() && exists("gtk-update-icon-cache") {
        let _ = Command::new("gtk-update-icon-cache")
            .args(["-f", "-t"])
            .arg(icons)
            .output();
    }
    if exists("update-desktop-database") {
        let _ = Command::new("update-desktop-database").arg(apps()).output();
    }
    if exists("kbuildsycoca6") {
        let _ = Command::new("kbuildsycoca6")
            .arg("--noincremental")
            .output();
    }
}
pub fn sync() -> io::Result<usize> {
    if Path::new("/.flatpak-info").exists() {
        return Ok(0);
    }
    let mut count = flatpaks()?;
    for f in fs::read_dir(downloads::folder("AppImage"))
        .into_iter()
        .flatten()
        .flatten()
    {
        if f.path()
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("appimage"))
            && appimage(&f.path())?
        {
            count += 1
        }
    }
    refresh();
    Ok(count)
}
pub fn repair(p: &Panel) {
    if Path::new("/.flatpak-info").exists() {
        return;
    }
    let b = Button::with_label(tr("Восстановить ярлыки в меню приложений"));
    b.connect_clicked(|b| {
        b.set_sensitive(false);
        b.set_label(tr("Проверка…"));
        let b = b.clone();
        task(sync, move |res| {
            inventory::reset();
            b.set_sensitive(true);
            match res {
                Ok(0) => b.set_label(tr("Ярлыки и значки уже актуальны")),
                Ok(n) => b.set_label(&format!("{} · {n}", tr("Ярлыки обновлены"))),
                Err(e) => b.set_label(&e.to_string()),
            }
        })
    });
    p.append(&b)
}
pub fn after_job(flat: bool) {
    task(
        move || {
            if flat {
                let _ = flatpaks();
            }
            refresh()
        },
        |_| {},
    )
}
#[test]
fn safe_exec() {
    assert!(exec(Path::new("/tmp/test\nExec=x")).is_none());
    assert_eq!(
        exec(Path::new("/tmp/Test 10%.AppImage")).unwrap(),
        "\"/tmp/Test 10%%.AppImage\""
    )
}
