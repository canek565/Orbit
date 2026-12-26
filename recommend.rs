use super::*;
fn pick(a: App) -> Option<(&'static str, Vec<String>)> {
    if valid(a.arch)
        && exists("pacman")
        && exists("pkexec")
        && Command::new("pacman")
            .args(["-Si", a.arch])
            .output()
            .is_ok_and(|o| o.status.success())
    {
        return Some((
            "pacman",
            vec![
                "sudo".into(),
                "pacman".into(),
                "-S".into(),
                "--needed".into(),
                a.arch.into(),
            ],
        ));
    }
    if valid(a.flat) && exists("flatpak") {
        if let Ok(Some(scope)) = flatpak_setup::scope() {
            return Some((
                "Flathub",
                vec![
                    "flatpak".into(),
                    "install".into(),
                    scope.into(),
                    "flathub".into(),
                    a.flat.into(),
                ],
            ));
        }
    }
    if valid(a.aur) && exists("pacman") && exists("pkexec") && aur_setup::helper().is_some() {
        return Some((
            "AUR · ClamAV",
            vec![
                std::env::current_exe().ok()?.to_str()?.into(),
                "--aur-deb".into(),
                a.aur.into(),
            ],
        ));
    }
    None
}
pub fn append(panel: &Panel, a: App) {
    if a.repo == "canek565/vido"
        && !a.flat_installed()
        && !std::path::Path::new("/.flatpak-info").exists()
    {
        if !exists("flatpak") {
            flatpak_setup::offer(panel);
            return;
        }
        let b = Button::with_label(&format!("{}  ·  Flatpak", tr("Установить")));
        b.add_css_class("primary");
        b.set_tooltip_text(Some("Установить из репозитория canek565/vido"));
        let reference = std::rc::Rc::new(std::cell::RefCell::new(
            "https://github.com/canek565/vido/releases/download/linux-v1.11.4/Vido.flatpakref"
                .to_owned(),
        ));
        {
            let current = reference.clone();
            task(
                move || downloads::history(a.repo),
                move |data| {
                    if let Some(url) = data
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|r| r["draft"] != true && r["prerelease"] != true)
                        .flat_map(|r| r["assets"].as_array().into_iter().flatten())
                        .filter_map(|asset| asset["browser_download_url"].as_str())
                        .find(|url| {
                            url.starts_with("https://github.com/canek565/vido/releases/download/")
                                && url.ends_with("/Vido.flatpakref")
                        })
                    {
                        current.replace(url.to_string());
                    }
                },
            );
        }
        b.connect_clicked(move |_| {
            jobs::start(vec![
                "flatpak".into(),
                "install".into(),
                "--user".into(),
                "--or-update".into(),
                "--from".into(),
                reference.borrow().clone(),
            ]);
        });
        panel.prepend(&b);
        return;
    }
    if a.installed() || std::path::Path::new("/.flatpak-info").exists() {
        return;
    }
    let weak = panel.downgrade();
    task(
        move || pick(a),
        move |r| {
            let (Some(panel), Some((source, cmd))) = (weak.upgrade(), r) else {
                return;
            };
            let b = terminal_owned(cmd);
            b.set_label(&format!("{}  ·  {source}", tr("Установить")));
            if source.starts_with("AUR") {
                b.set_tooltip_text(Some(
                    "Проверьте PKGBUILD перед установкой. ClamAV проверяет только архив рецепта.",
                ))
            }
            b.add_css_class("primary");
            panel.prepend(&b);
        },
    )
}
