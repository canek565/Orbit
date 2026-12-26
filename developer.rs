use super::*;
const PIN: &str = "developer-pin.json";

fn owner(text: &str) -> Option<String> {
    let name = text.trim().trim_start_matches('@');
    following::login(name).then(|| name.to_ascii_lowercase())
}
fn pinned() -> Option<String> {
    library::read(PIN).first().and_then(|u| owner(u))
}
fn projects_for<'a>(login: &str, rows: &'a Value) -> Vec<&'a Value> {
    rows.as_array()
        .into_iter()
        .flatten()
        .filter(|r| {
            let Some((who, name)) = r["full_name"].as_str().and_then(|s| s.split_once('/')) else {
                return false;
            };
            who.eq_ignore_ascii_case(login)
                && github::repository(&format!("{who}/{name}"))
                && !(who.eq_ignore_ascii_case("canek565") && name.eq_ignore_ascii_case("izupro"))
                && ["private", "disabled", "archived", "fork"]
                    .iter()
                    .all(|k| r[*k] != true)
        })
        .collect()
}
fn clear(p: &Panel) {
    while let Some(c) = p.first_child() {
        p.remove(&c)
    }
}
fn cache_file(login: &str) -> PathBuf {
    glib::user_cache_dir()
        .join("orbit-store")
        .join(format!("developer-{login}.json"))
}
fn fetch(login: &str, cli: bool) -> (Value, bool) {
    let request = |path: &str| -> Value {
        if cli {
            return Command::new("timeout")
                .args(["20", "gh", "api", "--hostname", "github.com", path])
                .env("GH_PROMPT_DISABLED", "1")
                .output()
                .ok()
                .filter(|r| r.status.success())
                .and_then(|r| serde_json::from_slice(&r.stdout).ok())
                .unwrap_or_default();
        }
        json(&format!("https://api.github.com/{path}"))
    };
    let file = cache_file(login);
    let profile = request(&format!("users/{login}"));
    if profile["login"]
        .as_str()
        .is_some_and(|s| s.eq_ignore_ascii_case(login))
    {
        let repos = request(&format!("users/{login}/repos?sort=pushed&per_page=100"));
        if repos.is_array() {
            let repos=projects_for(login,&repos).into_iter().filter(|r|r["private"]==false).map(|r|serde_json::json!({"full_name":r["full_name"],"description":r["description"],"stargazers_count":r["stargazers_count"]})).collect::<Vec<_>>();
            let v = serde_json::json!({"user":{"login":profile["login"],"name":profile["name"],"avatar_url":profile["avatar_url"],"bio":profile["bio"],"followers":profile["followers"],"public_repos":profile["public_repos"]},"repos":repos});
            if fs::create_dir_all(file.parent().unwrap()).is_ok() {
                let _ = glib::file_set_contents(file, v.to_string().as_bytes());
            }
            return (v, false);
        }
    }
    (
        fs::read(file)
            .ok()
            .and_then(|s| serde_json::from_slice(&s).ok())
            .unwrap_or_default(),
        true,
    )
}
fn display(panel: &Panel, login: &str, data: &Value, stale: bool) {
    clear(panel);
    let u = &data["user"];
    if !u["login"]
        .as_str()
        .is_some_and(|n| n.eq_ignore_ascii_case(login))
    {
        panel.append(&label(
            "GitHub недоступен · проекты из каталога Orbit",
            "hint",
        ));
        let mut seen = std::collections::BTreeSet::new();
        let g = grid();
        for a in projects::all() {
            if a.repo
                .split_once('/')
                .is_some_and(|(u, _)| u.eq_ignore_ascii_case(login))
                && !a.repo.eq_ignore_ascii_case("canek565/izupro")
                && seen.insert(a.repo.to_lowercase())
            {
                g.insert(&card(a), -1)
            }
        }
        if seen.is_empty() {
            panel.append(&label(
                "Проверьте имя пользователя и соединение с GitHub.",
                "hint",
            ))
        } else {
            panel.append(&g)
        }
        return;
    }
    if stale {
        panel.append(&label("Нет ответа GitHub · сохранённая копия", "hint"))
    }
    let head = Panel::new(Horizontal, 14);
    head.add_css_class("card");
    let avatar = gtk::Image::from_icon_name("avatar-default-symbolic");
    avatar.set_pixel_size(68);
    head.append(&avatar);
    if let Some(url) = u["avatar_url"]
        .as_str()
        .filter(|s| s.starts_with("https://avatars.githubusercontent.com/"))
    {
        image(avatar, url.to_owned())
    }
    let meta = Panel::new(Vertical, 4);
    meta.set_hexpand(true);
    let title = label(
        &format!("{}  ·  @{login}", u["name"].as_str().unwrap_or("GitHub")),
        "head",
    );
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    meta.append(&title);
    if let Some(bio) = u["bio"].as_str() {
        let l = label(bio, "hint");
        l.set_wrap(true);
        l.set_max_width_chars(54);
        meta.append(&l)
    }
    meta.append(&label(
        &format!(
            "Репозитории · {}      Подписчики · {}",
            u["public_repos"].as_u64().unwrap_or_default(),
            u["followers"].as_u64().unwrap_or_default()
        ),
        "hint",
    ));
    head.append(&meta);
    let controls = Panel::new(Vertical, 6);
    let pin = Button::new();
    let who = login.to_owned();
    let caption = |yes| {
        if yes {
            "Открепить"
        } else {
            "Закрепить"
        }
    };
    pin.set_label(caption(pinned().as_ref() == Some(&who)));
    pin.connect_clicked(move |b| {
        let yes = pinned().as_ref() != Some(&who);
        let names = if yes { vec![who.clone()] } else { vec![] };
        match library::write(PIN, &names) {
            Ok(()) => b.set_label(caption(yes)),
            Err(e) => b.set_label(&e),
        }
    });
    controls.append(&pin);
    if login != "canek565" {
        controls.append(&following::button_for(login))
    }
    head.append(&controls);
    panel.append(&head);
    let apps = projects_for(login, &data["repos"]);
    if apps.is_empty() {
        panel.append(&label("Нет активных публичных проектов", "hint"));
        return;
    }
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some("Поиск по проектам разработчика"));
    panel.append(&search);
    let list = Panel::new(Vertical, 6);
    let known = projects::all();
    let mut rows = vec![];
    for r in apps {
        let repo = r["full_name"].as_str().unwrap();
        let app = known
            .iter()
            .find(|a| a.repo.eq_ignore_ascii_case(repo))
            .copied()
            .unwrap_or_else(|| App {
                name: inventory::save(repo),
                repo: inventory::save(repo),
                cat: "GitHub",
                desc: inventory::save(r["description"].as_str().unwrap_or("GitHub")),
                ..App::default()
            });
        let row = Panel::new(Horizontal, 8);
        let tile = card(app);
        tile.set_hexpand(true);
        row.append(&tile);
        let tag = label(
            &format!("★ {}", r["stargazers_count"].as_u64().unwrap_or_default()),
            "hint",
        );
        row.append(&tag);
        collection::control(&row, app);
        list.append(&row);
        rows.push((format!("{repo} {}", app.desc).to_lowercase(), row))
    }
    search.connect_search_changed(move |entry| {
        let q = entry.text().to_lowercase();
        for (text, row) in &rows {
            row.set_visible(text.contains(&q))
        }
    });
    let sc = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .height_request(320)
        .child(&list)
        .build();
    panel.append(&sc)
}
pub fn section(p: &Panel) {
    let pin = pinned();
    let exp = gtk::Expander::new(Some(
        &pin.as_ref()
            .map(|n| format!("Профиль разработчика · @{n}"))
            .unwrap_or_else(|| tr("Профиль разработчика").into()),
    ));
    let body = Panel::new(Vertical, 10);
    let form = Panel::new(Horizontal, 8);
    let entry = gtk::Entry::new();
    entry.set_hexpand(true);
    entry.set_placeholder_text(Some("GitHub · @username"));
    entry.set_text(pin.as_deref().unwrap_or("canek565"));
    let open = Button::with_label(tr("Открыть профиль"));
    form.append(&entry);
    form.append(&open);
    body.append(&form);
    let cli = gtk::CheckButton::with_label(
        "Использовать текущий аккаунт GitHub CLI для чтения публичного профиля",
    );
    cli.set_visible(exists("gh"));
    body.append(&cli);
    let results = Panel::new(Vertical, 8);
    body.append(&results);
    exp.set_child(Some(&body));
    p.append(&exp);
    exp.connect_expanded_notify(|e| {
        if !e.is_expanded() && e.root().is_some() {
            home::go("Мой каталог")
        }
    });
    let weak = open.downgrade();
    entry.connect_activate(move |_| {
        if let Some(b) = weak.upgrade().filter(|b| b.is_sensitive()) {
            b.emit_clicked()
        }
    });
    open.connect_clicked(move |b| {
        clear(&results);
        let Some(login) = owner(&entry.text()) else {
            results.append(&label("Проверьте имя пользователя GitHub", "hint"));
            return;
        };
        b.set_sensitive(false);
        entry.set_sensitive(false);
        results.append(&label("Загрузка…", "hint"));
        let (area, b, entry) = (results.clone(), b.clone(), entry.clone());
        let id = login.clone();
        let use_cli = cli.is_active();
        task(
            move || fetch(&id, use_cli),
            move |(data, stale)| {
                b.set_sensitive(true);
                entry.set_sensitive(true);
                if area.root().is_some() {
                    display(&area, &login, &data, stale)
                }
            },
        )
    });
}
#[test]
fn filtered_repos() {
    assert_eq!(owner(" @Demo ").as_deref(), Some("demo"));
    assert!(owner("../tmp").is_none());
    let rows = serde_json::json!([{"full_name":"canek565/Orbit"},{"full_name":"canek565/IZUPRO"},{"full_name":"other/app"},{"full_name":"canek565/copy","fork":true},{"full_name":"canek565/test","archived":true}]);
    let list = projects_for("canek565", &rows);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["full_name"], "canek565/Orbit")
}
