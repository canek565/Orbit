use super::*;
#[derive(Default, Debug)]
struct Revision {
    hash: String,
    date: String,
    subject: String,
}
fn hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
fn parse(text: &str) -> Vec<Revision> {
    let mut rows = vec![];
    let mut seen = std::collections::HashSet::new();
    let mut active = None;
    for line in text.lines() {
        let Some((key, value)) = line.trim().split_once(':') else {
            continue;
        };
        let value = value.trim();
        if key == "Commit" {
            active = None;
            if hash(value) && seen.insert(value) {
                rows.push(Revision {
                    hash: value.into(),
                    ..Default::default()
                });
                active = rows.last_mut()
            }
        } else if let Some(r) = active.as_deref_mut() {
            match key {
                "Date" => r.date = value.chars().take(16).collect(),
                "Subject" => r.subject = value.chars().take(240).collect(),
                _ => (),
            }
        }
    }
    rows
}
fn query(args: &[&str]) -> Result<String, String> {
    let o = Command::new("timeout")
        .args(["45", "flatpak"])
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| e.to_string())?;
    if !o.status.success() {
        let msg = String::from_utf8_lossy(&o.stderr);
        return Err(if msg.trim().is_empty() {
            "Flatpak · timeout".into()
        } else {
            msg.chars().take(360).collect()
        });
    }
    Ok(String::from_utf8_lossy(&o.stdout).trim().into())
}
struct History {
    reference: String,
    origin: String,
    current: String,
    rows: Vec<Revision>,
}
fn history(scope: &str, id: &str) -> Result<History, String> {
    let info = query(&[
        "info",
        scope,
        "--show-ref",
        "--show-origin",
        "--show-commit",
        id,
    ])?;
    let fields: Vec<_> = info.split_whitespace().collect();
    let [reference, origin, current] = fields.as_slice() else {
        return Err(info);
    };
    let parts: Vec<_> = reference.split('/').collect();
    if !matches!(parts.as_slice(),["app",name,arch,branch] if *name==id&&valid(arch)&&valid(branch))
        || !valid(origin)
        || !hash(current)
    {
        return Err(info);
    }
    let rows = parse(&query(&["remote-info", scope, "--log", origin, reference])?);
    Ok(History {
        reference: reference.to_string(),
        origin: origin.to_string(),
        current: current.to_string(),
        rows,
    })
}
fn command(scope: &str, reference: &str, target: &str) -> Vec<String> {
    let mut args = vec![
        "flatpak".into(),
        "update".into(),
        scope.into(),
        "--app".into(),
        format!("--commit={target}"),
        reference.into(),
    ];
    if scope == "--system" {
        args = vec![
            "pkexec".into(),
            "/usr/bin/flatpak".into(),
            "update".into(),
            "--noninteractive".into(),
            scope.into(),
            "--app".into(),
            format!("--commit={target}"),
            reference.into(),
        ]
    }
    args
}
pub fn verify(args: &[String]) -> Result<(), String> {
    let Some(target) = args.iter().find_map(|s| s.strip_prefix("--commit=")) else {
        return Ok(());
    };
    if !matches!(args.first().map(String::as_str), Some("flatpak" | "pkexec")) || !hash(target) {
        return Ok(());
    }
    let scope = if args.iter().any(|s| s == "--system") {
        "--system"
    } else {
        "--user"
    };
    let installed = query(&["info", scope, "--show-commit", args.last().unwrap()])?;
    if installed == target {
        Ok(())
    } else {
        Err("Flatpak · установленная сборка не совпадает с выбранной".into())
    }
}
fn render(p: &Panel, scope: &'static str, h: History) {
    let current = h.rows.iter().position(|r| r.hash == h.current);
    p.append(&label(
        &format!(
            "{}   ·   {}   ·   {}   ·   {}",
            h.origin,
            h.reference,
            scope,
            &h.current[..12]
        ),
        "strong",
    ));
    let options: Vec<_> = h.rows.into_iter().filter(|r| r.hash != h.current).collect();
    if options.is_empty() {
        p.append(&label("Других сборок нет", "hint"));
        return;
    }
    let titles: Vec<_> = options
        .iter()
        .map(|r| format!("{}   ·   {}", r.date, &r.hash[..12]))
        .collect();
    let menu = gtk::DropDown::from_strings(&titles.iter().map(String::as_str).collect::<Vec<_>>());
    menu.set_enable_search(true);
    p.append(&menu);
    let detail = Panel::new(Vertical, 6);
    p.append(&detail);
    let change = move |menu: &gtk::DropDown| {
        while let Some(c) = detail.first_child() {
            detail.remove(&c)
        }
        let index = menu.selected() as usize;
        let Some(r) = options.get(index) else { return };
        let desc = label("", "hint");
        desc.set_text(&r.subject);
        desc.set_wrap(true);
        desc.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        desc.set_tooltip_text(Some(&r.hash));
        detail.append(&desc);
        let pending = Panel::new(Vertical, 6);
        let note=label("Закройте приложение и сохраните копию данных. Автообновление может вернуть последнюю версию.","hint");
        note.set_wrap(true);
        pending.append(&note);
        let actions = Panel::new(Horizontal, 8);
        let args = command(scope, &h.reference, &r.hash);
        let weak = pending.downgrade();
        actions.append(&button("Подтвердить", move || {
            if let Some(p) = weak.upgrade() {
                p.set_visible(false)
            }
            jobs::update(args.clone())
        }));
        let weak = pending.downgrade();
        actions.append(&button("Отмена", move || {
            if let Some(p) = weak.upgrade() {
                p.set_visible(false)
            }
        }));
        pending.append(&actions);
        pending.set_visible(false);
        let weak = pending.downgrade();
        let action = match current {
            Some(n) if index >= n => "Откатиться",
            Some(_) => "Обновить",
            None => "Выбрать сборку",
        };
        detail.append(&button(action, move || {
            if let Some(p) = weak.upgrade() {
                p.set_visible(true)
            }
        }));
        detail.append(&pending)
    };
    change(&menu);
    menu.connect_selected_notify(change);
}
pub fn detail(p: &Panel, scope: &'static str, id: &'static str) {
    if !exists("flatpak") || std::path::Path::new("/.flatpak-info").exists() {
        return;
    }
    let exp = gtk::Expander::new(Some(tr("История сборок Flatpak")));
    let body = Panel::new(Vertical, 8);
    let out = Panel::new(Vertical, 6);
    let b = Button::with_label(tr("Загрузить выпуски"));
    let weak = out.downgrade();
    b.connect_clicked(move |b| {
        let Some(out) = weak.upgrade() else { return };
        while let Some(c) = out.first_child() {
            out.remove(&c)
        }
        let spinner = gtk::Spinner::new();
        spinner.start();
        out.append(&spinner);
        b.set_sensitive(false);
        let btn = b.downgrade();
        let target = out.downgrade();
        task(
            move || history(scope, id),
            move |res| {
                if let (Some(b), Some(out)) = (btn.upgrade(), target.upgrade()) {
                    b.set_sensitive(true);
                    b.set_label(tr("Проверить снова"));
                    while let Some(c) = out.first_child() {
                        out.remove(&c)
                    }
                    match res {
                        Ok(h) => render(&out, scope, h),
                        Err(e) => {
                            let l = label(&e, "hint");
                            l.set_wrap(true);
                            out.append(&l)
                        }
                    }
                }
            },
        )
    });
    if scope == "--user" {
        let key = format!("hold-{id}");
        let hold = gtk::CheckButton::with_label(tr("Пропускать при автообновлении Orbit"));
        hold.set_active(background::pref(&key, 0) == 1);
        let err = label("Не удалось сохранить настройку", "hint");
        err.set_visible(false);
        let error = err.clone();
        hold.connect_toggled(move |b| {
            let value = b.is_active() as usize;
            if background::pref(&key, 0) == value {
                return;
            }
            let saved = background::set(&key, value);
            error.set_visible(!saved);
            if !saved {
                b.set_active(!b.is_active())
            }
        });
        body.append(&hold);
        body.append(&err);
    }
    body.append(&b);
    body.append(&out);
    exp.set_child(Some(&body));
    p.append(&exp)
}
#[test]
fn log_entries() {
    let a = "a".repeat(64);
    let b = "b".repeat(64);
    let list=parse(&format!(" Commit: {a}\n Parent: {b}\n Subject: Test: app\n Date: 2026-12-12 13:42:12 +0000\n Commit: bad\n Subject: wrong\n Commit: {a}\n Commit: {b}"));
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].subject, "Test: app");
    assert_eq!(list[0].date, "2026-12-12 13:42");
    assert_eq!(list[1].hash, b)
}
#[test]
fn scope_commands() {
    for s in ["--system", "--user"] {
        let args = jobs::prepare(command(
            s,
            "app/org.test.App/x86_64/stable",
            &"a".repeat(64),
        ));
        assert_eq!(args[0] == "pkexec", s == "--system");
        assert!(args.iter().any(|a| a == s));
        assert_eq!(args.iter().filter(|a| *a == "--noninteractive").count(), 1)
    }
}
#[test]
#[ignore]
fn installed_history() {
    for (scope, id) in [
        ("--user", "com.usebottles.bottles"),
        ("--system", "org.flatpak.Builder"),
    ] {
        let h = history(scope, id).unwrap();
        println!("{id} {}", h.rows.len());
        assert!(!h.rows.is_empty());
        verify(&command(scope, &h.reference, &h.current)).unwrap()
    }
}
