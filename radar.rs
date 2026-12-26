use super::*;
use semver::Version;
use std::cell::RefCell;
const REPO: &str = "canek565/DriverRadar";
#[derive(Default)]
struct Check {
    busy: bool,
    stale: bool,
    data: Option<Value>,
    notified: Option<Version>,
    panels: Vec<glib::WeakRef<Panel>>,
    badge: Option<glib::WeakRef<Label>>,
}
thread_local! {static STATE:RefCell<Check>=RefCell::default();}
fn script() -> Option<PathBuf> {
    let d = gio::DesktopAppInfo::new("DriverRadar.desktop")
        .or_else(|| gio::DesktopAppInfo::new("io.local.DriverRadar.desktop"))?;
    let args = glib::shell_parse_argv(d.string("Exec")?).ok()?;
    let path = args
        .iter()
        .map(PathBuf::from)
        .find(|p| p.is_absolute() && p.file_name().is_some_and(|n| n == "DriverRadar.py"))?;
    Some(path)
}
fn local() -> Option<Version> {
    let file = fs::File::open(script()?).ok()?;
    use std::io::Read;
    let mut bytes = Vec::new();
    file.take(32768).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    text.lines().find_map(|l| {
        let (name, value) = l.split_once('=')?;
        if name.trim() != "VERSION" {
            return None;
        }
        Version::parse(value.trim().trim_matches(['\'', '"'])).ok()
    })
}
fn latest(data: &Value) -> Option<(Version, &Value)> {
    data.as_array()?
        .iter()
        .filter(|r| r["draft"] != true)
        .filter_map(|r| {
            let tag = r["tag_name"].as_str()?;
            Some((
                Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()?,
                r,
            ))
        })
        .max_by(|a, b| a.0.cmp_precedence(&b.0))
}
fn draw(p: &Panel, state: &Check, installed: Option<&Version>) {
    while let Some(c) = p.first_child() {
        p.remove(&c)
    }
    let header = Panel::new(Horizontal, 8);
    let name = label("DriverRadar", "head");
    name.set_hexpand(true);
    header.append(&name);
    let b = button("Проверить снова", || check(true));
    b.set_sensitive(!state.busy);
    header.append(&b);
    p.append(&header);
    if let Some(v) = installed {
        p.append(&label(&format!("{} · {v}", tr("Установлено")), "hint"))
    }
    if state.busy {
        p.append(&label("Запрашиваем выпуски GitHub…", "hint"));
        return;
    }
    let Some(data) = state.data.as_ref().filter(|d| d.is_array()) else {
        p.append(&label(
            "GitHub недоступен или исчерпан лимит запросов",
            "hint",
        ));
        return;
    };
    let Some((version, r)) = latest(data) else {
        p.append(&label("Пока нет опубликованных версий", "hint"));
        return;
    };
    p.append(&label(&format!("GitHub · {version}"), "hint"));
    if state.stale {
        p.append(&label(
            "GitHub · данные из кеша, версия может устареть",
            "hint",
        ));
        return;
    }
    if let Some(v) = installed {
        use std::cmp::Ordering::*;
        match version.cmp_precedence(v) {
            Less => {
                p.append(&label("Локальная версия новее опубликованной", "brand"));
                return;
            }
            Equal => {
                p.append(&label("Установлена актуальная версия", "brand"));
                return;
            }
            Greater => p.append(&label("Доступно обновление", "brand")),
        }
    }
    let tag = r["tag_name"].as_str().unwrap();
    p.append(&link(
        &format!("GitHub · {tag} ↗"),
        format!("https://github.com/{REPO}/releases/tag/{tag}"),
    ));
    for a in r["assets"].as_array().into_iter().flatten() {
        if let (Some(name), Some(url)) = (a["name"].as_str(), a["browser_download_url"].as_str()) {
            if url.starts_with(&format!(
                "https://github.com/{REPO}/releases/download/{tag}/"
            )) && name.to_ascii_lowercase().ends_with(".zip")
            {
                p.append(&downloads::download(
                    name,
                    url,
                    a["size"].as_u64(),
                    None,
                    a["digest"].as_str(),
                ))
            }
        }
    }
}
fn refresh() {
    let installed = local();
    STATE.with_borrow_mut(|s| {
        let new = s.data.as_ref().and_then(latest).map(|x| x.0).filter(|v| {
            installed
                .as_ref()
                .is_some_and(|i| v.cmp_precedence(i).is_gt())
        });
        if let Some(b) = s.badge.as_ref().and_then(|w| w.upgrade()) {
            b.set_visible(!s.stale && new.is_some())
        }
        if !s.stale && new.is_some() && s.notified != new {
            let v = new.as_ref().unwrap();
            if let Some(app) = gio::Application::default() {
                let n = gio::Notification::new(&format!("DriverRadar · {v}"));
                n.set_body(Some(tr("Доступно обновление")));
                if background::pref("notify-updates", 1) == 1 {
                    n.set_default_action("app.updates");
                    app.send_notification(Some("driver-radar"), &n);
                }
            }
            s.notified = new
        }
        s.panels.retain(|w| w.upgrade().is_some());
        for panel in s.panels.iter().filter_map(|w| w.upgrade()) {
            draw(&panel, s, installed.as_ref())
        }
    })
}
fn check(force: bool) {
    if STATE.with_borrow_mut(|s| std::mem::replace(&mut s.busy, true)) {
        return;
    }
    refresh();
    task(
        move || {
            let path = glib::user_cache_dir().join("orbit-store/driver-radar.json");
            let data = downloads::fetch_history(REPO, force);
            if data.is_array() {
                let _ = fs::create_dir_all(path.parent().unwrap());
                let _ = glib::file_set_contents(path, &serde_json::to_vec(&data).unwrap());
                (data, false)
            } else {
                let cached = fs::read(path)
                    .ok()
                    .and_then(|b| serde_json::from_slice(&b).ok())
                    .unwrap_or(Value::Null);
                (cached, true)
            }
        },
        |(data, stale)| {
            STATE.with_borrow_mut(|s| {
                s.busy = false;
                s.stale = stale;
                s.data = Some(data)
            });
            refresh()
        },
    )
}
pub fn watch(row: &Panel) {
    let badge = label("1", "badge");
    badge.set_visible(false);
    row.append(&badge);
    STATE.with_borrow_mut(|s| s.badge = Some(badge.downgrade()));
    if local().is_some() {
        check(false)
    }
}
pub fn scheduled() {
    if local().is_some() {
        check(true)
    }
}
pub fn hardware(p: &Panel) {
    let Some(path) = script() else { return };
    let card = Panel::new(Vertical, 8);
    card.add_css_class("card");
    let head = Panel::new(Horizontal, 10);
    let title = label("Драйверы и микрокод", "strong");
    title.set_hexpand(true);
    title.set_wrap(true);
    head.append(&title);
    let output = label("", "hint");
    output.set_wrap(true);
    output.set_selectable(true);
    output.set_max_width_chars(76);
    let report = gtk::Expander::new(Some(tr("Отчёт DriverRadar")));
    report.set_child(Some(&output));
    report.set_visible(false);
    let button = Button::with_label(tr("Проверить драйверы"));
    let result = report.clone();
    let info = title.clone();
    button.connect_clicked(move |b| {
        b.set_sensitive(false);
        info.set_text(tr("Проверка…"));
        result.set_visible(false);
        let (path, b, info, out, exp) = (
            path.clone(),
            b.clone(),
            info.clone(),
            output.clone(),
            result.clone(),
        );
        task(
            move || {
                Command::new("timeout")
                    .args(["180", "/usr/bin/python3"])
                    .arg(path)
                    .arg("--check")
                    .output()
            },
            move |r| {
                b.set_sensitive(true);
                match r {
                    Ok(o) => {
                        let text = String::from_utf8_lossy(&o.stdout);
                        let summary = text.lines().nth(1).unwrap_or(tr("Проверка недоступна"));
                        info.set_text(summary);
                        out.set_text(if text.trim().is_empty() {
                            tr("Проверка недоступна")
                        } else {
                            &text
                        });
                        exp.set_visible(true);
                    }
                    Err(e) => info.set_text(&e.to_string()),
                }
            },
        );
    });
    head.append(&button);
    let open = Button::with_label(tr("Открыть DriverRadar"));
    open.connect_clicked(|b| {
        if let Some(d) = gio::DesktopAppInfo::new("DriverRadar.desktop")
            .or_else(|| gio::DesktopAppInfo::new("io.local.DriverRadar.desktop"))
        {
            if let Err(e) = d.launch(&[], None::<&gio::AppLaunchContext>) {
                b.set_label(&e.to_string())
            }
        }
    });
    head.append(&open);
    card.append(&head);
    card.append(&report);
    p.append(&card)
}
pub fn section(p: &Panel) {
    let body = Panel::new(Vertical, 8);
    body.add_css_class("card");
    p.append(&body);
    let need = STATE.with_borrow_mut(|s| {
        s.panels.push(body.downgrade());
        !s.busy && s.data.is_none()
    });
    if need {
        check(false)
    } else {
        refresh()
    }
}
#[test]
fn versions() {
    let v = serde_json::json!([{"tag_name":"v0.1.0-beta.9"},{"tag_name":"v0.1.0-beta.10","prerelease":true},{"tag_name":"v1.0.0","draft":true}]);
    assert_eq!(latest(&v).unwrap().0.to_string(), "0.1.0-beta.10");
}
#[test]
#[ignore]
fn live() {
    let data = downloads::fetch_history(REPO, true);
    println!(
        "local {:?} GitHub {}",
        local().unwrap(),
        latest(&data).unwrap().0
    )
}
pub fn pending() -> Option<String> {
    let version = local()?;
    STATE.with_borrow(|s| {
        let (latest, _) = latest(s.data.as_ref()?)?;
        (!s.stale && latest.cmp_precedence(&version).is_gt())
            .then(|| format!("DriverRadar    {version} → {latest}"))
    })
}
