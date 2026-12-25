use super::*;

fn arch_family(release: &str) -> bool {
    release
        .lines()
        .filter_map(|line| line.split_once('='))
        .any(|(key, value)| {
            matches!(key, "ID" | "ID_LIKE")
                && value
                    .trim_matches(['"', '\''])
                    .split_ascii_whitespace()
                    .any(|id| {
                        matches!(
                            id,
                            "arch"
                                | "archlinux"
                                | "cachyos"
                                | "endeavouros"
                                | "manjaro"
                                | "garuda"
                                | "artix"
                        )
                    })
        })
}

pub fn helper() -> Option<&'static str> {
    ["yay", "paru"].into_iter().find(|name| exists(name))
}

pub fn offer(panel: &Panel) {
    if helper().is_some() || !exists("pacman") || std::path::Path::new("/.flatpak-info").exists() {
        return;
    }
    let release = ["/etc/os-release", "/usr/lib/os-release"]
        .iter()
        .find_map(|path| fs::read_to_string(path).ok())
        .unwrap_or_default();
    if !arch_family(&release) {
        return;
    }
    let box_ = Panel::new(Vertical, 10);
    box_.add_css_class("card");
    box_.append(&label("Помощник AUR", "head"));
    let text = label(
        "Для установки пакетов нужен yay или paru. Поиск работает без них.",
        "normal",
    );
    text.set_wrap(true);
    box_.append(&text);
    let buttons = Panel::new(Horizontal, 8);
    for name in ["yay", "paru"] {
        let b = terminal_owned(vec![
            "bash".into(),
            "-c".into(),
            include_str!("aur-helper.sh").into(),
            "orbit".into(),
            name.into(),
        ]);
        b.set_label(&format!("{} {name}", tr("Установить")));
        buttons.append(&b)
    }
    box_.append(&buttons);
    let note=label("Сначала проверим репозитории pacman. Если пакета нет, Orbit соберёт его из AUR. Продолжайте только если доверяете рецепту сборки. После установки откройте раздел заново.","hint");
    note.set_wrap(true);
    note.set_max_width_chars(85);
    box_.append(&note);
    panel.append(&box_);
}

#[test]
fn detect_arch() {
    for release in [
        "ID=arch",
        "ID=cachyos",
        "ID_LIKE=\"arch linux\"",
        "ID_LIKE='arch'",
    ] {
        assert!(arch_family(release))
    }
    for release in [
        "ID=debian",
        "PRETTY_NAME=Arch",
        "ID=archcrafty",
        "ID_LIKE=fedora",
    ] {
        assert!(!arch_family(release))
    }
}
