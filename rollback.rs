use super::*;
use std::{
    io::{self, Error},
    os::unix::fs::PermissionsExt,
    path::Path,
};
fn bin() -> PathBuf {
    glib::home_dir().join(".local/bin/orbit-store")
}
fn folder() -> PathBuf {
    glib::user_data_dir().join("orbit-store/backups")
}
fn hash(data: &[u8]) -> String {
    glib::compute_checksum_for_data(glib::ChecksumType::Sha256, data)
        .unwrap()
        .to_string()
}
fn key(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())
}
fn history(dir: &Path) -> Vec<(String, String)> {
    let entries: Vec<(String, String)> = fs::read(dir.join("versions.json"))
        .ok()
        .and_then(|s| serde_json::from_slice(&s).ok())
        .unwrap_or_default();
    entries.into_iter().filter(|(k, _)| key(k)).collect()
}
fn replace(dir: &Path, target: &Path, data: &[u8], version: &str) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let lock = fs::File::create(dir.join("lock"))?;
    lock.try_lock().map_err(Error::other)?;
    let mut entries = history(dir);
    let new = hash(data);
    if target.try_exists()? {
        let old = fs::read(target)?;
        let id = hash(&old);
        if id == new {
            return Ok(());
        }
        let name = entries
            .iter()
            .find(|(k, _)| k == &id)
            .map(|r| r.1.clone())
            .unwrap_or_else(|| "Orbit".into());
        glib::file_set_contents(dir.join(&id), &old).map_err(Error::other)?;
        entries.retain(|(k, _)| k != &id && k != &new);
        entries.insert(0, (id, name));
    }
    entries.retain(|(k, _)| k != &new && dir.join(k).is_file());
    entries.insert(0, (new.clone(), version.to_string()));
    let tmp = target.with_file_name(format!("orbit-{}", glib::uuid_string_random()));
    let result = (|| {
        use std::io::Write;
        let mut file = fs::File::create_new(&tmp)?;
        file.write_all(data)?;
        file.set_permissions(fs::Permissions::from_mode(0o755))?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, target)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
        return result;
    }
    let expired = entries.split_off(entries.len().min(3));
    glib::file_set_contents(dir.join("versions.json"), &serde_json::to_vec(&entries)?)
        .map_err(Error::other)?;
    for (k, _) in expired.into_iter().chain([(new, String::new())]) {
        let _ = fs::remove_file(dir.join(k));
    }
    Ok(())
}
pub fn install(path: &Path) -> io::Result<()> {
    replace(&folder(), &bin(), &fs::read(path)?, VERSION)
}
fn restore(dir: &Path, target: &Path, id: &str, v: &str) -> io::Result<()> {
    if !key(id) {
        return Err(Error::other("SHA256"));
    }
    let data = fs::read(dir.join(id))?;
    if hash(&data) != id {
        return Err(Error::other("SHA256"));
    }
    replace(dir, target, &data, v)
}
fn local() -> bool {
    std::env::current_exe().ok().as_ref() == Some(&bin())
}
pub fn settings(panel: &Panel) {
    if !local() {
        return;
    }
    let entries = history(&folder());
    let view = gtk::Expander::new(Some(tr("Предыдущие сборки Orbit")));
    let list = Panel::new(Vertical, 8);
    let hint = label(
        "Сохраняются две предыдущие сборки. После отката перезапустите Orbit.",
        "hint",
    );
    hint.set_wrap(true);
    list.append(&hint);
    for (id, v) in entries.into_iter().skip(1).take(2) {
        let row = Panel::new(Horizontal, 8);
        let date = fs::metadata(folder().join(&id))
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .and_then(|t| glib::DateTime::from_unix_local(t.as_secs() as i64).ok())
            .and_then(|d| d.format("%d.%m.%Y %H:%M").ok())
            .unwrap_or_default();
        let l = label(&format!("{}  ·  {}  ·  {}", v, date, &id[..8]), "strong");
        l.set_hexpand(true);
        row.append(&l);
        let b = Button::with_label(tr("Откатиться"));
        let armed = std::cell::Cell::new(false);
        let weak = list.downgrade();
        b.connect_clicked(move |b| {
            if !armed.replace(true) {
                b.set_label(tr("Подтвердить"));
                return;
            }
            match restore(&folder(), &bin(), &id, &v) {
                Ok(()) => {
                    if let Some(p) = weak.upgrade() {
                        p.set_sensitive(false)
                    }
                    b.set_label(tr("Перезапустите Orbit"))
                }
                Err(e) => b.set_label(&e.to_string()),
            }
        });
        row.append(&b);
        list.append(&row)
    }
    view.set_child(Some(&list));
    panel.append(&view);
}
pub fn offer(p: &Panel, release: &Value) {
    if !local() || std::env::consts::ARCH != "x86_64" {
        return;
    }
    let Some(tag) = release["tag_name"].as_str() else {
        return;
    };
    let url = format!("https://github.com/canek565/Orbit/releases/download/{tag}/orbit-store");
    let Some(digest) = release["assets"]
        .as_array()
        .and_then(|a| a.iter().find(|v| v["browser_download_url"] == url))
        .and_then(|a| a["digest"].as_str())
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|s| key(s))
    else {
        return;
    };
    let digest = digest.to_owned();
    let tag = tag.to_string();
    let b = Button::with_label(&format!("{} · Orbit {tag}", tr("Скачать и установить")));
    b.add_css_class("primary");
    b.connect_clicked(move |b| {
        let url = url.clone();
        let digest = digest.clone();
        let tag = tag.clone();
        b.set_sensitive(false);
        b.set_label(tr("Проверка…"));
        let b = b.clone();
        task(
            move || {
                let bytes = get(&url).ok_or(Error::other("GitHub"))?;
                if hash(&bytes) != digest
                    || bytes.get(..6) != Some(b"\x7fELF\x02\x01")
                    || bytes.get(18..20) != Some(&[62, 0])
                {
                    return Err(Error::other("SHA256 / ELF"));
                }
                replace(&folder(), &bin(), &bytes, &tag)
            },
            move |r| match r {
                Ok(()) => b.set_label(tr("Перезапустите Orbit")),
                Err(e) => {
                    b.set_label(&e.to_string());
                    b.set_sensitive(true)
                }
            },
        )
    });
    p.append(&b);
}
#[test]
fn rotation() {
    let root = std::env::temp_dir().join(glib::uuid_string_random().as_str());
    let dir = root.join("history");
    let target = root.join("app");
    for v in ["1", "2", "3", "4", "4"] {
        replace(&dir, &target, v.as_bytes(), v).unwrap()
    }
    assert_eq!(history(&dir).len(), 3);
    assert!(!dir.join(hash(b"1")).exists());
    restore(&dir, &target, &hash(b"2"), "2").unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"2");
    assert_eq!(history(&dir)[1].1, "4");
    fs::write(dir.join(hash(b"4")), b"oops").unwrap();
    assert!(restore(&dir, &target, &hash(b"4"), "4").is_err());
    assert_eq!(fs::read(&target).unwrap(), b"2");
    fs::remove_dir_all(root).unwrap()
}
