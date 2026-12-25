use super::*;
use std::path::Path;
const NAME: &str = "orbit-debian-13";
pub fn native() -> bool {
    exists("apt") && exists("dpkg") && Path::new("/etc/debian_version").exists()
}
fn setup() -> Option<Vec<&'static str>> {
    if exists("pacman") {
        Some(vec![
            "sudo",
            "pacman",
            "-S",
            "--needed",
            "distrobox",
            "podman",
        ])
    } else if exists("dnf") {
        Some(vec!["sudo", "dnf", "install", "distrobox", "podman"])
    } else if exists("zypper") {
        Some(vec!["sudo", "zypper", "install", "distrobox", "podman"])
    } else if exists("apk") {
        Some(vec!["sudo", "apk", "add", "distrobox", "podman"])
    } else {
        None
    }
}
pub fn notice(p: &Panel) {
    let hint=label("Выберите «Найти и установить». Orbit проверит имя пакета, доступные источники и зависимости.","hint");
    hint.set_wrap(true);
    p.append(&hint);
}
pub fn command(path: &Path) -> Option<Vec<String>> {
    if native() {
        return Some(vec![
            "sudo".into(),
            "apt".into(),
            "install".into(),
            path.to_str()?.to_string(),
        ]);
    }
    if !exists("podman") || !exists("distrobox") {
        return None;
    }
    Some(vec![
        std::env::current_exe().ok()?.to_str()?.into(),
        "--install-deb".into(),
        path.to_str()?.into(),
    ])
}
fn run(program: &str, args: &[&str]) -> Result<(), String> {
    let mut cmd = vec![program.to_string()];
    cmd.extend(args.iter().map(|s| s.to_string()));
    if std::env::var_os("ORBIT_GUI").is_some() {
        cmd = jobs::prepare(cmd)
    }
    let status = Command::new(&cmd[0])
        .args(&cmd[1..])
        .env("DBX_CONTAINER_MANAGER", "podman")
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} · {status}"))
    }
}
fn enter(args: &[&str]) -> Result<(), String> {
    let mut cmd = vec!["enter", "--name", NAME, "--"];
    cmd.extend_from_slice(args);
    run("distrobox", &cmd)
}
pub fn install(path: &Path) -> Result<(), String> {
    if !downloads::matches_file(path, "DEB")
        || !path.starts_with(downloads::folder("DEB"))
        || path.is_symlink()
    {
        return Err("Неверный файл DEB".into());
    }
    let meta = metadata(path).ok_or("Не удалось прочитать DEB")?;
    if meta.kernel {
        return Err("Нужен модуль ядра хоста".into());
    }
    if !exists("podman") || !exists("distrobox") {
        let args = setup().ok_or("Нужны Distrobox и Podman")?;
        run(args[0], &args[1..])?;
    }
    let exists = Command::new("podman")
        .args(["container", "exists", NAME])
        .status()
        .map_err(|e| e.to_string())?;
    match exists.code() {
        Some(0) => {}
        Some(1) => {
            println!("Подготовка Debian 13 в Distrobox…");
            run(
                "distrobox",
                &[
                    "create",
                    "--name",
                    NAME,
                    "--image",
                    "docker.io/library/debian:13",
                    "--yes",
                ],
            )?
        }
        _ => return Err("Podman недоступен".into()),
    }
    let safe = downloads::folder("DEB").join(format!("orbit-{}.deb", glib::uuid_string_random()));
    fs::hard_link(path, &safe).map_err(|e| e.to_string())?;
    let r = (|| {
        let file = safe.to_str().ok_or("Неверный путь")?;
        enter(&["sudo", "apt-get", "update"])?;
        enter(&["sudo", "apt", "-y", "install", file])?;
        // Only export launchers belonging to the package just installed.
        enter(&[
            "sh",
            "-c",
            r#"pkg=$(dpkg-deb -f "$1" Package) || exit 1
 dpkg-query -L "$pkg" | while IFS= read -r desktop; do
 case "$desktop" in /usr/share/applications/*.desktop) distrobox-export --app "$desktop" ;; esac
 done"#,
            "orbit",
            file,
        ])
    })();
    let _ = fs::remove_file(safe);
    r
}

#[derive(Debug)]
struct Metadata {
    name: String,
    version: String,
    arch: String,
    kernel: bool,
}
fn parse(text: &str) -> Option<Metadata> {
    let field = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(key))
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let name = field("Package:");
    if !valid(&name)
        || name.len() < 2
        || !name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"+.-".contains(&c))
    {
        return None;
    }
    let deps = format!("{name} {} {}", field("Depends:"), field("Pre-Depends:"));
    let kernel = deps.contains("dkms")
        || deps.contains("linux-headers")
        || name.starts_with("linux-image-")
        || name.starts_with("linux-modules-");
    Some(Metadata {
        name,
        version: field("Version:"),
        arch: field("Architecture:"),
        kernel,
    })
}
fn metadata(path: &Path) -> Option<Metadata> {
    if !path.is_file() || path.is_symlink() {
        return None;
    }
    if exists("dpkg-deb") {
        if let Ok(o) = Command::new("dpkg-deb").arg("--field").arg(path).output() {
            if o.status.success() {
                return parse(&String::from_utf8_lossy(&o.stdout));
            }
        }
    }
    use std::io::Read;
    use std::process::Stdio;
    let mut outer = Command::new("bsdtar")
        .arg("-xOf")
        .arg(path)
        .arg("control.tar*")
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let mut child = Command::new("bsdtar")
        .args(["-xOf", "-", "*control"])
        .stdin(outer.stdout.take()?)
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let mut data = Vec::new();
    child
        .stdout
        .take()?
        .take(524289)
        .read_to_end(&mut data)
        .ok()?;
    let ok = child.wait().ok()?.success();
    let _ = outer.wait();
    if !ok || data.len() > 524288 {
        return None;
    }
    parse(std::str::from_utf8(&data).ok()?)
}
fn candidates(name: &str) -> Vec<String> {
    let mut v = vec![name.to_string()];
    for suffix in ["-stable", "-desktop", "-bin", "-amd64", "-linux"] {
        if let Some(base) = name.strip_suffix(suffix).filter(|s| valid(s)) {
            v.push(base.into())
        }
    }
    v
}
fn aur_matches(name: &str) -> Option<Vec<(String, String)>> {
    let mut options = vec![];
    for base in candidates(name) {
        options.push(base.clone());
        if !base.ends_with("-bin") {
            options.push(format!("{base}-bin"))
        }
    }
    let params = options
        .iter()
        .map(|x| format!("arg%5B%5D={}", x.replace('+', "%2B")))
        .collect::<Vec<_>>()
        .join("&");
    let data = json(&format!("https://aur.archlinux.org/rpc/v5/info?{params}"));
    let rows = data["results"].as_array()?;
    Some(
        options
            .into_iter()
            .filter_map(|pkg| {
                let r = rows.iter().find(|r| r["Name"] == pkg)?;
                Some((pkg, r["Version"].as_str()?.into()))
            })
            .collect(),
    )
}
fn native_package(name: &str) -> Option<Vec<String>> {
    let (program, params, install) = if exists("pacman") {
        (
            "pacman",
            vec!["-Si"],
            vec!["sudo", "pacman", "-S", "--needed"],
        )
    } else if exists("dnf") {
        (
            "dnf",
            vec!["--cacheonly", "info"],
            vec!["sudo", "dnf", "install"],
        )
    } else if exists("zypper") {
        (
            "zypper",
            vec!["--no-refresh", "info"],
            vec!["sudo", "zypper", "install"],
        )
    } else {
        return None;
    };
    for pkg in candidates(name) {
        if Command::new(program)
            .args(&params)
            .arg(&pkg)
            .output()
            .is_ok_and(|o| o.status.success() && !o.stdout.is_empty())
        {
            let mut cmd: Vec<_> = install.iter().map(|s| s.to_string()).collect();
            cmd.push(pkg);
            return Some(cmd);
        }
    }
    None
}
fn add_action(p: &Panel, label_text: &str, cmd: Vec<String>) {
    let tip = cmd.join(" ");
    let b = terminal_owned(cmd);
    b.set_label(label_text);
    b.set_tooltip_text(Some(&tip));
    b.set_halign(gtk::Align::Start);
    p.append(&b)
}
fn search(p: &Panel, path: PathBuf) {
    while let Some(c) = p.first_child() {
        p.remove(&c)
    }
    let msg = label("Ищу подходящий пакет…", "hint");
    msg.set_wrap(true);
    p.append(&msg);
    let weak = p.downgrade();
    task(
        move || {
            let m = metadata(&path)?;
            let system = if native() {
                None
            } else {
                native_package(&m.name)
            };
            let aur = if exists("pacman") {
                aur_matches(&m.name)
            } else {
                Some(vec![])
            };
            Some((path, m, system, aur))
        },
        move |r| {
            let Some(p) = weak.upgrade() else { return };
            let Some((path, m, system, aur)) = r else {
                msg.set_text("Не удалось прочитать метаданные DEB. Проверьте файл и наличие bsdtar или dpkg-deb.");
                return;
            };
            msg.set_text(&format!(
                "{}   ·   {}   ·   {}   ·   {}",
                m.name,
                m.version,
                m.arch,
                distro()
            ));
            let mut matched = false;
            if native() {
                if let Some(cmd) = command(&path) {
                    add_action(&p, "Установить DEB и зависимости через APT", cmd);
                    matched = true
                }
            }
            if let Some(cmd) = system {
                add_action(
                    &p,
                    &format!(
                        "Скачать и установить   ·   {}   ·   {}",
                        cmd[1],
                        cmd.last().unwrap()
                    ),
                    cmd,
                );
                matched = true
            }
            if let Some(rows) = aur {
                for (name, version) in rows {
                    matched = true;
                    let h = Panel::new(Horizontal, 10);
                    h.append(&link(
                        &format!("AUR   ·   {name}   {version}   ↗"),
                        format!("https://aur.archlinux.org/packages/{name}"),
                    ));
                    if exists("yay") || exists("paru") {
                        if let Ok(exe) = std::env::current_exe() {
                            add_action(
                                &h,
                                "Проверить и установить",
                                vec![exe.display().to_string(), "--aur-deb".into(), name.clone()],
                            );
                        }
                    } else {
                        h.append(&label("Требуется paru или yay", "hint"))
                    }
                    p.append(&h);
                    if version.rsplit_once('-').map(|x| x.0).unwrap_or(&version) != m.version {
                        let note=label(&format!("Версии различаются. Будет загружен пакет AUR {version}, локальный DEB {} останется на диске.",m.version),"hint");
                        note.set_wrap(true);
                        p.append(&note)
                    }
                }
            } else {
                p.append(&label("AUR недоступен. Повторите поиск позже.", "hint"))
            }
            if exists("flatpak") && !m.kernel {
                for a in extended()
                    .iter()
                    .filter(|a| {
                        !a.flat.is_empty()
                            && (a.exe == m.name
                                || a.flat
                                    .rsplit('.')
                                    .next()
                                    .is_some_and(|s| s.eq_ignore_ascii_case(&m.name))
                                || a.name.eq_ignore_ascii_case(&m.name))
                    })
                    .take(3)
                {
                    matched = true;
                    add_action(
                        &p,
                        &format!("Установить   ·   Flatpak   ·   {}", a.flat),
                        vec![
                            "flatpak".into(),
                            "install".into(),
                            "flathub".into(),
                            a.flat.into(),
                        ],
                    )
                }
            }
            if !native() && m.kernel {
                let note = label(
                    "Нужен модуль ядра хоста. Установка в Distrobox не подходит.",
                    "hint",
                );
                note.set_wrap(true);
                p.append(&note)
            }
            if !native() && !m.kernel && !Path::new("/.flatpak-info").exists() {
                if let Some(cmd) = command(&path) {
                    add_action(&p, "Установить этот DEB в Debian", cmd);
                    matched = true
                } else if setup().is_some() {
                    if let Ok(exe) = std::env::current_exe() {
                        add_action(
                            &p,
                            "Настроить Distrobox и установить DEB",
                            vec![
                                exe.display().to_string(),
                                "--install-deb".into(),
                                path.display().to_string(),
                            ],
                        );
                        matched = true
                    }
                }
            }
            if !matched {
                p.append(&label("Совместимый вариант пока не найден.", "hint"))
            }
        },
    );
}
pub fn actions(row: &Panel, group: &Panel, path: PathBuf) {
    let options = Panel::new(Vertical, 8);
    options.set_visible(false);
    group.append(&options);
    let b = Button::with_label("Найти и установить");
    b.add_css_class("primary");
    b.connect_clicked(move |b| {
        if options.is_visible() {
            options.set_visible(false);
            b.set_label("Найти и установить")
        } else {
            options.set_visible(true);
            b.set_label("Скрыть");
            search(&options, path.clone())
        }
    });
    row.append(&b)
}
pub fn aur_install(name: &str) -> Result<(), String> {
    if !valid(name) || !exists("pacman") {
        return Err("Недопустимый пакет AUR".into());
    }
    println!("Источник: https://aur.archlinux.org/packages/{name}\nПроверка касается только архива рецепта. Изучите PKGBUILD до установки.");
    if !exists("clamscan") {
        println!("Для проверки нужен ClamAV.");
        run("sudo", &["pacman", "-S", "--needed", "clamav"])?;
    }
    if !["daily.cvd", "daily.cld"]
        .iter()
        .any(|s| Path::new("/var/lib/clamav").join(s).exists())
    {
        run("sudo", &["freshclam"])?
    }
    println!("Проверка архива через ClamAV…");
    let (ok, msg) = scan(name);
    if !ok {
        return Err(msg);
    }
    println!("{msg}");
    println!("Загрузка пакетов AUR…");
    run(
        if exists("yay") { "yay" } else { "paru" },
        &["-S", "--needed", name],
    )
}
#[test]
fn parse_deb_fields() {
    let info =
        parse("Package: sample-test\nVersion: 1.2\nArchitecture: amd64\nDepends: module-dkms")
            .unwrap();
    assert!(info.kernel);
    assert_eq!(info.name, "sample-test");
    assert!(parse("Package: --unsafe").is_none());
    assert!(parse("Package: app; other").is_none());
}
#[test]
#[ignore]
fn real_package() {
    let path = downloads::folder("DEB").join("iriunwebcam-2.9.4.deb");
    let m = metadata(&path).unwrap();
    assert!(m.kernel);
    let hits = aur_matches(&m.name).unwrap();
    println!("{m:?} {hits:?}");
    assert!(hits.iter().any(|(n, _)| n == "iriunwebcam-bin"));
}
