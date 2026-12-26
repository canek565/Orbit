use super::*;
use std::path::Path;
pub fn verify(path: &Path, digest: &str) -> Result<(), String> {
    if digest.is_empty() {
        return Ok(());
    }
    let hash = digest.strip_prefix("sha256:").ok_or("SHA256")?;
    use std::io::Read;
    let mut sum = glib::Checksum::new(glib::ChecksumType::Sha256).ok_or("SHA256")?;
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut buf = [0; 65536];
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        sum.update(&buf[..n])
    }
    if sum.string().as_deref() != Some(hash) {
        return Err("SHA256 · файл повреждён".into());
    }
    Ok(())
}
use std::io::{self, Error};
fn clam(code: Option<i32>) -> io::Result<&'static str> {
    match code {
        Some(0) => Ok("ClamAV ✓"),
        Some(1) => Err(Error::other(
            "ClamAV · угроза, зашифрованный архив или превышен лимит. Загрузка заблокирована.",
        )),
        _ => Err(Error::other(
            "ClamAV · проверка не завершена. Проверьте базы и повторите загрузку.",
        )),
    }
}
pub fn check(path: &Path, digest: &str) -> io::Result<String> {
    verify(path, digest).map_err(Error::other)?;
    let sha = if digest.is_empty() {
        "SHA256 — нет данных"
    } else {
        "SHA256 ✓"
    };
    let av = if exists("clamscan") {
        let o = Command::new("timeout")
            .args([
                "300",
                "clamscan",
                "--no-summary",
                "--alert-exceeds-max=yes",
                "--alert-encrypted=yes",
                "--scan-archive=yes",
            ])
            .arg(path)
            .output()?;
        clam(o.status.code())?
    } else {
        "ClamAV — не установлен"
    };
    Ok(format!("{sha} · {av}"))
}
fn report(raw: &str) -> (Vec<String>, Vec<String>) {
    let mut section = "";
    let mut lines = Vec::new();
    let mut alerts = Vec::new();
    for l in raw.lines().map(str::trim) {
        if l.starts_with('[') {
            section = l;
            continue;
        }
        let Some((key, value)) = l.split_once('=') else {
            continue;
        };
        if !matches!(
            section,
            "[Context]" | "[Session Bus Policy]" | "[System Bus Policy]"
        ) {
            continue;
        }
        if value.is_empty() {
            continue;
        }
        lines.push(format!(
            "{} · {} = {}",
            section,
            key,
            value.trim_end_matches(';').replace(';', ", ")
        ));
        for v in value
            .split(';')
            .filter(|s| !s.is_empty() && !s.starts_with('!'))
        {
            let path = v.split(':').next().unwrap_or("");
            let reason = match (section, key, v) {
                ("[Context]", "filesystems", _)
                    if matches!(path, "host" | "home" | "host-os" | "host-etc" | "/" | "~") =>
                {
                    "Широкий доступ к файлам"
                }
                ("[Context]", "devices", "all") => "Доступ ко всем устройствам",
                ("[Context]", "sockets", "system-bus" | "session-bus") => {
                    "Полный доступ к шине D-Bus"
                }
                ("[Context]", "sockets", "x11" | "fallback-x11") => "Доступ к X11",
                ("[Session Bus Policy]", "org.freedesktop.Flatpak", "talk") => {
                    "Возможен запуск команд в основной системе"
                }
                _ => continue,
            };
            let s = format!("⚠ {} · {v}", tr(reason));
            if !alerts.contains(&s) {
                alerts.push(s)
            }
        }
    }
    (lines, alerts)
}
fn fetch(id: &str) -> Option<(String, &'static str)> {
    if !valid(id) {
        return None;
    }
    for scope in ["--user", "--system"] {
        if let Some(s) = feeds::output("flatpak", &["info", scope, "--show-permissions", id])
            .filter(|s| !s.trim().is_empty())
        {
            return Some((s, scope));
        }
    }
    let scope = flatpak_setup::scope().ok()??;
    let raw = feeds::output(
        "flatpak",
        &["remote-info", scope, "--show-metadata", "flathub", id],
    )?;
    (!raw.trim().is_empty()).then_some((raw, "Flathub"))
}
pub fn permissions(p: &Panel, id: &'static str) {
    if !exists("flatpak") {
        return;
    }
    let view = gtk::Expander::new(Some(tr("Разрешения Flatpak")));
    let content = Panel::new(Vertical, 6);
    let text = label("", "hint");
    text.set_wrap(true);
    text.set_max_width_chars(80);
    text.set_selectable(true);
    content.append(&text);
    view.set_child(Some(&content));
    let w = view.downgrade();
    view.connect_expanded_notify(move |e| {
        if !e.is_expanded() {
            return;
        }
        text.set_text(tr("Проверка…"));
        let weak = w.clone();
        let l = text.clone();
        task(
            move || fetch(id),
            move |data| {
                let Some(e) = weak.upgrade() else { return };
                let Some((raw, scope)) = data else {
                    l.set_text(tr("Проверка недоступна"));
                    return;
                };
                let (lines, mut alerts) = report(&raw);
                e.set_label(Some(&format!(
                    "{} · {} {}",
                    tr("Разрешения Flatpak"),
                    scope,
                    if alerts.is_empty() { "" } else { "⚠" }
                )));
                if lines.is_empty() {
                    l.set_text(tr("Нет данных о разрешениях"));
                    return;
                }
                alerts.extend(lines);
                l.set_text(&alerts.join("\n"))
            },
        )
    });
    p.append(&view)
}
#[test]
fn permission_report() {
    let (lines,flags)=report("[Context]\nfilesystems=home:ro;!host;xdg-download;\nsockets=wayland;x11;\n[Environment]\nSECRET=value\n[Session Bus Policy]\norg.freedesktop.Flatpak=talk");
    assert_eq!(lines.len(), 3);
    assert_eq!(flags.len(), 3);
    assert!(!lines.join("").contains("SECRET"));
    assert!(report("[Context]\nfilesystems=!home;xdg-pictures;")
        .1
        .is_empty())
}
#[test]
fn scan_codes() {
    assert!(clam(Some(0)).is_ok());
    for code in [None, Some(1), Some(2), Some(124)] {
        assert!(clam(code).is_err())
    }
}
#[test]
#[ignore]
fn live_scan() {
    assert!(check(Path::new("README.md"), "")
        .unwrap()
        .contains("ClamAV ✓"))
}
fn operations(source: &str) -> Vec<String> {
    let mut flags = vec![];
    for (i, line) in source.lines().enumerate() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let words: Vec<_> = line
            .split(|c: char| c.is_ascii_whitespace() || "()|;&".contains(c))
            .collect();
        for (flag, hit) in [
            (
                "Права администратора",
                words.iter().any(|w| matches!(*w, "sudo" | "su" | "pkexec")),
            ),
            (
                "Внешняя загрузка",
                words.iter().any(|w| matches!(*w, "wget" | "curl")),
            ),
            (
                "Выполнение команды из строки",
                words.contains(&"eval") || line.contains("bash -c") || line.contains("sh -c"),
            ),
            ("Пропуск проверки суммы", line.contains("SKIP")),
            (
                "Доступ к домашней папке",
                line.contains("$HOME") || line.contains("${HOME}") || line.contains("~/"),
            ),
            ("Изменение служб", words.contains(&"systemctl")),
            ("Скрипт установки", line.starts_with("install=")),
        ] {
            if hit {
                flags.push(format!("⚠ {} · {}", i + 1, tr(flag)))
            }
        }
        if flags.len() >= 32 {
            break;
        }
    }
    flags
}
fn fetch_recipe(name: &str) -> Option<String> {
    if !valid(name) {
        return None;
    }
    let v = json(&format!(
        "https://aur.archlinux.org/rpc/v5/info?arg%5B%5D={name}"
    ));
    let base = v["results"][0]["PackageBase"].as_str().unwrap_or(name);
    if !valid(base) {
        return None;
    }
    let data = get(&format!(
        "https://aur.archlinux.org/cgit/aur.git/plain/PKGBUILD?h={base}"
    ))?;
    if data.len() > 262144 || data.contains(&0) {
        return None;
    }
    let s = String::from_utf8(data).ok()?;
    (s.contains("pkgname=") && !s.trim_start().starts_with('<')).then_some(s)
}
pub fn recipe(p: &Panel, name: &'static str) {
    let exp = gtk::Expander::new(Some(tr("Анализ PKGBUILD")));
    let panel = Panel::new(Vertical, 8);
    let note = label("", "hint");
    note.set_wrap(true);
    panel.append(&note);
    let contents = gtk::TextView::builder()
        .editable(false)
        .monospace(true)
        .cursor_visible(false)
        .build();
    let scroll = gtk::ScrolledWindow::builder()
        .min_content_height(240)
        .child(&contents)
        .build();
    panel.append(&scroll);
    exp.set_child(Some(&panel));
    exp.connect_expanded_notify(move |e| {
        if !e.is_expanded() || contents.buffer().char_count() > 0 {
            return;
        }
        note.set_text(tr("Проверка…"));
        scroll.set_visible(false);
        let n = note.clone();
        let s = scroll.clone();
        let buf = contents.buffer();
        task(
            move || fetch_recipe(name),
            move |result| {
                let Some(code) = result else {
                    n.set_text(tr("Проверка недоступна"));
                    return;
                };
                let mut flags = operations(&code);
                flags.insert(
                    0,
                    tr("Поиск по тексту без запуска скрипта. Изучите рецепт перед установкой.")
                        .to_string(),
                );
                n.set_text(&flags.join("\n"));
                let lines = code
                    .lines()
                    .enumerate()
                    .map(|(i, line)| format!("{:4}  {line}", i + 1))
                    .collect::<Vec<_>>()
                    .join("\n");
                buf.set_text(&lines);
                s.set_visible(true)
            },
        )
    });
    p.append(&exp)
}
#[test]
fn recipe_lines() {
    let hits = operations(
        "# curl\npkgname=test\nsha256sums=('SKIP')\ninstall=test.install\n  curl -o archive",
    );
    assert_eq!(hits.len(), 3);
    assert!(hits[0].contains("3 ·"));
    assert!(hits[2].contains("5 ·"))
}
#[test]
#[ignore]
fn installed_permissions() {
    let (s, _) = fetch("io.github.canek565.Vido").unwrap();
    let (lines, flags) = report(&s);
    assert!(!lines.is_empty());
    println!("{} permissions, {} notes", lines.len(), flags.len());
}
