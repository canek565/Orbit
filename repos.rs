use super::*;
use std::path::Path;
pub fn rpm() -> Option<&'static str> {
    if !exists("rpm") || Path::new("/run/ostree-booted").exists() {
        return None;
    }
    ["zypper", "dnf"].into_iter().find(|m| exists(m))
}
pub fn rpm_file(path: &Path) -> Option<Vec<String>> {
    if !path.is_absolute() {
        return None;
    }
    Some(command(rpm()?, path.to_str()?))
}
fn command(manager: &str, name: &str) -> Vec<String> {
    ["sudo", manager, "install", name].map(String::from).into()
}
pub fn install(cmd: Vec<String>) -> Button {
    let b = Button::with_label(tr("Установить"));
    b.add_css_class("suggested-action");
    b.set_tooltip_text(Some(&cmd.join(" ")));
    b.set_sensitive(exists("pkexec") && !Path::new("/.flatpak-info").exists());
    b.connect_clicked(move |_| jobs::start(cmd.clone()));
    b
}
fn valid_name(s: &str) -> bool {
    s.len() <= 160
        && s.starts_with(|c: char| c.is_ascii_alphanumeric())
        && s.ends_with(|c: char| c.is_ascii_alphanumeric() || c == '+')
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"+._-".contains(&c))
}
fn parse(manager: &str, text: &str) -> Vec<(String, String)> {
    let mut out = std::collections::BTreeMap::new();
    for line in text.lines() {
        let pair = match manager {
            "snap" => {
                let fields = line.split_whitespace().collect::<Vec<_>>();
                if fields.len() < 5 || fields[0] == "Name" || fields[3] == "classic" {
                    continue;
                }
                Some((fields[0], fields[4..].join(" ")))
            }
            "zypper" => {
                let cols = line.split('|').map(str::trim).collect::<Vec<_>>();
                if cols.len() != 4 || cols[3] != "package" {
                    continue;
                }
                Some((cols[1], cols[2].to_string()))
            }
            "dnf" => line.split_once(" : ").and_then(|(id, d)| {
                let id = id.trim();
                if id.contains(char::is_whitespace) {
                    return None;
                }
                Some((id.rsplit_once('.')?.0, d.to_string()))
            }),
            _ => line.split_once(" - ").map(|(n, d)| (n, d.to_string())),
        };
        if let Some((id, desc)) = pair {
            if valid_name(id) {
                out.insert(id.to_string(), desc);
            }
        }
    }
    out.into_iter().collect()
}
fn lookup(m: &str, q: &str) -> Result<Vec<(String, String)>, String> {
    let literal = q.replace(".", r"\.").replace("+", r"\+");
    let args = match m {
        "snap" => vec!["snap", "find", q],
        "apt" => vec!["apt-cache", "search", "--names-only", &literal],
        "dnf" => vec!["dnf", "-q", "search", q],
        _ => vec![
            "zypper",
            "--non-interactive",
            "--no-refresh",
            "search",
            "-t",
            "package",
            q,
        ],
    };
    let output = Command::new("timeout")
        .arg("45")
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() && !(m == "zypper" && output.status.code() == Some(104)) {
        return Err(format!(
            "{} · {} · {}",
            m,
            output.status,
            String::from_utf8_lossy(&output.stderr)
                .chars()
                .take(220)
                .collect::<String>()
        ));
    }
    Ok(parse(m, &String::from_utf8_lossy(&output.stdout)))
}
fn installed_names(m: &str) -> Result<std::collections::HashSet<String>, String> {
    let out = if m == "apt" {
        maintenance::read("dpkg-query", &["-W", "-f=${db:Status-Status} ${Package}\n"])?
    } else {
        maintenance::read("rpm", &["-qa", "--qf", "%{NAME}\n"])?
    };
    Ok(out
        .lines()
        .filter_map(|s| {
            if m == "apt" {
                s.strip_prefix("installed ")
            } else {
                Some(s)
            }
        })
        .map(String::from)
        .collect())
}
pub fn page(p: &Panel, k: &str, q: &str) {
    let m = match k {
        "Snap" => return snaps::page(p, q),
        "APT" => "apt",
        _ => {
            let Some(m) = rpm() else {
                p.append(&label("RPM · Для установки нужен DNF или Zypper", "hint"));
                return;
            };
            m
        }
    };
    p.append(&label(&format!("{k}  ·  {m}"), "head"));
    let q = q.trim().to_ascii_lowercase();
    let q = if q.is_empty() {
        "firefox".to_owned()
    } else {
        q
    };
    if !valid_name(&q) {
        p.append(&label("Введите имя пакета", "hint"));
        return;
    }
    let status = label(&format!("{}  ·  {q}", tr("Проверка…")), "hint");
    status.set_wrap(true);
    p.append(&status);
    let rows = Panel::new(Vertical, 6);
    p.append(&rows);
    let weak = rows.downgrade();
    glib::timeout_add_local_once(std::time::Duration::from_millis(450), move || {
        if weak.upgrade().is_none() {
            return;
        }
        let term = q.clone();
        task(
            move || lookup(m, &term),
            move |result| {
                let Some(rows) = weak.upgrade() else { return };
                match result {
                    Err(e) => status.set_text(&e),
                    Ok(items) => {
                        status.set_text(&format!("{q}  ·  {}", items.len()));
                        let items = std::rc::Rc::new(items);
                        live_actions::bind(&rows, move |block| {
                            let items = items.clone();
                            let target = block.downgrade();
                            task(
                                move || installed_names(m),
                                move |installed| {
                                    let Some(rows) = target.upgrade() else { return };
                                    if let Err(msg) = &installed {
                                        rows.append(&label(msg, "hint"))
                                    }
                                    for (name, desc) in items.iter() {
                                        let row = Panel::new(Horizontal, 10);
                                        row.add_css_class("card");
                                        pad(&row, 10);
                                        let text = Panel::new(Vertical, 3);
                                        text.set_hexpand(true);
                                        for (s, c) in [(name, "strong"), (desc, "hint")] {
                                            let l = label(s, c);
                                            l.set_ellipsize(gtk::pango::EllipsizeMode::End);
                                            l.set_max_width_chars(58);
                                            text.append(&l)
                                        }
                                        row.append(&text);
                                        if installed.as_ref().is_ok_and(|set| set.contains(name)) {
                                            if m == "apt" {
                                                profiles::deb(&text, name)
                                            } else {
                                                profiles::rpm_package(&text, m, name)
                                            }
                                        } else {
                                            row.append(&install(command(m, name)))
                                        }
                                        rows.append(&row)
                                    }
                                },
                            );
                        });
                    }
                }
            },
        )
    });
}
#[test]
fn catalogs() {
    for (m, line) in [
        ("apt", "firefox - Browser"),
        ("dnf", "firefox.x86_64 : Browser"),
        ("zypper", "i | firefox | Browser | package"),
        ("snap", "firefox 123 mozilla - Browser"),
    ] {
        assert_eq!(parse(m, line), vec![("firefox".into(), "Browser".into())]);
        let args = jobs::prepare(command(m, "firefox"));
        assert_eq!(args[0], "pkexec");
        assert_eq!(args.last().unwrap(), "firefox")
    }
}
#[test]
fn reject_options() {
    for id in ["--help", "../file", "foo;bar", "pkg-", "foo bar", "a*"] {
        assert!(!valid_name(id))
    }
    assert!(parse("snap", "code 123 publisher classic Editor").is_empty());
}
