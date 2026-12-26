use super::*;

pub fn scope() -> Result<Option<&'static str>, ()> {
    for flag in ["--user", "--system"] {
        let out = Command::new("flatpak")
            .args(["remotes", flag, "--columns=name"])
            .output()
            .map_err(|_| ())?;
        if !out.status.success() {
            return Err(());
        }
        if String::from_utf8_lossy(&out.stdout)
            .lines()
            .any(|s| s.trim() == "flathub")
        {
            return Ok(Some(flag));
        }
    }
    Ok(None)
}

pub fn install(ids: &[&'static str], parent: &Panel) -> Button {
    let mut args = vec!["flatpak", "install"];
    if let Ok(Some(flag)) = scope() {
        disk_plan::show(parent, flag, ids.iter().map(|id| id.to_string()).collect());
        args.push(flag)
    }
    args.push("flathub");
    args.extend_from_slice(ids);
    terminal(args)
}

pub fn offer(p: &Panel) -> bool {
    if std::path::Path::new("/.flatpak-info").exists() {
        return false;
    }
    let installed = exists("flatpak");
    if installed {
        match scope() {
            Ok(Some(_)) => return false,
            Err(()) => {
                p.append(&label("Flatpak · Не удалось проверить источники", "hint"));
                return true;
            }
            Ok(None) => (),
        }
    }
    let card = Panel::new(Vertical, 10);
    card.add_css_class("card");
    card.append(&label("Flatpak  ·  Flathub", "head"));
    let manager = [
        "pacman",
        "apt-get",
        "dnf",
        "zypper",
        "yum",
        "apk",
        "xbps-install",
    ]
    .into_iter()
    .find(|m| exists(m) && (*m != "pacman" || std::path::Path::new("/etc/pacman.conf").exists()));
    if installed || (manager.is_some() && exists("pkexec")) {
        let title = if installed {
            "Подключить Flathub"
        } else {
            "Установить Flatpak и подключить Flathub"
        };
        let hint=label("Flathub будет подключён для вашего пользователя. После настройки перезапустите Orbit для обновления каталога.","hint");
        hint.set_wrap(true);
        card.append(&hint);
        let b = terminal_owned(vec![
            "sh".into(),
            "-c".into(),
            include_str!("flatpak-setup.sh").into(),
            "orbit".into(),
            manager.unwrap_or("").into(),
        ]);
        b.set_label(tr(title));
        b.set_halign(gtk::Align::Start);
        b.add_css_class("primary");
        card.append(&b);
    } else {
        card.append(&link(
            "Flatpak · Инструкция по установке ↗",
            "https://flatpak.org/setup/".into(),
        ));
    }
    p.append(&card);
    true
}
