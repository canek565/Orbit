use super::*;
use std::path::Path;
fn format(path: &Path) -> Result<bool, String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = [0; 64];
    f.read_exact(&mut h).map_err(|e| e.to_string())?;
    if path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("msi"))
    {
        if h[..8] == [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1] {
            return Ok(true);
        }
    } else if path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("exe"))
        && h.starts_with(b"MZ")
    {
        let pos = u32::from_le_bytes(h[60..64].try_into().unwrap());
        let mut sig = [0; 4];
        f.seek(SeekFrom::Start(pos.into()))
            .and_then(|_| f.read_exact(&mut sig))
            .map_err(|e| e.to_string())?;
        if &sig == b"PE\0\0" {
            return Ok(false);
        }
    }
    Err("Неверный формат EXE / MSI".into())
}
use crate::safety::verify;
fn args(path: &Path, msi: bool) -> Vec<String> {
    let mut args = vec!["wine".to_string()];
    if msi {
        args.extend(["msiexec".into(), "/i".into()])
    }
    args.push(path.to_string_lossy().into_owned());
    args
}
pub fn prepare(job: &[String]) -> Result<Command, String> {
    let path = Path::new(&job[3]);
    let msi = format(path)?;
    verify(path, &job[2])?;
    let prefix = glib::user_data_dir().join("orbit-store/wine").join(&job[1]);
    fs::create_dir_all(&prefix).map_err(|e| e.to_string())?;
    let a = args(path, msi);
    let mut cmd = Command::new("wine");
    cmd.env("WINEPREFIX", prefix).args(&a[1..]);
    Ok(cmd)
}
pub fn offer(p: &Panel, repo: &str, name: &str, url: &str, a: &Value) {
    if !github::repository(repo)
        || name.contains(['/', '\\', ':'])
        || name.starts_with('.')
        || name.contains(char::is_control)
    {
        return;
    }
    let digest = a["digest"].as_str().unwrap_or("").to_string();
    let size = a["size"].as_u64();
    let id = a["id"]
        .as_u64()
        .map(|n| n.to_string())
        .unwrap_or_else(|| glib::uuid_string_random().to_string());
    let dest = downloads::folder("Orbit")
        .join("Windows")
        .join(repo)
        .join(id)
        .join(name);
    let row = Panel::new(Horizontal, 8);
    let l = label(name, "strong");
    l.set_max_width_chars(32);
    l.set_wrap(true);
    l.set_wrap_mode(gtk::pango::WrapMode::Char);
    l.set_hexpand(true);
    row.append(&l);
    let raw = Button::with_label(tr(if dest.exists() {
        "Открыть папку"
    } else {
        "Скачать"
    }));
    raw.set_tooltip_text(Some(url));
    let raw_digest = digest.clone();
    let file = dest.clone();
    let src = url.to_string();
    raw.connect_clicked(move |b| {
        if file.exists() {
            if let Some(folder) = file.parent() {
                open(&gio::File::for_path(folder).uri())
            }
        } else {
            transfers::enqueue(
                b,
                src.clone(),
                file.clone(),
                size,
                None,
                None,
                raw_digest.clone(),
            )
        }
    });
    row.append(&raw);
    if exists("wine") && !Path::new("/.flatpak-info").exists() {
        let run = Button::with_label(tr(if dest.exists() {
            "Запустить через Wine"
        } else {
            "Скачать и запустить через Wine"
        }));
        run.add_css_class("primary");
        let job = vec![
            "OrbitWine".into(),
            repo.to_ascii_lowercase(),
            digest,
            dest.to_string_lossy().into_owned(),
        ];
        let src = url.to_string();
        let armed = std::cell::Cell::new(false);
        run.connect_clicked(move |b| {
            if !armed.replace(true) {
                b.set_label(tr("Доверяю файлу · запустить"));
                return;
            }
            armed.set(false);
            b.set_label(tr("Запустить через Wine"));
            if dest.exists() {
                jobs::start(job.clone())
            } else {
                transfers::enqueue(
                    b,
                    src.clone(),
                    dest.clone(),
                    size,
                    Some(job.clone()),
                    None,
                    job[2].clone(),
                )
            }
        });
        row.append(&run);
    } else {
        row.append(&label("Wine · недоступно", "hint"))
    }
    p.append(&row);
}
#[test]
fn formats() {
    let dir = std::env::temp_dir().join(glib::uuid_string_random().as_str());
    fs::create_dir(&dir).unwrap();
    let exe = dir.join("File one.EXE");
    let msi = dir.join("Win.msi");
    let mut sample = [0u8; 80];
    fs::write(&exe, sample).unwrap();
    assert!(format(&exe).is_err());
    sample[..2].copy_from_slice(b"MZ");
    sample[60] = 64;
    sample[64..68].copy_from_slice(b"PE\0\0");
    fs::write(&exe, sample).unwrap();
    assert_eq!(format(&exe), Ok(false));
    let hash = glib::compute_checksum_for_data(glib::ChecksumType::Sha256, &sample).unwrap();
    assert!(verify(&exe, &format!("sha256:{hash}")).is_ok());
    assert!(verify(&exe, "sha256:bad").is_err());
    sample[..8].copy_from_slice(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]);
    fs::write(&msi, sample).unwrap();
    assert_eq!(format(&msi), Ok(true));
    assert_eq!(args(&msi, true)[1..3], ["msiexec", "/i"]);
    assert_eq!(args(&exe, false).len(), 2);
    fs::remove_dir_all(dir).unwrap()
}
#[test]
#[ignore]
fn smoke() {
    let exe = "/usr/lib/wine/x86_64-windows/cmd.exe";
    let out = prepare(&[
        "OrbitWine".into(),
        "orbit-test/command".into(),
        String::new(),
        exe.into(),
    ])
    .unwrap()
    .args(["/c", "echo", "orbit-wine-ok"])
    .env("WINEDLLOVERRIDES", "mscoree,mshtml=")
    .env("WINEDEBUG", "-all")
    .output()
    .unwrap();
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("orbit-wine-ok"),
        "{:?}",
        out.status
    )
}
