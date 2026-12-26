use super::*;

fn author(a: App) -> String {
    if let Some((login, _)) = a.repo.split_once('/') {
        return format!("@{login}");
    }
    if a.flat.starts_with("org.kde.") {
        return "@KDE".into();
    }
    if !a.developer.trim().is_empty() {
        return a.developer.trim().into();
    }
    match a.site {
        "spotify.com" => "Spotify",
        "mozilla.org" => "Mozilla",
        "" | "github.com" | "gitlab.com" | "archlinux.org" | "flathub.org" | "sourceforge.net" => {
            return format!("{} · {}", a.name, tr("Проект"))
        }
        site => site,
    }
    .into()
}
fn profile_button(title: &str, build: impl Fn(&Panel) + 'static) -> Button {
    let b = Button::with_label(title);
    b.set_valign(gtk::Align::Center);
    b.connect_clicked(move |b| {
        let Some(st) = b
            .ancestor(gtk::Stack::static_type())
            .and_then(|w| w.downcast::<gtk::Stack>().ok())
        else {
            return;
        };
        let p = Panel::new(Vertical, 16);
        pad(&p, 24);
        let weak = st.downgrade();
        let back = button("←  Назад", move || {
            if let Some(s) = weak.upgrade() {
                pop(&s, "detail")
            }
        });
        back.set_halign(gtk::Align::Start);
        p.append(&back);
        build(&p);
        let sc = gtk::ScrolledWindow::builder().child(&p).build();
        let keys = gtk::EventControllerKey::new();
        let weak = st.downgrade();
        keys.connect_key_pressed(move |_, k, _, _| {
            if k == gdk::Key::Escape {
                if let Some(s) = weak.upgrade() {
                    pop(&s, "detail")
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        sc.add_controller(keys);
        st.add_named(&sc, Some("profile"));
        st.set_visible_child_name("profile");
        back.grab_focus();
    });
    b
}
pub fn creator(a: App) -> Button {
    let name = author(a);
    let short: String = name.chars().take(28).collect();
    profile_button(
        &format!("{}   {}  ›", tr("Разработчик"), short),
        move |p| {
            let header = Panel::new(Horizontal, 20);
            header.add_css_class("card");
            pad(&header, 16);
            let avatar = gtk::Image::from_icon_name("avatar-default-symbolic");
            avatar.set_pixel_size(80);
            header.append(&avatar);
            let meta = Panel::new(Vertical, 6);
            meta.append(&label("Разработчик", "badge"));
            let title = label(&name, "title");
            title.set_wrap(true);
            title.set_max_width_chars(38);
            meta.append(&title);
            let bio = label("", "hint");
            bio.set_wrap(true);
            bio.set_max_width_chars(70);
            bio.set_visible(false);
            meta.append(&bio);
            header.append(&meta);
            p.append(&header);
            if let Some((owner, _)) = a.repo.split_once('/').filter(|(u, _)| *u != "canek565") {
                p.append(&following::button_for(owner));
            }
            if let Some(login) = a.repo.split_once('/').map(|x| x.0).filter(|x| valid(x)) {
                task(
                    move || json(&format!("https://api.github.com/users/{login}")),
                    move |v| {
                        if let Some(url) = v["avatar_url"]
                            .as_str()
                            .filter(|x| x.starts_with("https://avatars.githubusercontent.com/"))
                        {
                            image(avatar, url.into())
                        }
                        if let Some(n) = v["name"].as_str() {
                            title.set_text(&format!("{n}  ·  @{login}"))
                        }
                        if let Some(s) = v["bio"].as_str() {
                            bio.set_text(s);
                            bio.set_visible(true)
                        }
                    },
                );
            }
            let apps: Vec<_> = projects::all()
                .iter()
                .copied()
                .filter(|other| author(*other).eq_ignore_ascii_case(&name))
                .collect();
            p.append(&label(
                &format!("{}   ·   {}", tr("Приложения"), apps.len()),
                "head",
            ));
            let g = grid();
            for item in apps {
                g.insert(&card(item), -1)
            }
            p.append(&g)
        },
    )
}
pub fn maintainer(owner: &str) -> Button {
    let login = owner.to_owned();
    profile_button(&format!("AUR · @{owner}  ›"), move |p| {
        p.append(&label(&format!("AUR  ·  @{login}"), "title"));
        let list = label("…", "normal");
        list.set_selectable(true);
        list.set_wrap(true);
        list.set_max_width_chars(75);
        p.append(&list);
        let url = format!("https://aur.archlinux.org/rpc/v5/search/{login}?by=maintainer");
        task(
            move || json(&url),
            move |v| {
                let Some(rows) = v["results"].as_array() else {
                    list.set_text("AUR · ⚠");
                    return;
                };
                let mut names: Vec<_> = rows.iter().filter_map(|x| x["Name"].as_str()).collect();
                names.sort();
                list.set_text(&format!(
                    "{} · {}\n\n{}",
                    tr("Пакеты"),
                    names.len(),
                    names.join("   ·   ")
                ))
            },
        );
    })
}
pub fn flat_id(a: App) -> &'static str {
    if a.repo.eq_ignore_ascii_case("canek565/PulseDesk") {
        return "io.github.canek565.PulseDesk";
    }
    if a.repo == "canek565/vido" {
        return "io.github.canek565.Vido";
    }
    if a.repo == "canek565/youtify-site" {
        "io.github.canek565.Youtify"
    } else {
        a.flat
    }
}

fn launchers(files: &str) -> Vec<gio::AppInfo> {
    files
        .lines()
        .filter(|s| s.starts_with("/usr/share/applications/") && s.ends_with(".desktop"))
        .filter_map(gio::DesktopAppInfo::from_filename)
        .filter(|app| !app.is_hidden() && !app.is_nodisplay())
        .map(|app| app.upcast())
        .collect()
}
fn package_apps(manager: &str, flag: &str, id: &str) -> Vec<gio::AppInfo> {
    Command::new(manager)
        .args([flag, id])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| launchers(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default()
}
fn confirm(
    p: &Panel,
    target: &str,
    action: Button,
    apps: Vec<gio::AppInfo>,
    update: Option<Vec<String>>,
) {
    let row = Panel::new(Horizontal, 10);
    row.add_css_class("card");
    let title = label(target, "strong");
    title.set_hexpand(true);
    title.set_wrap(true);
    row.append(&title);
    let multiple = apps.len() > 1;
    for app in apps {
        let launch = Button::with_label(tr("Запустить"));
        if multiple {
            launch.set_label(&format!("{} · {}", tr("Запустить"), app.display_name()))
        }
        launch.add_css_class("primary");
        launch.set_tooltip_text(Some(&app.display_name()));
        let weak = title.downgrade();
        launch.connect_clicked(move |_| {
            if let Err(err) = app.launch(&[], None::<&gio::AppLaunchContext>) {
                if let Some(t) = weak.upgrade() {
                    t.set_text(&err.to_string())
                }
            }
        });
        row.append(&launch);
    }
    if let Some(cmd) = update {
        let b = button("Обновить", {
            let cmd = cmd.clone();
            move || jobs::update(cmd.clone())
        });
        b.set_tooltip_text(Some(&cmd.join(" ")));
        row.append(&b)
    }
    let select = Button::with_label(tr("Удалить"));
    select.add_css_class("destructive-action");
    let cancel = Button::with_label(tr("Отмена"));
    let controls = Panel::new(Horizontal, 8);
    controls.append(&cancel);
    controls.append(&action);
    controls.set_visible(false);
    if action.is_sensitive()
        && !std::path::Path::new("/.flatpak-info").exists()
        && action
            .label()
            .is_some_and(|s| s.starts_with("sudo ") || s.starts_with("flatpak "))
    {
        action.set_tooltip_text(action.label().as_deref());
        action.set_label(&format!(
            "{} · {}",
            tr("Удалить"),
            target.split_whitespace().next().unwrap_or("")
        ));
    }
    action.add_css_class("destructive-action");
    row.append(&select);
    row.append(&controls);
    let weak = controls.downgrade();
    select.connect_clicked(move |b| {
        if let Some(c) = weak.upgrade() {
            b.set_visible(false);
            c.set_visible(true)
        }
    });
    let weak = select.downgrade();
    cancel.connect_clicked(move |b| {
        if let Some(s) = weak.upgrade() {
            b.parent().unwrap().set_visible(false);
            s.set_visible(true)
        }
    });
    p.append(&row)
}
pub fn pacman(p: &Panel, id: &str) {
    if valid(id)
        && exists("pacman")
        && Command::new("pacman")
            .args(["-Qq", id])
            .output()
            .is_ok_and(|o| o.status.success())
    {
        let sync = Command::new("pacman")
            .args(["-Si", id])
            .output()
            .is_ok_and(|o| o.status.success());
        let update = if sync {
            Some(vec![
                "sudo".into(),
                "pacman".into(),
                "-S".into(),
                "--needed".into(),
                id.into(),
            ])
        } else {
            None
        };
        confirm(
            p,
            &format!("pacman  ·  {id}"),
            terminal_owned(vec!["sudo".into(), "pacman".into(), "-R".into(), id.into()]),
            package_apps("pacman", "-Qlq", id),
            update,
        );
        if !sync && aur_setup::helper().is_some() {
            let name = id.to_owned();
            let weak = p.downgrade();
            task(
                move || {
                    let v = json(&format!(
                        "https://aur.archlinux.org/rpc/v5/info?arg%5B%5D={}",
                        name.replace('+', "%2B")
                    ));
                    (v["results"][0]["Name"] == name).then_some(name)
                },
                move |result| {
                    if let (Some(panel), Some(name), Ok(exe)) =
                        (weak.upgrade(), result, std::env::current_exe())
                    {
                        let link_url = format!("https://aur.archlinux.org/packages/{name}");
                        let row = Panel::new(Horizontal, 8);
                        row.append(&link(&format!("AUR · {name} ↗"), link_url));
                        row.append(&button(
                            &format!("{} · AUR · ClamAV", tr("Обновить")),
                            move || {
                                jobs::start(vec![
                                    exe.display().to_string(),
                                    "--aur-deb".into(),
                                    name.clone(),
                                ])
                            },
                        ));
                        panel.append(&row);
                    }
                },
            );
        }
    }
}
pub fn deb(p: &Panel, id: &str) {
    confirm(
        p,
        &format!("DEB · {id}"),
        terminal_owned(vec![
            "sudo".into(),
            "apt".into(),
            "remove".into(),
            id.into(),
        ]),
        package_apps("dpkg-query", "-L", id),
        Some(vec![
            "sudo".into(),
            "apt".into(),
            "install".into(),
            "--only-upgrade".into(),
            id.into(),
        ]),
    );
}
pub fn rpm(p: &Panel, tool: &str, id: &str, d: gio::DesktopAppInfo) {
    rpm_actions(p, tool, id, vec![d.upcast()]);
}
pub fn rpm_package(p: &Panel, tool: &str, id: &str) {
    rpm_actions(p, tool, id, package_apps("rpm", "-ql", id))
}
fn rpm_actions(p: &Panel, tool: &str, id: &str, apps: Vec<gio::AppInfo>) {
    confirm(
        p,
        &format!("{tool} · {id}"),
        terminal_owned(vec!["sudo".into(), tool.into(), "remove".into(), id.into()]),
        apps,
        Some(vec!["sudo".into(), tool.into(), "update".into(), id.into()]),
    );
}
pub fn remove_controls(p: &Panel, a: App) {
    inventory::local(p, a);
    pacman(p, a.arch);
    if a.aur != a.arch {
        pacman(p, a.aur)
    }
    let id = flat_id(a);
    let data = glib::user_data_dir();
    for (scope, base) in [
        ("--user", data.join("flatpak/app")),
        ("--system", PathBuf::from("/var/lib/flatpak/app")),
    ] {
        if valid(id) && base.join(id).join("current").exists() {
            confirm(
                p,
                &format!("Flatpak  ·  {id}  ·  {scope}"),
                terminal(vec!["flatpak", "uninstall", scope, "--app", id]),
                gio::AppInfo::create_from_commandline(
                    format!("flatpak run {scope} {id}"),
                    Some(a.name),
                    gio::AppInfoCreateFlags::NONE,
                )
                .ok()
                .into_iter()
                .collect(),
                Some(vec![
                    "flatpak".into(),
                    "update".into(),
                    scope.into(),
                    id.into(),
                ]),
            );
            revisions::detail(p, scope, id);
        }
    }
    if a.repo == "canek565/youtify-site" {
        let dir = data.join("youtify-linux");
        let launcher = data.join("applications/youtify-linux.desktop");
        if dir.join("current/youtify-linux.sh").is_file()
            && !dir.is_symlink()
            && fs::read_to_string(&launcher)
                .is_ok_and(|s| s.contains("youtify-linux/current/youtify-linux.sh"))
        {
            let action = Button::with_label(tr("В корзину"));
            let apps = gio::DesktopAppInfo::from_filename(&launcher)
                .map(|a| a.upcast())
                .into_iter()
                .collect();
            let target = dir.display().to_string();
            action.connect_clicked(move |b| {
                for path in [&dir, &launcher] {
                    if let Err(e) = gio::File::for_path(path).trash(None::<&gio::Cancellable>) {
                        b.set_label(&e.to_string());
                        b.set_sensitive(false);
                        return;
                    }
                }
                live_actions::refresh()
            });
            confirm(p, &target, action, apps, None)
        }
    }
}
#[test]
fn creators() {
    let apps = catalog();
    let names = apps
        .iter()
        .filter(|a| author(**a) == "@canek565")
        .map(|a| a.name)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        names,
        std::collections::BTreeSet::from(["Youtify", "DriverRadar", "vido"])
    );
    let find = |name: &str| *apps.iter().find(|a| a.name == name).unwrap();
    assert_eq!(flat_id(find("Youtify")), "io.github.canek565.Youtify");
    assert_eq!(flat_id(find("vido")), "io.github.canek565.Vido");
    assert_ne!(author(find("Youtify")), author(find("Audacious")));
}

#[test]
#[ignore]
fn installed_tetravex() {
    let apps = package_apps("pacman", "-Qlq", "gnome-tetravex");
    assert_eq!(apps.len(), 1);
    assert_eq!(apps[0].executable(), PathBuf::from("gnome-tetravex"));
}
