mod appearance;
mod arch_store;
mod aur_setup;
mod background;
mod collection;
mod community;
mod deb;
mod desktop;
mod developer;
mod discover;
mod disk_plan;
mod downloads;
mod feeds;
mod flatpak_setup;
mod following;
mod forges;
mod games;
mod github;
mod home;
mod inventory;
mod jobs;
mod launchers;
mod library;
mod live_actions;
mod maintenance;
mod multi_flatpak;
mod portable_settings;
mod profiles;
mod projects;
mod radar;
mod ratings;
mod recommend;
mod repos;
mod reviews;
mod revisions;
mod rollback;
mod safety;
mod snap_group;
mod snap_library;
mod snaps;
mod system;
mod transfers;
mod variants;
mod versions;
mod wine;
use gtk::{gdk, gio, glib, prelude::*, Box as Panel, Button, Label, Orientation::*};
use serde_json::Value;
use std::{fs, path::PathBuf, process::Command};
const VERSION: &str = env!("CARGO_PKG_VERSION");
const THEMES: &str = "Орбита 131724 20273a 82baff
Мята 0c1d20 163136 59dec1
Аврора 18152a 292443 ba9bff
Графит 171819 26282a 83e1bc
Полночь 080f1e 111e31 63cfff
Роза 211620 352333 ff97ba
Nord 242b38 354155 88c0d0
Dracula 222330 34354a bd93f9
Mocha 1e1e2e 313244 cba6f7
Macchiato 24273a 363a4f 8aadf4
Frappé 303446 414559 a6d189
Tokyo 1a1b26 252943 7aa2f7
Solarized 002b36 073642 2aa198
Gruvbox 282828 3c3836 fabd2f
Everforest 273433 354646 a7c080
Сакура 291f29 402c3c f5b6d6
Лава 211918 382523 ff9478
Янтарь 211e17 373123 ffd277
Лёд eaf1fa ffffff 2357a1
Бумага f6f1e8 fffcf5 865312";
fn config() -> PathBuf {
    glib::user_config_dir().join("orbit-store/theme")
}
fn theme(css: &gtk::CssProvider, i: usize) {
    let i = appearance::resolve(i);
    let p: Vec<_> = THEMES
        .lines()
        .nth(i)
        .unwrap_or(THEMES.lines().next().unwrap())
        .split_whitespace()
        .collect();
    let (bg, c, a) = (p[1], p[2], p[3]);
    let (left, right, _) = PALETTES[i];
    let a = appearance::accent(a);
    let ink = appearance::ink(&a);
    let padding = [6, 12, 18][appearance::size()];
    let fg = if i >= 18 { "202437" } else { "f3f6ff" };
    css.load_from_data(&format!("button.chip{{padding:5px 11px;border-radius:18px;min-height:20px;}} searchentry{{padding:6px 12px;}} headerbar{{background:#{bg};color:#{fg};}} .letter{{background:#4946a6;color:white;font-size:22px;border-radius:14px;}} window,.base{{background:#{bg};color:#{fg};}}
label{{color:inherit;}} button,entry,.side,.card{{background:#{c};color:#{fg};border:1px solid alpha(#{fg},.09);border-radius:14px;padding:11px;box-shadow:none;text-shadow:none;}}
.card.operation{{padding:4px 9px;}} .operation button{{padding:4px 9px;min-height:22px;}}
button:checked,button:hover,button.selected{{background:alpha(#{a},.18);border-color:#{a};color:#{a};}}
button.nav,button.selected{{padding:8px 11px;}}button.nav{{background:transparent;border-color:transparent;}}button.nav:hover{{background:alpha(#{a},.10);}}
.side{{border-radius:0;padding:12px 9px;}} .side scrollbar.vertical,.side scrollbar.vertical trough,.side scrollbar.vertical slider{{min-width:4px;padding:0;margin:0;border:0;}} .side scrollbar.vertical slider{{background:alpha(#{fg},.17);min-height:28px;}} .side scrollbar.vertical slider:hover{{background:alpha(#{a},.75);}} .side button.nav,.side button.selected{{padding:5px 10px;min-height:20px;}} .hero{{background:linear-gradient(115deg,#{left},#{right});color:white;padding:18px;border-radius:20px;}}
.rating{{font-size:13px;font-weight:bold;color:#{a};}} .title{{font-size:27px;font-weight:800;}} .head{{font-size:18px;font-weight:700;}} .strong{{font-size:15px;font-weight:700;}} .hint{{opacity:.74;font-size:13px;}}
.badge,.brand{{color:#{a};font-weight:bold;}}.badge{{background:alpha(#{a},.12);border-radius:8px;padding:4px 5px;font-size:11px;}}
scrollbar,scrollbar trough{{background:transparent;border:none;box-shadow:none;}} scrollbar slider{{background:alpha(#{fg},.3);border:2px solid transparent;border-radius:10px;min-width:6px;min-height:6px;}} scrollbar slider:hover{{background:alpha(#{a},.75);}} scrollbar.vertical{{min-width:10px;}} scrollbar.horizontal{{min-height:10px;}}
.primary{{background:#{a};color:#{ink};font-weight:bold;}} .tile{{padding:{padding}px;}} .orbit{{font-size:64px;}}"));
}
fn label(s: &str, class: &str) -> Label {
    let l = Label::new(Some(tr(s)));
    l.set_xalign(0.);
    l.add_css_class(class);
    l
}
fn button(s: &str, f: impl Fn() + 'static) -> Button {
    let b = Button::with_label(tr(s));
    b.connect_clicked(move |_| f());
    b
}
fn open(url: &str) {
    if let Err(e) = gio::AppInfo::launch_default_for_uri(url, None::<&gio::AppLaunchContext>) {
        eprintln!("{e}")
    }
}
fn link(title: &str, url: String) -> Button {
    let b = button(title, move || open(&url));
    b
}
fn exists(s: &str) -> bool {
    !s.is_empty() && glib::find_program_in_path(s).is_some()
}
fn get(url: &str) -> Option<Vec<u8>> {
    if !url.starts_with("https://") {
        return None;
    }
    let r = Command::new("curl")
        .args([
            "-q",
            "-fsSL",
            "--proto",
            "=https",
            "--max-time",
            "15",
            "--max-filesize",
            "12582912",
            url,
        ])
        .output()
        .ok()?;
    r.status.success().then_some(r.stdout)
}
fn json(url: &str) -> Value {
    get(url)
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
fn task<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static, done: impl FnOnce(T) + 'static) {
    glib::spawn_future_local(async move {
        if let Ok(v) = gio::spawn_blocking(f).await {
            done(v)
        }
    });
}
fn image(im: gtk::Image, url: String) {
    task(
        move || get(&url),
        move |data| {
            if let Some(d) = data {
                let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(d));
                if let Ok(p) = gtk::gdk_pixbuf::Pixbuf::from_stream_at_scale(
                    &stream,
                    96,
                    96,
                    true,
                    None::<&gio::Cancellable>,
                ) {
                    im.set_from_pixbuf(Some(&p))
                }
            }
        },
    )
}
#[derive(Clone, Copy, Default)]
struct App {
    local_image: &'static str,
    desktop: &'static str,
    developer: &'static str,
    arch: &'static str,
    cached: &'static str,
    cat: &'static str,
    name: &'static str,
    desc: &'static str,
    exe: &'static str,
    flat: &'static str,
    aur: &'static str,
    repo: &'static str,
    site: &'static str,
    portable: &'static str,
}
fn catalog() -> Vec<App> {
    include_str!("catalog.txt")
        .lines()
        .map(|s| {
            let mut v: Vec<_> = s.split('|').collect();
            v.resize(9, "");
            App {
                developer: "",
                local_image: "",
                desktop: "",
                arch: "",
                cached: "",
                cat: v[0],
                name: v[1],
                desc: v[2],
                exe: v[3],
                flat: v[4],
                aur: v[5],
                repo: v[6],
                site: v[7],
                portable: v[8],
            }
        })
        .collect()
}
impl App {
    fn installed(self) -> bool {
        !self.local_image.is_empty()
            || inventory::arch(self.arch)
            || inventory::arch(self.aur)
            || exists(self.exe)
            || self.flat_installed()
            || inventory::desktop(self).is_some()
    }
    fn flat_installed(self) -> bool {
        !profiles::flat_id(self).is_empty()
            && [
                glib::user_data_dir().join("flatpak/app"),
                PathBuf::from("/var/lib/flatpak/app"),
            ]
            .iter()
            .any(|p| p.join(profiles::flat_id(self)).join("current").exists())
    }
    fn sources(self) -> Vec<&'static str> {
        [
            (self.arch, "Arch"),
            (self.flat, "Flatpak"),
            (self.aur, "AUR"),
            (self.repo, "GitHub"),
            (
                forges::repo(self, forges::Source::GitLab).unwrap_or(""),
                "GitLab",
            ),
            (
                forges::repo(self, forges::Source::Codeberg).unwrap_or(""),
                "Codeberg",
            ),
            (self.repo, "ZIP"),
            (self.portable, "AppImage"),
            (self.local_image, "AppImage"),
        ]
        .into_iter()
        .filter_map(|(id, s)| (!id.is_empty()).then_some(s))
        .collect()
    }
    fn icon(self) -> gtk::Widget {
        let data: &'static [u8] = match self.name {
            _ if self.repo.eq_ignore_ascii_case("canek565/Orbit") => include_bytes!("orbit.svg"),
            _ if self.repo.eq_ignore_ascii_case("canek565/PulseDesk") => {
                include_bytes!("PulseDesk.png")
            }
            "Youtify" => include_bytes!("youtify.png"),
            "DriverRadar" => include_bytes!("DriverRadar.svg"),
            "izupro" => include_bytes!("favicon.ico"),
            "vido" => include_bytes!("vido.ico"),
            _ => &[],
        };
        if !data.is_empty() {
            let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_static(data));
            if let Ok(pb) = gtk::gdk_pixbuf::Pixbuf::from_stream_at_scale(
                &stream,
                48,
                48,
                true,
                None::<&gio::Cancellable>,
            ) {
                let i = gtk::Image::from_pixbuf(Some(&pb));
                i.set_pixel_size(48);
                return i.upcast();
            }
        }
        if !self.desktop.is_empty() {
            if let Some(icon) = gio::DesktopAppInfo::new(self.desktop).and_then(|d| d.icon()) {
                let im = gtk::Image::from_gicon(&icon);
                im.set_pixel_size(48);
                return im.upcast();
            }
        }
        if !self.flat.is_empty() {
            for root in roots() {
                let path = root.join(format!("icons/64x64/{}.png", self.flat));
                if path.exists() {
                    let i = gtk::Image::from_file(path);
                    i.set_pixel_size(52);
                    return i.upcast();
                }
            }
        }
        let im = gtk::Image::from_icon_name(if self.exe.is_empty() {
            "application-x-executable-symbolic"
        } else {
            self.exe
        });
        im.set_pixel_size(48);
        if !self.cached.is_empty() {
            let file = self.cached;
            let copy = im.clone();
            task(
                move || {
                    Command::new("djxl")
                        .args([file, "-", "--output_format=png", "--num_threads=1"])
                        .output()
                        .ok()
                        .filter(|r| r.status.success())
                        .map(|r| r.stdout)
                },
                move |bytes| {
                    if let Some(data) = bytes {
                        let stream =
                            gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(data));
                        if let Ok(pb) =
                            gtk::gdk_pixbuf::Pixbuf::from_stream(&stream, None::<&gio::Cancellable>)
                        {
                            copy.set_from_pixbuf(Some(&pb))
                        }
                    }
                },
            );
            return im.upcast();
        }
        let icons = gtk::IconTheme::for_display(&gdk::Display::default().unwrap());
        if !icons.has_icon(self.exe) {
            im.set_icon_name(Some("application-x-executable-symbolic"));
            if !self.flat.is_empty() {
                let id = self.flat;
                let w = im.downgrade();
                task(
                    move || {
                        json(&format!("https://flathub.org/api/v2/appstream/{id}"))["icon"]
                            .as_str()
                            .map(String::from)
                    },
                    move |url| {
                        if let (Some(i), Some(u)) = (w.upgrade(), url) {
                            image(i, u)
                        }
                    },
                )
            } else {
                let l = label(
                    &self.name.chars().next().unwrap_or('?').to_string(),
                    "letter",
                );
                l.set_size_request(48, 48);
                l.set_xalign(0.5);
                return l.upcast();
            }
        }
        im.upcast()
    }
}
fn terminal(args: Vec<&'static str>) -> Button {
    terminal_owned(args.into_iter().map(String::from).collect())
}
fn terminal_owned(args: Vec<String>) -> Button {
    let install = args.get(1).is_some_and(|x| {
        matches!(
            x.as_str(),
            "--aur-deb" | "--install-deb" | "install" | "uninstall" | "-S"
        )
    }) || (args[0] == "sudo"
        && args
            .get(2)
            .is_some_and(|x| matches!(x.as_str(), "-S" | "install" | "add" | "-R" | "remove")))
        || args[0] == "bash"
        || (args[0] == "sh"
            && args
                .get(2)
                .is_some_and(|s| s == include_str!("flatpak-setup.sh")));
    if install && !std::path::Path::new("/.flatpak-info").exists() {
        let b = Button::with_label(&args.join(" "));
        b.set_sensitive(exists(if args[0] == "sudo" {
            "pkexec"
        } else {
            &args[0]
        }));
        b.connect_clicked(move |_| jobs::start(args.clone()));
        return b;
    }
    if std::path::Path::new("/.flatpak-info").exists() {
        let cmd = args.join(" ");
        return button(&format!("⧉   {cmd}"), move || {
            gdk::Display::default().unwrap().clipboard().set_text(&cmd)
        });
    }
    let term = [
        "konsole",
        "gnome-terminal",
        "kgx",
        "xfce4-terminal",
        "x-terminal-emulator",
        "kitty",
        "alacritty",
        "xterm",
    ]
    .into_iter()
    .find(|x| exists(x));
    let b = button(&args.join(" "), {
        let args = args.clone();
        move || {
            if let Some(t) = term {
                let mut cmd = Command::new(t);
                match t {
                    "konsole" => {
                        cmd.args(["--hold", "-e"]);
                    }
                    "gnome-terminal" | "kgx" => {
                        cmd.arg("--");
                    }
                    "xfce4-terminal" => {
                        cmd.args(["--hold", "-x"]);
                    }
                    "kitty" => {}
                    _ => {
                        cmd.arg("-e");
                    }
                }
                let _ = cmd.args(&args).spawn();
            }
        }
    });
    if term.is_none() || !exists(&args[0]) {
        b.set_sensitive(false);
        b.set_tooltip_text(Some("Нужен терминал и указанный менеджер пакетов"))
    }
    b
}
fn releases(panel: &Panel, repo: &'static str, update: bool) {
    let status = label("Запрашиваем выпуски GitHub…", "hint");
    panel.append(&status);
    let weak = panel.downgrade();
    task(
        move || downloads::history(repo),
        move |data| {
            let Some(panel) = weak.upgrade() else { return };
            let Some(items) = data.as_array() else {
                status.set_text(tr("GitHub недоступен или исчерпан лимит запросов"));
                return;
            };
            if !update && !items.is_empty() {
                status.set_text("GitHub");
                versions::github(&panel, repo, data);
                return;
            }
            let Some(r) = items.iter().find(|v| !update || v["prerelease"] == false) else {
                status.set_text(tr("Пока нет опубликованных версий"));
                return;
            };
            let tag = r["tag_name"].as_str().unwrap_or("");
            if update {
                let Some(new) = semver::Version::parse(tag.trim_start_matches('v')).ok() else {
                    status.set_text(tr("Не удалось определить версию"));
                    return;
                };
                if new <= semver::Version::parse(VERSION).unwrap() {
                    status.set_text(tr("Установлена актуальная версия Orbit"));
                    return;
                }
            }
            if update {
                rollback::offer(&panel, r);
            }
            if update && downloads::show(&panel, repo, &serde_json::json!([r])) {
                status.set_text(&format!("Orbit Store   ·   {tag}"));
                return;
            }
            status.set_text(&format!("GitHub   ·   {tag}   ↓"));
            let mut count = 0;
            for asset in r["assets"].as_array().into_iter().flatten() {
                if let (Some(name), Some(url)) = (
                    asset["name"].as_str(),
                    asset["browser_download_url"].as_str(),
                ) {
                    if url.starts_with(&format!("https://github.com/{repo}/releases/download/")) {
                        let b = downloads::download(
                            name,
                            url,
                            asset["size"].as_u64(),
                            None,
                            asset["digest"].as_str(),
                        );
                        b.set_halign(gtk::Align::Start);
                        panel.append(&b);
                        count += 1
                    }
                }
            }
            if count == 0 {
                status.set_text(&format!("GitHub   ·   {tag}"))
            }
        },
    );
}
const YOUTIFY_SHOTS: [&[u8]; 6] = [
    include_bytes!("screenshots/youtify/1.png"),
    include_bytes!("screenshots/youtify/2.png"),
    include_bytes!("screenshots/youtify/3.png"),
    include_bytes!("screenshots/youtify/4.png"),
    include_bytes!("screenshots/youtify/5.png"),
    include_bytes!("screenshots/youtify/6.png"),
];
fn youtify_gallery(a: App) -> bool {
    a.repo.eq_ignore_ascii_case("canek565/youtify-site")
        || a.flat.eq_ignore_ascii_case("io.github.canek565.Youtify")
}
#[test]
fn youtify_gallery_assets() {
    assert!(youtify_gallery(catalog()[0]));
    for (i, data) in YOUTIFY_SHOTS.iter().enumerate() {
        assert!(data.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(!YOUTIFY_SHOTS[..i].contains(data));
    }
}
fn gallery(p: &Panel, a: App, description: Label) {
    let row = Panel::new(Horizontal, 12);
    let sc = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::External)
        .hexpand(true)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .child(&row)
        .build();
    let strip = Panel::new(Horizontal, 6);
    let adj = sc.hadjustment();
    for direction in [-1., 1.] {
        if direction > 0. {
            strip.append(&sc);
        }
        let pos = adj.clone();
        let arrow = button(if direction < 0. { "‹" } else { "›" }, move || {
            pos.set_value(pos.value() + direction * pos.page_size().min(476.));
        });
        arrow.set_valign(gtk::Align::Center);
        arrow.set_visible(false);
        let weak = arrow.downgrade();
        let update = move |a: &gtk::Adjustment| {
            if let Some(b) = weak.upgrade() {
                let max = a.upper() - a.page_size();
                if b.is_visible() != (max > 1.) {
                    let weak = b.downgrade();
                    let adj = a.clone();
                    glib::idle_add_local_once(move || {
                        if let Some(button) = weak.upgrade() {
                            button.set_visible(adj.upper() - adj.page_size() > 1.);
                        }
                    });
                }
                b.set_sensitive(if direction < 0. {
                    a.value() > 0.5
                } else {
                    a.value() < max - 0.5
                });
            }
        };
        adj.connect_changed(update.clone());
        adj.connect_value_changed(update);
        strip.append(&arrow);
    }
    p.append(&strip);
    let msg = label("Загрузка скриншотов…", "hint");
    row.append(&msg);
    let weak = row.downgrade();
    task(
        move || {
            let mut urls = vec![];
            let mut details = String::new();
            if youtify_gallery(a) {
                return (urls, details);
            }
            if a.repo == "canek565/DriverRadar" {
                urls.push("embedded:driver-radar".into());
            }
            if a.name == "izupro" {
                for file in ["preview", "tracks"] {
                    urls.push(format!(
                        "https://raw.githubusercontent.com/canek565/izupro/main/{file}.png"
                    ))
                }
            }
            if !a.flat.is_empty() {
                let v = json(&format!("https://flathub.org/api/v2/appstream/{}", a.flat));
                if let Some(html) = v["description"].as_str() {
                    let mut tags = false;
                    for c in html.chars() {
                        match c {
                            '<' => {
                                tags = true;
                                details.push(' ')
                            }
                            '>' => tags = false,
                            _ if !tags => details.push(c),
                            _ => (),
                        }
                    }
                }
                for s in v["screenshots"].as_array().into_iter().flatten().take(6) {
                    if let Some(url) = s["sizes"][0]["src"].as_str() {
                        if url.starts_with("https://dl.flathub.org/") {
                            urls.push(url.to_string())
                        }
                    }
                }
            }
            (urls, details)
        },
        move |(urls, details)| {
            if !details.is_empty() && (LANG.get() != 0 || a.name != "Kate") {
                let d = details
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .replace("&amp;", "&");
                if !d.is_empty() {
                    description.set_text(&d)
                }
            }
            let Some(row) = weak.upgrade() else { return };
            msg.set_text(tr("У проекта нет доступных скриншотов"));
            let photos = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
            let append_photo = || {
                let w = row.downgrade();
                let photos = photos.clone();
                let m = msg.clone();
                move |data: Option<Vec<u8>>| {
                    if let (Some(row), Some(bytes)) = (w.upgrade(), data) {
                        let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(
                            bytes.clone(),
                        ));
                        if let Ok(pb) = gtk::gdk_pixbuf::Pixbuf::from_stream_at_scale(
                            &stream,
                            440,
                            240,
                            true,
                            None::<&gio::Cancellable>,
                        ) {
                            m.set_visible(false);
                            let pic = gtk::Picture::for_pixbuf(&pb);
                            pic.set_can_shrink(false);
                            pic.set_size_request(pb.width(), pb.height());
                            let index = photos.borrow().len();
                            photos.borrow_mut().push(bytes);
                            let parent = row.downgrade();
                            let b = button("", move || {
                                if let Some(w) = parent
                                    .upgrade()
                                    .and_then(|r| r.ancestor(gtk::Stack::static_type()))
                                    .and_then(|r| r.downcast::<gtk::Stack>().ok())
                                {
                                    viewer(&w, index, photos.clone())
                                }
                            });
                            b.set_child(Some(&pic));
                            row.append(&b)
                        }
                    }
                }
            };
            if youtify_gallery(a) {
                for image in YOUTIFY_SHOTS {
                    append_photo()(Some(image.to_vec()));
                }
            }
            for u in urls {
                task(
                    move || {
                        if u == "embedded:driver-radar" {
                            Some(include_bytes!("driver-radar.png").to_vec())
                        } else {
                            get(&u)
                        }
                    },
                    append_photo(),
                )
            }
        },
    )
}
fn pop(stack: &gtk::Stack, target: &str) {
    stack.set_visible_child_name(target);
    for name in ["viewer", "profile", "detail"] {
        if target == "detail" && name == "detail" {
            continue;
        }
        if let Some(c) = stack.child_by_name(name) {
            stack.remove(&c)
        }
    }
}
fn detail(a: App, stack: &gtk::Stack) {
    detail_variant(std::rc::Rc::new(vec![a]), 0, stack)
}
fn detail_variant(variants: std::rc::Rc<Vec<App>>, index: usize, stack: &gtk::Stack) {
    let a = variants[index];
    inventory::reset();
    let p = Panel::new(Vertical, 14);
    pad(&p, 24);
    let weak = stack.downgrade();
    let back = button("←  Назад", move || {
        if let Some(stack) = weak.upgrade() {
            pop(&stack, "list")
        }
    });
    back.set_halign(gtk::Align::Start);
    p.append(&back);
    variants::picker(&p, stack, variants, index);
    let row = Panel::new(Horizontal, 16);
    row.append(&a.icon());
    let info = Panel::new(Vertical, 4);
    info.set_hexpand(true);
    info.append(&label(a.name, "title"));
    let about = label(a.desc, "hint");
    about.set_wrap(true);
    about.set_max_width_chars(52);
    info.append(&about);
    downloads::platforms(a, &info);
    row.append(&info);
    let actions = Panel::new(Vertical, 6);
    actions.set_valign(gtk::Align::Center);
    actions.append(&profiles::creator(a));
    live_actions::bind(&actions, move |panel| recommend::append(panel, a));
    actions.append(&library::favorite(a));
    collection::control(&actions, a);
    row.append(&actions);
    p.append(&row);
    row.add_css_class("card");
    live_actions::bind(&p, move |panel| profiles::remove_controls(panel, a));
    let tags = Panel::new(Horizontal, 6);
    for src in a.sources() {
        tags.append(&label(src, "badge"))
    }
    info.append(&tags);
    info.append(&ratings::badge(a, true));
    discover::details(&info, a);
    if let Some(n) = popularity(a.flat) {
        info.append(&label(
            &format!("Flathub · {n} {}", tr("установок за месяц")),
            "hint",
        ))
    }
    let section = Panel::new(Vertical, 10);
    let text = Panel::new(Vertical, 5);
    text.add_css_class("card");
    text.set_hexpand(true);
    let heading = Panel::new(Horizontal, 10);
    let heading_label = label("О приложении", "strong");
    heading_label.set_hexpand(true);
    heading.append(&heading_label);
    let more = gtk::ToggleButton::with_label(tr("Подробнее"));
    more.add_css_class("chip");
    more.set_visible(false);
    heading.append(&more);
    text.append(&heading);
    let content = if LANG.get() != 0 {
        tr(a.desc)
    } else {
        match a.name{
"Kate"=>"Текстовый редактор KDE для работы с кодом и проектами. Открывайте несколько файлов рядом, ищите по всему проекту и редактируйте сразу несколько строк. Kate поддерживает подсветку синтаксиса, Git, языковые серверы и встроенный терминал.",
"DriverRadar"=>"Проверяйте драйверы видеокарт и микрокод процессора в Linux. DriverRadar показывает устройства PCI, активные драйверы и версии пакетов, а также объясняет причины блокировки обновлений.",
"Youtify"=>"Музыкальный плеер. Ищите музыку в нескольких сервисах, собирайте плейлисты, слушайте персональные миксы и следите за синхронными текстами песен.",
"izupro"=>"Изучайте программирование на практике с помощью задач и небольших проектов. Сохраняйте профиль и продолжайте обучение на Linux или Windows.",
"vido"=>"Загрузчик видео и аудио. Поддерживает очереди, историю загрузок, экспорт MP3 и выбор качества видео.",
_=>a.desc}
    };
    let description = label(content, "normal");
    description.set_wrap(true);
    description.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    description.set_max_width_chars(76);
    description.set_lines(4);
    description.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let target = description.clone();
    more.connect_toggled(move |b| {
        let expanded = b.is_active();
        target.set_lines(if expanded { -1 } else { 4 });
        target.set_ellipsize(if expanded {
            gtk::pango::EllipsizeMode::None
        } else {
            gtk::pango::EllipsizeMode::End
        });
        b.set_label(tr(if expanded {
            "Свернуть"
        } else {
            "Подробнее"
        }));
    });
    let weak = more.downgrade();
    let desc = description.downgrade();
    glib::timeout_add_local(std::time::Duration::from_millis(250), move || {
        let (Some(b), Some(l)) = (weak.upgrade(), desc.upgrade()) else {
            return glib::ControlFlow::Break;
        };
        if l.is_mapped() && l.width() > 0 && !b.is_active() {
            b.set_visible(l.layout().is_ellipsized())
        }
        glib::ControlFlow::Continue
    });
    description.set_selectable(true);
    text.append(&description);
    if youtify_gallery(a) || !a.flat.is_empty() || matches!(a.name, "izupro" | "DriverRadar") {
        let pics = Panel::new(Vertical, 0);
        pics.set_hexpand(true);
        pics.set_width_request(330);
        gallery(&pics, a, description.clone());
        section.append(&pics)
    }
    section.append(&text);
    p.append(&section);
    reviews::detail(&p, a);
    community::detail(&p, a);
    if !a.sources().is_empty() {
        p.append(&label("Способы установки", "head"));
    }
    live_actions::bind(&p, move |p| {
        if !a.arch.is_empty() && !inventory::arch(a.arch) {
            p.append(&terminal(vec!["sudo", "pacman", "-S", a.arch]));
        }
        if !a.flat.is_empty() {
            let r = Panel::new(Horizontal, 10);
            r.append(&link(
                "Flathub ↗",
                format!("https://flathub.org/apps/{}", a.flat),
            ));
            if !a.flat_installed() && !flatpak_setup::offer(p) {
                r.append(&flatpak_setup::install(&[a.flat], p));
            }
            p.append(&r);
        }
        if !a.aur.is_empty() && !inventory::arch(a.aur) {
            let r = Panel::new(Horizontal, 10);
            r.append(&link(
                "AUR ↗",
                format!("https://aur.archlinux.org/packages/{}", a.aur),
            ));
            p.append(&r);
            scan_controls(p, a.aur);
            p.append(&label(
                "Только Arch и совместимые системы. Проверьте PKGBUILD перед сборкой.",
                "hint",
            ))
        }
    });
    if !a.flat.is_empty() {
        safety::permissions(&p, a.flat)
    }
    if !a.portable.is_empty() {
        p.append(&link(
            "AppImage  ·  выбрать на сайте разработчика ↗",
            a.portable.into(),
        ))
    }
    if !a.repo.is_empty() {
        let r = Panel::new(Horizontal, 10);
        r.append(&link("GitHub ↗", format!("https://github.com/{}", a.repo)));
        r.append(&link(
            "Все выпуски ↗",
            format!("https://github.com/{}/releases", a.repo),
        ));
        p.append(&r);
        let assets = Panel::new(Vertical, 8);
        p.append(&assets);
        if a.repo == "canek565/DriverRadar" {
            radar::section(&assets);
            radar::hardware(&assets)
        } else {
            releases(&assets, a.repo, false);
        }
        let extra = gtk::Expander::new(Some(tr("↓  ZIP с исходниками")));
        extra.set_child(Some(&downloads::download(
            &format!("{}-source.zip", a.repo.replace('/', "-")),
            &format!("https://github.com/{}/archive/HEAD.zip", a.repo),
            None,
            None,
            None,
        )));
        p.append(&extra);
    }
    forges::details(&p, a);
    library::similar(&p, a);
    let sc = gtk::ScrolledWindow::builder()
        .overlay_scrolling(false)
        .child(&p)
        .build();
    stack.add_named(&sc, Some("detail"));
    stack.set_visible_child_name("detail");
    back.grab_focus();
    let keys = gtk::EventControllerKey::new();
    let weak = stack.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape {
            if let Some(stack) = weak.upgrade() {
                pop(&stack, "list")
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    sc.add_controller(keys)
}
fn pad(p: &Panel, n: i32) {
    p.set_margin_top(n);
    p.set_margin_bottom(n);
    p.set_margin_start(n);
    p.set_margin_end(n)
}
fn grid() -> gtk::FlowBox {
    gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .column_spacing(6)
        .row_spacing(6)
        .min_children_per_line(1)
        .max_children_per_line(3)
        .build()
}
fn card(a: App) -> Button {
    group_card(vec![a])
}
fn group_card(items: Vec<App>) -> Button {
    let a = items[0];
    let mut sources = Vec::new();
    for item in &items {
        for source in item.sources() {
            if !sources.contains(&source) {
                sources.push(source)
            }
        }
    }
    let installed = items.iter().any(|item| item.installed());
    let variants = std::rc::Rc::new(items);
    let b = Button::new();
    b.connect_clicked(move |b| {
        if let Some(stack) = b
            .ancestor(gtk::Stack::static_type())
            .and_then(|c| c.downcast::<gtk::Stack>().ok())
        {
            if stack
                .visible_child_name()
                .as_deref()
                .is_some_and(|n| matches!(n, "profile" | "detail"))
            {
                pop(&stack, "list");
            }
            detail_variant(variants.clone(), 0, &stack)
        }
    });
    b.add_css_class("tile");

    let r = Panel::new(Horizontal, 12);
    let icon = a.icon();
    let n = appearance::size();
    let pixels = [36, 48, 64][n];
    if let Some(img) = icon.downcast_ref::<gtk::Image>() {
        img.set_pixel_size(pixels)
    } else {
        icon.set_size_request(pixels, pixels)
    }
    r.append(&icon);
    let col = Panel::new(Vertical, [2, 4, 7][n]);
    let title = label(a.name, "strong");
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title.set_max_width_chars([14, 18, 26][n]);
    let head = Panel::new(Horizontal, 6);
    title.set_hexpand(true);
    head.append(&title);
    head.append(&ratings::badge(a, false));
    col.set_hexpand(true);
    col.append(&head);
    let d = label(a.desc, "hint");
    d.set_ellipsize(gtk::pango::EllipsizeMode::End);
    d.set_max_width_chars([15, 21, 29][n]);
    d.set_tooltip_text(Some(tr(a.desc)));
    col.append(&d);
    downloads::platforms(a, &col);
    r.append(&col);

    let badges = Panel::new(Horizontal, 3);
    for s in sources {
        badges.append(&label(s, "badge"))
    }
    if installed {
        badges.append(&label("✓", "brand"))
    }
    col.append(&badges);
    b.set_child(Some(&r));
    b
}
fn render(body: &Panel, page: &'static str, q: &str, css: &gtk::CssProvider) {
    while let Some(c) = body.first_child() {
        body.remove(&c)
    }
    if page == "Система" {
        system::page(body);
        return;
    }
    if page == "Игры" {
        games::page(body, q);
        return;
    }
    if page == "Мой каталог" {
        collection::page(body, q);
        return;
    }
    if page == "Избранное" {
        library::favorites(body, q);
        return;
    }
    if page == "История" {
        library::history(body, q);
        return;
    }
    if page == "Pacman" {
        arch_store::page(body, q);
        return;
    }
    if page == "AUR" {
        aur_page(body, q);
        return;
    }
    if matches!(page, "Snap" | "APT") {
        repos::page(body, page, q);
        return;
    }
    if matches!(page, "AppImage" | "ZIP" | "DEB" | "RPM") {
        portable_page(body, q, page);
        return;
    }
    if matches!(
        page,
        "Обзор" | "Flatpak" | "Установлено" | "GitHub" | "GitLab" | "Codeberg"
    ) || page == "Главная" && !q.is_empty()
    {
        browse(
            body,
            if page == "Главная" {
                "Обзор"
            } else {
                page
            },
            if forges::Source::from_page(page).is_some() {
                q.trim().to_owned()
            } else {
                q.to_lowercase()
            },
            "Все",
            40,
            false,
        );
        return;
    }
    if page == "Настройки" {
        body.append(&label("Настройки", "title"));
        body.append(&label(&distro(), "brand"));
        let row = Panel::new(Horizontal, 14);
        row.append(&label(&format!("Orbit Store  ·  {VERSION}"), "head"));
        let area = Panel::new(Vertical, 8);
        let out = area.clone();
        let b = button("Обновить приложение", move || {
            while let Some(c) = out.first_child() {
                out.remove(&c)
            }
            releases(&out, "canek565/Orbit", true);
            if exists("pacman") {
                out.append(&terminal(vec!["sudo", "pacman", "-Syu", "orbit-store"]))
            } else if exists("apt") {
                out.append(&terminal(vec![
                    "sudo",
                    "apt",
                    "install",
                    "--only-upgrade",
                    "orbit-store",
                ]))
            }
        });
        b.add_css_class("primary");
        row.append(&b);
        body.append(&row);
        body.append(&area);
        rollback::settings(body);
        launchers::repair(body);
        portable_settings::settings(body);
        desktop::settings(body);
        background::settings(body);
        let languages = DICT.lines().next().unwrap().split('|').collect::<Vec<_>>();
        let chooser = gtk::DropDown::from_strings(&languages);
        chooser.set_selected(LANG.get() as u32);
        let row = Panel::new(Horizontal, 20);
        row.append(&label("Язык", "strong"));
        row.append(&chooser);
        body.append(&row);
        chooser.connect_selected_notify(|d| {
            let n = d.selected() as usize;
            if n >= 10 || n == LANG.get() {
                return;
            }
            LANG.set(n);
            let path = config().with_file_name("language");
            let _ = fs::create_dir_all(path.parent().unwrap());
            let _ = fs::write(path, n.to_string());
            if let Some(win) = d
                .root()
                .and_then(|x| x.downcast::<gtk::ApplicationWindow>().ok())
            {
                glib::idle_add_local_once(move || {
                    if let Some(app) = win.application() {
                        win.destroy();
                        ui(&app);
                    }
                });
            }
        });
        appearance::settings(body, css);
        body.append(&label("Цветовая тема", "head"));
        let g = grid();
        let active = appearance::selected();
        let sys = gtk::ToggleButton::with_label(tr("Следовать теме системы"));
        sys.set_active(active == 20);
        let provider = css.clone();
        sys.connect_toggled(move |b| {
            if b.is_active() && background::set("theme", 20) {
                theme(&provider, 20)
            }
        });
        body.append(&sys);
        let mut first = Some(sys);
        for (i, line) in THEMES.lines().enumerate() {
            let v: Vec<_> = line.split_whitespace().collect();
            let provider = css.clone();
            let b = gtk::ToggleButton::new();
            if let Some(f) = &first {
                b.set_group(Some(f))
            } else {
                first = Some(b.clone())
            }
            let name = v[0].to_string();
            let caption = label(&name, "strong");
            let p = Panel::new(Vertical, 8);
            p.append(&miniature(&v, i));
            p.append(&caption);
            let desc = if LANG.get() == 0 {
                PALETTES[i].2.to_string()
            } else {
                format!("#{}    ·    #{}", v[1], v[3])
            };
            let sub = label(&desc, "hint");
            sub.set_ellipsize(gtk::pango::EllipsizeMode::End);
            sub.set_max_width_chars(23);
            p.append(&sub);
            b.set_child(Some(&p));
            b.set_active(i == active);
            if i == active {
                caption.set_text(&format!("✓   {name}"))
            }
            b.connect_toggled(move |b| {
                if !b.is_active() {
                    caption.set_text(&name);
                    return;
                }
                caption.set_text(&format!("✓   {name}"));
                theme(&provider, i);
                let path = config();
                let _ = fs::create_dir_all(path.parent().unwrap());
                let _ = fs::write(path, i.to_string());
            });
            g.insert(&b, -1)
        }
        body.append(&g);
        return;
    }
    if page == "Обновления" {
        maintenance::updates(body);
        return;
    }
    if page == "Главная" && q.is_empty() {
        home::show(body)
    } else {
        body.append(&label(page, "title"))
    }

    let mut last = "";
    let mut g = grid();
    let mut featured = catalog();
    let pos = featured.iter().take_while(|a| a.cat == "canek565").count();
    featured.splice(pos..pos, projects::extra());
    let mut matches = Vec::new();
    for mut a in featured {
        if let Some(found) = extended()
            .iter()
            .find(|x| x.name == a.name && x.flat == a.flat)
        {
            a.arch = found.arch;
        }
        if !(matches!(page, "Главная" | "Обзор")
            || page == "Установлено" && a.installed()
            || a.sources().contains(&page))
        {
            continue;
        }
        if !a.aur.contains(&package_query(q))
            && !format!(
                "{} {} {} {} {} {}",
                a.aur,
                a.name,
                tr(a.desc),
                tr(a.cat),
                a.flat,
                a.repo
            )
            .to_lowercase()
            .contains(&q.to_lowercase())
        {
            continue;
        }
        matches.push(a);
    }
    for group in variants::group(matches) {
        let a = group[0];
        if a.cat != last {
            last = a.cat;
            let h = label(
                if last == "canek565" {
                    "Проекты canek565"
                } else {
                    last
                },
                "head",
            );
            h.set_margin_top(8);
            body.append(&h);
            g = grid();
            body.append(&g)
        }
        g.insert(&group_card(group), -1)
    }
    if page == "Главная" {
        let next = button("Перейти в обзор", || home::go("Обзор"));
        next.add_css_class("primary");
        next.set_margin_top(10);
        next.set_margin_bottom(14);
        next.set_halign(gtk::Align::Center);
        next.set_width_request(240);
        body.append(&next)
    }
    if last.is_empty() {
        body.append(&label("В каталоге нет совпадений", "hint"))
    }
}
fn logo(n: i32) -> gtk::Image {
    let data =
        gio::MemoryInputStream::from_bytes(&glib::Bytes::from_static(include_bytes!("orbit.svg")));
    let pb =
        gtk::gdk_pixbuf::Pixbuf::from_stream_at_scale(&data, n, n, true, None::<&gio::Cancellable>)
            .ok();
    let im = gtk::Image::from_pixbuf(pb.as_ref());
    im.set_pixel_size(n);
    im
}
fn ui(app: &gtk::Application) {
    ratings::init();
    discover::load();
    let win = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Orbit Store")
        .default_width(1240)
        .default_height(820)
        .build();
    win.set_icon_name(Some("io.github.canek565.Orbit"));
    let css = gtk::CssProvider::new();
    let _ = fs::create_dir_all(config().parent().unwrap());
    theme(&css, appearance::selected());
    appearance::watch(&win, &css);
    win.set_opacity(background::pref("opacity", 100).clamp(75, 100) as f64 / 100.);
    gtk::style_context_add_provider_for_display(
        &gdk::Display::default().unwrap(),
        &css,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let root = Panel::new(Horizontal, 0);
    let side = Panel::new(Vertical, 2);
    let rail = Panel::new(Vertical, 5);
    rail.add_css_class("side");
    rail.set_width_request(200);
    side.set_margin_end(6);
    let selection = std::rc::Rc::new(std::cell::RefCell::new(glib::WeakRef::<Button>::new()));
    let brand = Panel::new(Horizontal, 10);
    brand.append(&logo(42));
    brand.append(&label("Orbit Store", "head"));
    brand.set_margin_bottom(8);
    rail.append(&brand);
    let sidebar = gtk::ScrolledWindow::builder()
        .overlay_scrolling(false)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&side)
        .build();
    sidebar.set_vexpand(true);
    rail.append(&sidebar);
    root.append(&rail);
    let main = Panel::new(Vertical, 14);
    main.set_hexpand(true);
    pad(&main, 22);
    let stack = gtk::Stack::new();
    appearance::transition(&stack);
    stack.set_hexpand(true);
    stack.set_hhomogeneous(false);
    stack.set_vhomogeneous(false);
    stack.add_named(&main, Some("list"));
    root.append(&stack);
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some(tr("Поиск приложений и пакетов")));
    main.append(&search);
    let body = Panel::new(Vertical, 12);
    body.set_margin_end(8);
    let sc = gtk::ScrolledWindow::builder()
        .overlay_scrolling(false)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&body)
        .build();
    main.append(&sc);
    let page = std::rc::Rc::new(std::cell::Cell::new("Главная"));
    for (name, _icon) in [
        ("Главная", "go-home"),
        ("Обзор", "view-grid"),
        ("Игры", "applications-games"),
        ("Мой каталог", "folder"),
        ("Избранное", "starred"),
        ("История", "history"),
        ("Установлено", "emblem-ok"),
        ("Обновления", "view-refresh"),
        ("Система", "computer"),
        ("Flatpak", "folder"),
        ("Pacman", "folder"),
        ("AUR", "utilities-terminal"),
        ("GitHub", "folder-remote"),
        ("GitLab", "folder-remote"),
        ("Codeberg", "folder-remote"),
        ("ZIP", "folder"),
        ("DEB", "folder"),
        ("RPM", "folder"),
        ("Snap", "folder"),
        ("APT", "folder"),
        ("AppImage", "application-x-executable"),
        ("Настройки", "preferences-system"),
    ] {
        if name == "Pacman"
            && (!exists("pacman") || std::path::Path::new("/.flatpak-info").exists())
        {
            continue;
        }
        if name == "APT" && !deb::native() {
            continue;
        }
        if name == "Flatpak" {
            side.append(&label("ИСТОЧНИКИ", "hint"))
        }
        let b = Button::new();
        let r = Panel::new(Horizontal, 12);
        r.append(&nav_icon(name));
        r.append(&label(name, "normal"));
        if name == "Обновления" {
            radar::watch(&r)
        }
        b.set_child(Some(&r));
        b.add_css_class(if name == "Главная" {
            "selected"
        } else {
            "nav"
        });
        let (p, c, s, content, scroll) = (
            page.clone(),
            css.clone(),
            search.downgrade(),
            body.downgrade(),
            sc.downgrade(),
        );
        let weak_stack = stack.downgrade();
        let active = selection.clone();
        if name == "Главная" {
            active.replace(b.downgrade());
        }
        b.connect_clicked(move |b| {
            if let Some(stack) = weak_stack.upgrade() {
                pop(&stack, "list")
            }
            if let Some(old) = active.replace(b.downgrade()).upgrade() {
                old.remove_css_class("selected");
                old.add_css_class("nav")
            }
            b.remove_css_class("nav");
            b.add_css_class("selected");
            inventory::reset();
            p.set(name);
            let s = s.upgrade().unwrap();
            s.set_text("");
            s.set_visible(!matches!(name, "Настройки" | "Обновления" | "Система"));
            scroll.upgrade().unwrap().vadjustment().set_value(0.);
            render(&content.upgrade().unwrap(), name, "", &c)
        });
        home::remember(name, &b);
        if name == "Настройки" {
            rail.append(&b)
        } else {
            side.append(&b)
        }
    }
    let favpage = page.clone();
    let favbody = body.downgrade();
    let entry = search.downgrade();
    main.connect_map(move |_| {
        if matches!(favpage.get(), "Избранное" | "Мой каталог") {
            if let (Some(p), Some(entry)) = (favbody.upgrade(), entry.upgrade()) {
                while let Some(w) = p.first_child() {
                    p.remove(&w)
                }
                if favpage.get() == "Мой каталог" {
                    collection::page(&p, &entry.text())
                } else {
                    library::favorites(&p, &entry.text())
                }
            }
        }
    });
    let current = page.clone();
    let container = body.downgrade();
    let input = search.downgrade();
    let style = css.clone();
    projects::init(move || {
        if matches!(
            current.get(),
            "Главная" | "GitHub" | "Обзор" | "Flatpak" | "AUR"
        ) {
            if let (Some(p), Some(q)) = (container.upgrade(), input.upgrade()) {
                if current.get() == "GitHub" && !q.text().is_empty() {
                    return;
                }
                render(&p, current.get(), &q.text(), &style)
            }
        }
    });
    following::init();
    feeds::init();
    let os = label(&distro(), "badge");
    os.set_max_width_chars(22);
    os.set_ellipsize(gtk::pango::EllipsizeMode::End);
    rail.append(&os);
    rail.append(&label(&format!("    v{VERSION}   ·   canek565"), "hint"));
    render(&body, "Главная", "", &css);
    search.connect_search_changed(move |s| render(&body, page.get(), &s.text(), &css));
    let outer = jobs::mount(&root);
    transfers::mount(&outer);
    win.set_child(Some(&outer));
    background::init();
    launchers::startup();
    win.connect_close_request(|w| {
        if background::hide() {
            w.hide();
            return glib::Propagation::Stop;
        }
        transfers::shutdown();
        glib::Propagation::Proceed
    });
    win.present();
}
fn install_user() -> std::io::Result<()> {
    let bin = glib::home_dir().join(".local/bin/orbit-store");
    let data = glib::user_data_dir();
    let icon = data.join("icons/hicolor/scalable/apps/io.github.canek565.Orbit.svg");
    let launcher = data.join("applications/io.github.canek565.Orbit.desktop");
    for path in [&bin, &icon, &launcher] {
        fs::create_dir_all(path.parent().unwrap())?
    }
    let exe = std::env::current_exe()?;
    if exe != bin {
        rollback::install(&exe)?;
    }
    fs::write(icon, include_bytes!("orbit.svg"))?;
    let entry = include_str!("io.github.canek565.Orbit.desktop")
        .replace("Exec=orbit-store", &format!("Exec=\"{}\"", bin.display()));
    fs::write(launcher, entry)?;
    if exists("kpackagetool6") {
        desktop::install()?;
    }
    println!("Orbit Store · {}", bin.display());
    Ok(())
}
fn main() -> glib::ExitCode {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--repair-menu")) {
        return match launchers::sync() {
            Ok(n) => {
                println!("Ярлыки · {n}");
                glib::ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{e}");
                glib::ExitCode::FAILURE
            }
        };
    }

    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--install")) {
        return match install_user() {
            Ok(()) => glib::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                glib::ExitCode::FAILURE
            }
        };
    }

    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--aur-deb")) {
        return match deb::aur_install(&std::env::args().nth(2).unwrap_or_default()) {
            Ok(()) => glib::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                glib::ExitCode::FAILURE
            }
        };
    }

    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--install-deb")) {
        let Some(file) = std::env::args_os().nth(2) else {
            return glib::ExitCode::FAILURE;
        };
        return match deb::install(std::path::Path::new(&file)) {
            Ok(()) => glib::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                glib::ExitCode::FAILURE
            }
        };
    }
    glib::set_prgname(Some("io.github.canek565.Orbit"));
    let app = gtk::Application::builder()
        .application_id("io.github.canek565.Orbit")
        .build();
    app.connect_startup(background::tray);
    desktop::actions(&app);
    app.connect_activate(|app| {
        if let Some(w) = app
            .active_window()
            .or_else(|| app.windows().into_iter().next())
        {
            w.present()
        } else {
            ui(app)
        }
    });
    app.set_flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE);
    app.connect_command_line(|app, cmd| {
        app.activate();
        if cmd.arguments().get(1).is_some_and(|arg| arg == "--updates") {
            home::go("Обновления")
        }
        glib::ExitCode::SUCCESS
    });
    app.run()
}
#[test]
fn data() {
    assert_eq!(THEMES.lines().count(), 20);
    for a in catalog() {
        assert!(!a.sources().is_empty());
        assert_eq!(a.repo.is_empty(), !a.sources().contains(&"ZIP"));
    }
}
thread_local! {static LANG:std::cell::Cell<usize>=std::cell::Cell::new(fs::read_to_string(config().with_file_name("language")).ok().and_then(|s|s.parse().ok()).filter(|n|*n<10).unwrap_or(0));}
const DICT: &str = include_str!("languages.txt");
fn tr(s: &str) -> &str {
    let n = LANG.get();
    if n == 0 {
        return s;
    }
    DICT.lines()
        .find_map(|line| {
            let mut fields = line.split('|');
            if fields.next() == Some(s) {
                fields.nth(n - 1)
            } else {
                None
            }
        })
        .unwrap_or(s)
}
fn nav_icon(name: &str) -> gtk::Image {
    let path=match name{
"Избранное"=>"M12 21L3 12C-3 4 7 0 12 7C17 0 27 4 21 12Z",
"История"=>"M3 12A9 9 0 1 0 6 5L3 8 M3 3V8H8 M12 7V12L16 15",
"Главная"=>"M3 10L12 3 21 10V21H15V14H9V21H3Z",
"Система"=>"M3 4H21V16H3Z M12 16V20 M7 20H17",
"Мой каталог"=>"M3 4H9V10H3Z M3 14H9V20H3Z M13 14H20V20H13Z M16 3V11 M12 7H20",
"Игры"=>"M7 5H17Q20 5 21 11L22 17Q21 21 18 18L15 15H9L6 18Q3 21 2 17L3 11Q4 5 7 5Z M5 10H11 M8 7V13 M16 11H17 M18 8H19",
"Обзор"=>"M3 3H10V10H3Z M14 3H21V10H14Z M3 14H10V21H3Z M14 14H21V21H14Z",
"Установлено"=>"M21 12A9 9 0 1 1 12 3Q15 3 17 4 M8 11L12 15 21 5",
"Обновления"=>"M4 10A8 8 0 0 1 19 8L20 9 M20 4V9H15 M20 14A8 8 0 0 1 5 16L4 15H9 M4 15V20",
"Pacman"|"Flatpak"=>"M2 7L12 2 22 7V17L12 22 2 17Z M2 7L12 12 22 7 M12 12V22 M7 5L17 10",
"AUR"=>"M2 21L12 2 22 21 15 18Q12 9 9 18Z M7 11L12 14",
"GitLab"=>"M12 22L2 14 5 3 8 10H16L19 3 22 14Z M8 10L12 22 16 10",
"Codeberg"=>"M2 17A10 10 0 1 1 22 17L12 6Z M12 6L17 20 22 17",
"GitHub"=>"M9 21V18Q9 16 10 16C2 15 3 8 5 7L5 3 9 5Q12 4 15 5L19 3 19 7C22 11 20 15 14 16Q15 16 15 18V21 M9 19C4 21 6 17 3 17",
"RPM"|"APT"|"DEB"=>"M3 7L12 2 21 7V17L12 22 3 17Z M3 7L12 12 21 7 M12 12V22 M8 5L17 10",
"Snap"=>"M3 4L17 10L10 20Z M3 4L10 12L17 10L18 4L22 7L17 10",
"ZIP"=>"M5 2H15L20 7V22H5Z M15 2V7H20 M10 3H12 M12 6H14 M10 9H12 M12 12H14 M10 15H14V18H10Z",
"AppImage"=>"M3 7L7 3H17L21 7V20H3Z M3 7H21 M12 10V17 M9 14L12 17 15 14",
_=>"M2 7H7 M11 7H22 M7 5H11V9H7Z M2 17H13 M17 17H22 M13 15H17V19H13Z"};
    let svg=format!("<svg xmlns='http://www.w3.org/2000/svg' width='40' height='40' viewBox='0 0 24 24'><path d='{path}' stroke='#659cef' stroke-width='1.9' stroke-linejoin='round' stroke-linecap='round' fill='none'/></svg>");
    let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(svg.into_bytes()));
    let pb = gtk::gdk_pixbuf::Pixbuf::from_stream(&stream, None::<&gio::Cancellable>).ok();
    let i = gtk::Image::from_pixbuf(pb.as_ref());
    i.set_pixel_size(20);
    i
}
#[test]
fn translations() {
    for line in DICT.lines() {
        assert_eq!(line.split('|').count(), 10, "{line}");
    }
    LANG.set(1);
    assert_eq!(tr("Настройки"), "Settings");
}
const CATS: [&str; 11] = [
    "Все",
    "Интернет",
    "Мультимедиа",
    "Графика",
    "Игры",
    "Офис",
    "Разработка",
    "Образование",
    "Наука",
    "Система",
    "Утилиты",
];
fn roots() -> [PathBuf; 2] {
    [
        glib::user_data_dir().join("flatpak"),
        PathBuf::from("/var/lib/flatpak"),
    ]
    .map(|p| {
        p.join("appstream/flathub")
            .join(std::env::consts::ARCH)
            .join("active")
    })
}
fn flat_match(list: &[App], pkg: &str, component: &str, name: &str, site: &str) -> Option<usize> {
    let component = component.trim_end_matches(".desktop");
    let mut best = 0;
    let mut found = None;
    for (i, a) in list.iter().enumerate() {
        if a.flat.is_empty() || !a.arch.is_empty() {
            continue;
        }
        let score = if a.flat.eq_ignore_ascii_case(component) {
            3
        } else if a.exe == pkg || (a.flat == "com.discordapp.Discord" && pkg == "discord") {
            2
        } else if a.name.eq_ignore_ascii_case(name)
            && ((component.eq_ignore_ascii_case(pkg)
                && a.flat
                    .rsplit('.')
                    .next()
                    .is_some_and(|tail| tail.eq_ignore_ascii_case(pkg)))
                || (!site.is_empty()
                    && !matches!(
                        site,
                        "archlinux.org"
                            | "flathub.org"
                            | "github.com"
                            | "gitlab.com"
                            | "sourceforge.net"
                            | "codeberg.org"
                    )
                    && a.site == site
                    && a.flat
                        .rsplit('.')
                        .next()
                        .is_some_and(|tail| tail.eq_ignore_ascii_case(component))))
        {
            1
        } else {
            continue;
        };
        if score > best {
            found = Some(i);
            best = score
        } else if score == best {
            found = None
        }
    }
    found
}
#[test]
fn merge_sources() {
    let a = App {
        flat: "org.tuxfamily.hatari",
        name: "Hatari",
        ..App::default()
    };
    assert_eq!(
        flat_match(&[a], "hatari", "hatari.desktop", "Hatari", ""),
        Some(0)
    );
    assert_eq!(
        flat_match(&[a], "other", "other.desktop", "Hatari", ""),
        None
    );
    assert_eq!(
        flat_match(&[a, a], "hatari", "hatari.desktop", "Hatari", ""),
        None
    );
}
#[test]
#[ignore = "requires both local AppStream indexes"]
fn merged_games() {
    for name in ["Hatari", "Hedgewars"] {
        let rows = extended()
            .iter()
            .filter(|a| a.name == name)
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].arch, name.to_lowercase());
        assert!(!rows[0].flat.is_empty());
        println!("{} {} {}", name, rows[0].flat, rows[0].arch);
    }
}
fn extended() -> &'static [App] {
    static LIST: std::sync::OnceLock<Vec<App>> = std::sync::OnceLock::new();
    LIST.get_or_init(|| {
        let mut list = catalog();
        let lang = ["ru", "en", "uk", "de", "fr", "es", "pt", "it", "pl", "tr"][LANG.get()];
        let flatxml = roots()
            .iter()
            .find_map(|r| fs::read_to_string(r.join("appstream.xml")).ok());
        let archxml = if exists("pacman") {
            Command::new("gzip")
                .args(["-dc", "/usr/share/swcatalog/xml/extra.xml.gz"])
                .output()
                .ok()
                .and_then(|o| String::from_utf8(o.stdout).ok())
        } else {
            None
        };
        for (arch, xml) in [(false, flatxml), (true, archxml)] {
            let Some(xml) = xml else { continue };
            let mut seen: std::collections::HashSet<String> =
                list.iter().map(|a| a.flat.to_string()).collect();
            for part in xml
                .split("<component type=\"desktop-application\">")
                .skip(1)
            {
                let Some((block, _)) = part.split_once("</component>") else {
                    continue;
                };
                let full = format!("<component>{block}</component>");
                let Ok(doc) = roxmltree::Document::parse(&full) else {
                    continue;
                };
                let root = doc.root_element();
                let field = |key: &str| {
                    root.children()
                        .filter(|n| n.has_tag_name(key))
                        .min_by_key(|n| {
                            match n.attribute(("http://www.w3.org/XML/1998/namespace", "lang")) {
                                Some(s) if s == lang => 0,
                                None => 1,
                                _ => 2,
                            }
                        })
                        .and_then(|n| n.text())
                        .unwrap_or("")
                };
                let Some(id) = (if arch {
                    Some(field("pkgname"))
                } else {
                    field("bundle").split('/').nth(1)
                }) else {
                    continue;
                };
                if id.len() > 160
                    || !id.starts_with(|c: char| c.is_ascii_alphanumeric())
                    || !id
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"._+-".contains(&c))
                    || field("name").is_empty()
                {
                    continue;
                }
                discover::record(id, root, arch);
                forges::record(id, root, arch);
                if root
                    .descendants()
                    .any(|n| n.has_tag_name("category") && n.text() == Some("Emulator"))
                {
                    games::mark(id)
                }
                if !seen.insert(id.into()) {
                    continue;
                }
                let cat = root
                    .descendants()
                    .filter(|n| n.has_tag_name("category"))
                    .find_map(|n| {
                        [
                            "Network",
                            "AudioVideo",
                            "Graphics",
                            "Game",
                            "Office",
                            "Development",
                            "Education",
                            "Science",
                            "System",
                            "Utility",
                        ]
                        .iter()
                        .position(|s| Some(*s) == n.text())
                    })
                    .unwrap_or(9);
                let save = |s: &str| -> &'static str { Box::leak(s.to_string().into_boxed_str()) };
                let site = root
                    .children()
                    .find(|n| n.has_tag_name("url") && n.attribute("type") == Some("homepage"))
                    .and_then(|n| n.text())
                    .and_then(|s| s.strip_prefix("https://"))
                    .and_then(|s| s.split('/').next())
                    .unwrap_or(if arch { "archlinux.org" } else { "flathub.org" });
                let mut path = String::new();
                if arch {
                    if let Some(index) = flat_match(&list, id, field("id"), field("name"), site) {
                        let found = &mut list[index];
                        found.arch = save(id);
                        if found.repo.is_empty() {
                            found.repo = following::metadata(root)
                        }
                        continue;
                    }
                    let icon = field("icon");
                    if icon.ends_with(".jxl") && !icon.contains('/') {
                        path =
                            format!("/usr/share/swcatalog/icons/archlinux-arch-extra/64x64/{icon}");
                    }
                }
                list.push(App {
                    local_image: "",
                    desktop: save(field("launchable")),
                    developer: save(
                        root.children()
                            .find(|n| n.has_tag_name("developer"))
                            .and_then(|n| n.children().find(|c| c.has_tag_name("name")))
                            .and_then(|n| n.text())
                            .unwrap_or(field("developer_name")),
                    ),
                    arch: if arch { save(id) } else { "" },
                    cached: save(&path),
                    name: save(field("name")),
                    desc: save(field("summary")),
                    flat: if arch { "" } else { save(id) },
                    cat: CATS[cat + 1],
                    exe: "",
                    aur: "",
                    repo: following::metadata(root),
                    site: save(site),
                    portable: "",
                });
            }
        }
        inventory::native_ids(&mut list);
        list.sort_by_cached_key(|a| a.name.to_lowercase());
        list
    })
}
fn category(a: App) -> &'static str {
    match a.cat {
        "Музыка" => "Мультимедиа",
        "Браузеры" => "Интернет",
        "Творчество" => "Графика",
        "Инструменты" => "Утилиты",
        s => s,
    }
}
fn browse(p: &Panel, page: &'static str, q: String, cat: &'static str, limit: usize, select: bool) {
    while let Some(c) = p.first_child() {
        p.remove(&c)
    }
    let local;
    let source = if page == "Установлено" {
        local = inventory::list();
        local.as_slice()
    } else {
        local = projects::all();
        local.as_slice()
    };
    let forge = forges::Source::from_page(page);
    let base = |a: &App| {
        if let Some(source) = forge {
            if forges::repo(*a, source).is_none() {
                return false;
            }
        }
        (page != "GitHub" || !a.repo.is_empty())
            && (page != "Flatpak" || !a.flat.is_empty())
            && (cat == "Все" || category(*a) == cat)
            && discover::matches(page, *a)
    };
    let original = q.clone();
    let q = q.to_lowercase();
    let package = package_query(&q);
    let mut list = source
        .iter()
        .copied()
        .filter(|a| {
            base(a)
                && (q.is_empty()
                    || forge
                        .and_then(|f| forges::repo(*a, f))
                        .is_some_and(|r| r.to_lowercase().contains(&q))
                    || a.aur.contains(&package)
                    || format!("{} {} {} {} {}", a.name, a.flat, a.repo, tr(a.desc), a.arch)
                        .to_lowercase()
                        .contains(&q))
        })
        .collect::<Vec<_>>();
    let fuzzy = list.is_empty() && (4..=48).contains(&q.chars().count());
    if fuzzy {
        list.extend(
            source
                .iter()
                .copied()
                .filter(|a| base(a) && discover::similar(&q, *a)),
        )
    }
    if page == "GitHub" {
        let mut seen = std::collections::HashSet::new();
        list.retain(|a| !a.repo.is_empty() && seen.insert(a.repo.to_ascii_lowercase()));
    }
    let q = original;
    let head = Panel::new(Horizontal, 12);
    let title = label(page, "title");
    title.set_hexpand(true);
    head.append(&title);
    let count = label("", "hint");
    head.append(&count);
    let sort = gtk::DropDown::from_strings(&[
        tr("По алфавиту"),
        tr("По популярности"),
        tr("По оценкам"),
        tr("По числу оценок"),
        tr("Сначала свежие"),
        tr("Сначала маленькие"),
        tr("Сначала большие"),
        tr("По моим оценкам"),
        tr("По размеру на диске"),
    ]);
    sort.set_selected(SORT_MODE.get());
    head.append(&sort);
    match SORT_MODE.get() {
        7 => reviews::sort(&mut list),
        8 => {
            sort.set_tooltip_text(Some("Flatpak · без общих сред выполнения"));
            discover::sort(&mut list, 8)
        }
        mode @ 4..=6 => discover::sort(&mut list, mode),
        1 => {
            sort.set_tooltip_text(Some(
                "Flathub · установки за последний месяц. Без статистики — в конце.",
            ));
            list.sort_by_key(|a| std::cmp::Reverse(popularity(a.flat)))
        }
        2 | 3 => {
            sort.set_tooltip_text(Some("GNOME ODRS · ★ 5 → 1"));
            let weak = sort.downgrade();
            let body = p.downgrade();
            let query = q.clone();
            ratings::sort(&mut list, SORT_MODE.get() == 3, move || {
                if let (Some(sort), Some(p)) = (weak.upgrade(), body.upgrade()) {
                    if !select && matches!(sort.selected(), 2 | 3) && sort.is_ancestor(&p) {
                        browse(&p, page, query, cat, limit, select)
                    }
                }
            });
        }
        _ => (),
    }
    let weak = p.downgrade();
    let query = q.clone();
    sort.connect_selected_notify(move |s| {
        SORT_MODE.set(s.selected());
        if let Some(p) = weak.upgrade() {
            let q = query.clone();
            glib::idle_add_local_once(move || browse(&p, page, q, cat, 40, select));
        }
    });
    let redraw = |filter, n, multi| {
        let w = p.downgrade();
        let query = q.clone();
        move || {
            if let Some(p) = w.upgrade() {
                browse(&p, page, query.clone(), filter, n, multi)
            }
        }
    };
    head.append(&button(
        if select {
            "Готово"
        } else {
            "Выбрать"
        },
        redraw(cat, limit, !select),
    ));
    let change = redraw(cat, limit, select);
    let view = button(if LIST_VIEW.get() { "▦" } else { "☰" }, move || {
        LIST_VIEW.set(!LIST_VIEW.get());
        change()
    });
    view.set_tooltip_text(Some(tr("Сетка / список")));
    head.append(&view);
    p.append(&head);
    if let Some(f) = forge {
        forges::online(p, f, &q);
    }
    if page == "GitHub" {
        following::controls(p);
        github::online(p, &q);
    }
    if page == "Flatpak" {
        flatpak_setup::offer(p);
    }
    let filters = gtk::FlowBox::builder()
        .max_children_per_line(12)
        .min_children_per_line(1)
        .selection_mode(gtk::SelectionMode::None)
        .build();
    for c in CATS {
        let b = button(c, redraw(c, 40, select));
        b.add_css_class(if cat == c { "primary" } else { "chip" });
        b.add_css_class("chip");
        filters.insert(&b, -1)
    }
    p.append(&filters);
    discover::controls(p, page, redraw(cat, limit, select));
    if fuzzy && !list.is_empty() {
        p.append(&label("Возможно, вы искали", "head"))
    }
    if select {
        multi_flatpak::show(
            p,
            list,
            page == "Установлено",
            count,
            redraw(cat, limit, false),
        );
        return;
    }
    let g = grid();
    g.set_max_children_per_line(if LIST_VIEW.get() { 1 } else { 5 });
    p.append(&g);
    let list = variants::group(list);
    count.set_text(&format!("{} {}", list.len(), tr("приложений")));
    let empty = list.is_empty();
    let iter = std::cell::RefCell::new(list.into_iter());
    let more = Button::new();
    more.connect_clicked(move |b| {
        let mut items = iter.borrow_mut();
        for group in items.by_ref().take(limit) {
            let r = Panel::new(Horizontal, 4);
            let b = group_card(group);
            b.set_hexpand(true);
            r.append(&b);
            g.insert(&r, -1)
        }
        b.set_sensitive(items.len() > 0)
    });
    autoload(p, more);
    if empty {
        p.append(&label("В каталоге нет совпадений", "hint"))
    }
}
fn viewer(stack: &gtk::Stack, start: usize, photos: std::rc::Rc<std::cell::RefCell<Vec<Vec<u8>>>>) {
    let p = Panel::new(Vertical, 10);
    pad(&p, 12);
    let pic = gtk::Picture::new();
    pic.set_vexpand(true);
    p.append(&pic);
    let row = Panel::new(Horizontal, 18);
    row.set_halign(gtk::Align::Center);
    let counter = label("", "strong");
    let count_label = counter.clone();
    let at = std::cell::Cell::new(start);
    let show = std::rc::Rc::new(move |step: i32| {
        let images = photos.borrow();
        let n = images.len() as i32;
        let i = (at.get() as i32 + step).rem_euclid(n) as usize;
        at.set(i);
        counter.set_text(&format!("{} / {}", i + 1, n));
        let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from(&images[i][..]));
        if let Ok(pb) = gtk::gdk_pixbuf::Pixbuf::from_stream_at_scale(
            &stream,
            2560,
            1600,
            true,
            None::<&gio::Cancellable>,
        ) {
            pic.set_pixbuf(Some(&pb))
        }
    });
    let prev = show.clone();
    let next = show.clone();
    row.append(&button("←", move || prev(-1)));
    row.append(&count_label);
    row.append(&button("→", move || next(1)));
    let Some(window) = stack.root().and_then(|r| r.downcast::<gtk::Window>().ok()) else {
        return;
    };
    let initial = window.is_fullscreen();
    let win = window.downgrade();
    let weak = stack.downgrade();
    let full = gtk::ToggleButton::with_label(tr("На весь экран"));
    full.set_tooltip_text(Some("F11"));
    full.connect_toggled(move |b| {
        if let (Some(win), Some(st)) = (win.upgrade(), weak.upgrade()) {
            if let Some(side) = st.prev_sibling() {
                side.set_visible(!b.is_active())
            }
            if !initial {
                win.set_fullscreened(b.is_active())
            }
        }
    });
    row.append(&full);
    let w = stack.downgrade();
    let reset = full.clone();
    row.append(&button("✕", move || {
        reset.set_active(false);
        if let Some(w) = w.upgrade() {
            pop(&w, "detail")
        }
    }));
    p.append(&row);
    let keys = gtk::EventControllerKey::new();
    let w = stack.downgrade();
    show(0);
    keys.connect_key_pressed(move |_, key, _, _| {
        match key {
            gdk::Key::Left => show(-1),
            gdk::Key::Right => show(1),
            gdk::Key::F11 => full.set_active(!full.is_active()),
            gdk::Key::Escape if full.is_active() => full.set_active(false),
            gdk::Key::Escape => {
                if let Some(w) = w.upgrade() {
                    pop(&w, "detail")
                }
            }
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    });
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    p.add_controller(keys);
    p.set_focusable(true);
    stack.add_named(&p, Some("viewer"));
    stack.set_transition_duration(0);
    stack.set_visible_child_name("viewer");
    stack.set_transition_duration(170);
    p.grab_focus();
}
fn miniature(v: &[&str], i: usize) -> gtk::Picture {
    let light = i >= 18;
    let (left, right, _) = PALETTES[i];
    let (bg, c, a) = (v[1], v[2], v[3]);
    let text = if light { "202437" } else { "f3f6ff" };
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="220" height="88" viewBox="0 0 275 110">
<defs><linearGradient id="hero"><stop stop-color="#{left}"/><stop offset="1" stop-color="#{right}"/></linearGradient>
<g id="tile"><rect width="101" height="46" rx="6" fill="#{c}" stroke="#{text}" stroke-opacity=".18"/><path d="M10 12H78" stroke="#{text}" stroke-opacity=".9" stroke-linecap="round" stroke-width="6"/><path d="M10 23H90" stroke="#{text}" stroke-opacity=".35" stroke-width="5" stroke-linecap="round"/><rect x="8" y="32" width="22" height="7" rx="4" fill="#{a}"/></g></defs>
<rect width="275" height="110" rx="8" fill="#{bg}"/><rect width="46" height="110" fill="#{c}"/><rect x="7" y="12" width="32" height="9" rx="5" fill="#{a}" opacity=".28"/>
<path d="M10 31H31 M10 45H31 M10 59H31" stroke="#{text}" opacity=".3" stroke-width="6" stroke-linecap="round"/>
<rect x="55" y="10" width="210" height="34" rx="6" fill="url(#hero)"/><rect x="63" y="22" width="34" height="10" rx="5" fill="#{a}"/>
<use href="#tile" x="55" y="52"/><use href="#tile" x="164" y="52"/></svg>"##
    );
    let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(svg.into_bytes()));
    let pb = gtk::gdk_pixbuf::Pixbuf::from_stream(&stream, None::<&gio::Cancellable>).unwrap();
    let pic = gtk::Picture::for_pixbuf(&pb);
    pic.set_size_request(190, 100);
    pic
}
const PALETTES: [(&str, &str, &str); 20] = [
    ("224992", "934ac1", "Синий и фиолетовый"),
    ("00695f", "18689b", "Бирюза и морская волна"),
    ("4932ad", "007a9d", "Индиго с голубым акцентом"),
    ("103a32", "06745e", "Графит и свежая мята"),
    ("112737", "065d78", "Глубокий синий и циан"),
    ("762c56", "a3426d", "Тёмная слива и роза"),
    ("416579", "68546f", "Холодная северная палитра"),
    ("534075", "446481", "Лиловый на тёмном фоне"),
    ("584373", "4b5683", "Мягкая лаванда"),
    ("38437d", "665184", "Синий и сиреневый"),
    ("3d6363", "4d597d", "Приглушённый зелёный"),
    ("243d77", "5b4380", "Ночной синий и ирис"),
    ("07465b", "096578", "Глубокая бирюза"),
    ("475333", "744833", "Оливковый и янтарный"),
    ("384f41", "5c6338", "Палитра хвойного леса"),
    ("744362", "894358", "Розовый и бордовый"),
    ("873c35", "a24925", "Тёплый коралловый"),
    ("735227", "86532f", "Медовые оттенки"),
    ("265795", "427699", "Светлая холодная тема"),
    ("87512c", "946441", "Светлая тёплая тема"),
];
fn distro() -> String {
    [
        "/run/host/os-release",
        "/etc/os-release",
        "/usr/lib/os-release",
    ]
    .iter()
    .find_map(|p| {
        fs::read_to_string(p).ok()?.lines().find_map(|l| {
            l.strip_prefix("PRETTY_NAME=")
                .map(|s| s.trim_matches('"').to_string())
        })
    })
    .unwrap_or("Linux".into())
}
fn installed_arch() -> std::collections::HashSet<String> {
    Command::new("pacman")
        .arg("-Qq")
        .output()
        .ok()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}
fn valid(s: &str) -> bool {
    s.len() < 180
        && s.starts_with(|c: char| c.is_ascii_alphanumeric())
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._+-".contains(&c))
}
fn pipe(cmd: &str, args: &[&str], data: &[u8]) -> Option<std::process::Output> {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = Command::new(cmd)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut input = child.stdin.take()?;
    let bytes = data.to_vec();
    let writer = std::thread::spawn(move || input.write_all(&bytes));
    let out = child.wait_with_output().ok()?;
    writer.join().ok()?.ok()?;
    Some(out)
}
fn scan(name: &str) -> (bool, String) {
    if !exists("clamscan") {
        return (
            false,
            "Проверка не выполнена. Установите ClamAV и обновите базы.".into(),
        );
    }
    let info = json(&format!(
        "https://aur.archlinux.org/rpc/v5/info?arg%5B%5D={name}"
    ));
    let base = info["results"][0]["PackageBase"].as_str().unwrap_or(name);
    if !valid(base) {
        return (false, "Ошибка имени пакета".into());
    }
    let Some(data) = get(&format!(
        "https://aur.archlinux.org/cgit/aur.git/snapshot/{base}.tar.gz"
    )) else {
        return (false, "Не удалось получить архив AUR".into());
    };
    if !data.starts_with(&[31, 139])
        || !pipe("bsdtar", &["-tf", "-"], &data).is_some_and(|r| {
            r.status.success()
                && String::from_utf8_lossy(&r.stdout)
                    .lines()
                    .any(|l| l == format!("{base}/PKGBUILD"))
        })
    {
        return (false, "Не удалось подтвердить содержимое архива".into());
    }
    match pipe(
        "clamscan",
        &["--scan-archive=yes", "--alert-exceeds-max=yes", "-"],
        &data,
    )
    .and_then(|r| r.status.code())
    {
        Some(0) => (
            true,
            "ClamAV не нашёл угроз в архиве сборки. Проверьте PKGBUILD и источники вручную.".into(),
        ),
        Some(1) => (
            false,
            "ClamAV обнаружил угрозу или превышен лимит проверки. Установка заблокирована.".into(),
        ),
        _ => (false, "Ошибка ClamAV. Проверьте базы сигнатур.".into()),
    }
}
fn scan_controls(p: &Panel, name: &'static str) {
    aur_setup::offer(p);
    safety::recipe(p, name);
    let status = label(
        "Проверяется только архив AUR. Загрузки скрипта и зависимости не проверяются.",
        "hint",
    );
    status.set_wrap(true);
    p.append(&status);
    let helper = aur_setup::helper();
    let install = terminal(vec![helper.unwrap_or("yay"), "-S", name]);
    install.set_visible(helper.is_some() || std::path::Path::new("/.flatpak-info").exists());
    let available = install.is_sensitive();
    install.set_sensitive(false);
    let btn = Button::with_label("Проверить через ClamAV");
    let target = install.clone();
    btn.connect_clicked(move |b| {
        b.set_sensitive(false);
        target.set_sensitive(false);
        status.set_text("ClamAV · проверка…");
        let (s, t, b) = (status.clone(), target.clone(), b.clone());
        task(
            move || scan(name),
            move |(ok, msg)| {
                s.set_text(&msg);
                t.set_sensitive(ok && available);
                b.set_sensitive(true)
            },
        )
    });
    let actions = Panel::new(Horizontal, 8);
    actions.append(&btn);
    actions.append(&install);
    p.append(&actions);
    if !exists("clamscan") && exists("pacman") {
        p.append(&terminal(vec!["sudo", "pacman", "-S", "clamav"]));
    }
    if exists("pacman") {
        p.append(&terminal(vec!["sudo", "freshclam"]))
    }
}
fn package_query(input: &str) -> String {
    let q = input.trim().to_lowercase();
    let compact = q.replace([' ', '-', '_'], "");
    for prefix in ["ириум", "ириун", "irium", "iriun"] {
        if let Some(tail) = compact.strip_prefix(prefix) {
            return match tail {
                "" => "iriun".into(),
                "вебкам" | "вебкама" | "вебкамера" | "вебкамеры" | "webcam" | "webcambin" => {
                    "iriunwebcam".into()
                }
                _ => q,
            };
        }
    }
    q
}
#[test]
fn iriun_search() {
    let a = catalog()
        .into_iter()
        .find(|a| a.name == "Iriun Webcam")
        .unwrap();
    for q in [
        "Ириум вебкам",
        "ириун",
        "Iriun Webcam",
        "iriunwebcam-bin",
        "ириум вебкама",
    ] {
        assert!(a.aur.contains(&package_query(q)));
    }
    assert_eq!(package_query("Visual Studio"), "visual studio");
}
fn aur_page(body: &Panel, q: &str) {
    body.append(&label("AUR", "title"));
    aur_setup::offer(body);
    let status = label("Загрузка индекса AUR…", "hint");
    body.append(&status);
    let target = Panel::new(Vertical, 8);
    body.append(&target);
    let w = target.downgrade();
    let query = package_query(q);
    task(feeds::aur, move |names| {
        let Some(target) = w.upgrade() else { return };
        let Some(names) = names else {
            status.set_text("Индекс недоступен. Откройте поиск на сайте AUR.");
            target.append(&link("AUR ↗", "https://aur.archlinux.org/packages".into()));
            return;
        };
        let hits: Vec<_> = names
            .iter()
            .filter(|s| s.contains(&query))
            .cloned()
            .collect();
        status.set_text(&format!(
            "{} {}   ·   ClamAV   ·   Arch Linux",
            hits.len(),
            tr("пакетов")
        ));
        let items = std::rc::Rc::new(std::cell::RefCell::new(hits.into_iter()));
        let g = grid();
        target.append(&g);
        let more = Button::with_label(tr("Показать ещё"));
        more.connect_clicked(move |btn| {
            let mut iter = items.borrow_mut();
            for name in iter.by_ref().take(45) {
                let name = inventory::save(&name);
                let b = Button::new();
                let row = Panel::new(Horizontal, 8);
                row.append(&label("AUR", "badge"));
                let l = label(name, "strong");
                l.set_max_width_chars(24);
                l.set_ellipsize(gtk::pango::EllipsizeMode::End);
                row.append(&l);
                b.set_tooltip_text(Some(name));
                b.set_child(Some(&row));
                b.connect_clicked(move |b| {
                    let Some(st) = b
                        .ancestor(gtk::Stack::static_type())
                        .and_then(|w| w.downcast::<gtk::Stack>().ok())
                    else {
                        return;
                    };
                    let p = Panel::new(Vertical, 14);
                    pad(&p, 24);
                    let w = st.downgrade();
                    p.append(&button(tr("←  Назад"), move || {
                        if let Some(st) = w.upgrade() {
                            pop(&st, "list")
                        }
                    }));
                    p.append(&label(name, "title"));
                    let desc = label("AUR", "hint");
                    desc.set_wrap(true);
                    p.append(&desc);
                    let info = Panel::new(Horizontal, 10);
                    p.append(&info);
                    task(
                        move || {
                            json(&format!(
                                "https://aur.archlinux.org/rpc/v5/info?arg%5B%5D={name}"
                            ))
                        },
                        move |d| {
                            let r = &d["results"][0];
                            desc.set_text(r["Description"].as_str().unwrap_or(name));
                            if let Some(owner) = r["Maintainer"].as_str().filter(|s| valid(s)) {
                                info.append(&profiles::maintainer(owner))
                            }
                            if let Some(url) =
                                r["URL"].as_str().filter(|s| s.starts_with("https://"))
                            {
                                info.append(&link("Сайт проекта ↗", url.into()))
                            }
                        },
                    );
                    p.append(&link(
                        "AUR · PKGBUILD ↗",
                        format!("https://aur.archlinux.org/packages/{name}"),
                    ));
                    live_actions::bind(&p, move |panel| {
                        if inventory::arch(name) {
                            profiles::pacman(panel, name)
                        } else {
                            scan_controls(panel, name)
                        }
                    });
                    let sc = gtk::ScrolledWindow::builder()
                        .overlay_scrolling(false)
                        .child(&p)
                        .build();
                    st.add_named(&sc, Some("detail"));
                    st.set_visible_child_name("detail")
                });
                g.insert(&b, -1)
            }
            btn.set_sensitive(iter.len() > 0)
        });
        autoload(&target, more)
    })
}
fn appimage(path: &std::path::Path) -> bool {
    use std::io::Read;
    let mut h = [0; 11];
    fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut h))
        .is_ok()
        && h.starts_with(b"\x7fELF")
        && (&h[8..] == b"AI\x02" || &h[8..] == b"AI\x01")
}
fn portable_page(p: &Panel, q: &str, k: &'static str) {
    let dir = downloads::folder(k);
    let head = Panel::new(Horizontal, 10);
    head.set_widget_name(&format!("portable-{k}"));
    let title = label(if k == "DEB" { "DEB-пакеты" } else { k }, "title");
    title.set_hexpand(true);
    head.append(&title);
    p.append(&head);
    let git = Panel::new(Vertical, 8);
    git.set_visible(false);
    let toggle = git.clone();
    head.append(&button("GitHub…", move || {
        toggle.set_visible(!toggle.is_visible())
    }));
    if k == "DEB" {
        deb::notice(p)
    }
    let status = label(
        &format!(
            "{}   ·   {}",
            dir.display(),
            if k == "DEB" && !deb::native() {
                "Только доверенные пакеты"
            } else {
                "Открывайте только файлы из доверенных источников"
            }
        ),
        "hint",
    );
    p.append(&status);
    let weak = p.downgrade();
    let folder = dir.clone();
    let msg = status.clone();
    head.append(&button(&format!("Добавить {k}…"), move || {
        let Some(parent) = weak
            .upgrade()
            .and_then(|p| p.root())
            .and_then(|w| w.downcast::<gtk::Window>().ok())
        else {
            return;
        };
        let d = gtk::FileChooserNative::new(
            Some(k),
            Some(&parent),
            gtk::FileChooserAction::Open,
            Some("Добавить"),
            Some("Отмена"),
        );
        let filter = gtk::FileFilter::new();
        filter.add_pattern(&format!("*.{}", k.to_lowercase()));
        filter.add_pattern(&format!("*.{k}"));
        d.add_filter(&filter);
        let w = weak.clone();
        let folder = folder.clone();
        let msg = msg.clone();
        d.connect_response(move |d, res| {
            if res == gtk::ResponseType::Accept {
                if let Some(src) = d.file().and_then(|f| f.path()) {
                    let dest = folder.join(src.file_name().unwrap());
                    let w = w.clone();
                    let msg = msg.clone();
                    task(
                        move || downloads::store(&src, &dest, k),
                        move |r| match r {
                            Ok(()) => {
                                if let Some(p) = w.upgrade() {
                                    while let Some(c) = p.first_child() {
                                        p.remove(&c)
                                    }
                                    portable_page(&p, "", k)
                                }
                            }
                            Err(e) => msg.set_text(&e.to_string()),
                        },
                    )
                }
            }
            d.destroy()
        });
        d.show()
    }));
    p.append(&git);
    let entry = gtk::Entry::builder()
        .placeholder_text("GitHub · owner/repository")
        .build();
    git.append(&entry);
    let results = Panel::new(Vertical, 6);
    let out = results.clone();
    let msg = status.clone();
    let w = p.downgrade();
    git.append(&button(&format!("Найти {k}"), move || {
        let repo = entry
            .text()
            .trim()
            .trim_start_matches("https://github.com/")
            .trim_end_matches('/')
            .to_string();
        if repo.split('/').count() != 2 || !repo.split('/').all(valid) {
            msg.set_text("GitHub · owner/repository");
            return;
        }
        while let Some(c) = out.first_child() {
            out.remove(&c)
        }
        let out = out.clone();
        let w = w.clone();
        task(
            move || {
                let d = downloads::history(&repo);
                (repo, d)
            },
            move |(repo, d)| {
                for r in d.as_array().into_iter().flatten() {
                    for a in r["assets"].as_array().into_iter().flatten() {
                        let Some(name) = a["name"].as_str().filter(|n| downloads::kind(n) == k)
                        else {
                            continue;
                        };
                        let Some(url) = a["browser_download_url"].as_str().filter(|u| {
                            u.starts_with(&format!("https://github.com/{repo}/releases/download/"))
                        }) else {
                            continue;
                        };
                        out.append(&downloads::download(
                            name,
                            url,
                            a["size"].as_u64(),
                            Some(w.clone()),
                            a["digest"].as_str(),
                        ))
                    }
                    if out.first_child().is_some() {
                        break;
                    }
                }
                if out.first_child().is_none() {
                    out.append(&label(
                        &format!("{k} · Нет доступных файлов или GitHub недоступен"),
                        "hint",
                    ))
                }
                if k == "ZIP" {
                    out.append(&label("Исходный код", "hint"));
                    out.append(&downloads::download(
                        &format!("{}-source.zip", repo.replace('/', "-")),
                        &format!("https://github.com/{repo}/archive/HEAD.zip"),
                        None,
                        Some(w.clone()),
                        None,
                    ))
                }
            },
        )
    }));
    git.append(&results);
    let mut n = 0;
    for item in fs::read_dir(&dir).into_iter().flatten().flatten() {
        let path = item.path();
        let name = item.file_name().to_string_lossy().into_owned();
        if !name.to_lowercase().contains(&q.to_lowercase())
            || name.starts_with('.')
            || !downloads::matches_file(&path, k)
        {
            continue;
        }
        n += 1;
        let row = Panel::new(Horizontal, 10);
        row.add_css_class("card");
        row.append(&nav_icon(k));
        let l = label(&name, "strong");
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        l.set_hexpand(true);
        row.append(&l);
        row.append(&label(
            &format!(
                "{:.1} MiB",
                item.metadata().map(|m| m.len()).unwrap_or(0) as f64 / 1048576.
            ),
            "hint",
        ));
        let file = path.clone();
        let msg = status.clone();
        row.append(&button("Открыть", move || {
            if k != "AppImage" {
                let uri = gio::File::for_path(&file).uri();
                open(&uri);
                return;
            }
            if let Err(e) = Command::new(&file).spawn() {
                msg.set_text(&e.to_string())
            }
        }));
        let group = Panel::new(Vertical, 10);
        group.append(&row);
        if k == "DEB" {
            deb::actions(&row, &group, path.clone())
        } else if k == "RPM" {
            if let Some(cmd) = downloads::installer(&path) {
                row.append(&repos::install(cmd))
            }
        }
        let del = Button::with_label("В корзину");
        let r = group.downgrade();
        let msg = status.clone();
        del.connect_clicked(move |b| {
            if b.label().as_deref() != Some("Подтвердить") {
                b.set_label("Подтвердить");
                return;
            }
            match gio::File::for_path(&path).trash(None::<&gio::Cancellable>) {
                Ok(()) => {
                    if k == "AppImage" {
                        launchers::remove(&path)
                    }
                    if let Some(r) = r.upgrade() {
                        r.set_visible(false)
                    }
                }
                Err(e) => msg.set_text(&e.to_string()),
            }
        });
        row.append(&del);
        p.append(&group)
    }
    if n == 0 {
        p.append(&label(&format!("Нет файлов {k}"), "hint"))
    }
    if k == "RPM" {
        repos::page(p, k, q)
    }
}
#[test]
fn safe_names() {
    assert!(valid("spotify-bin"));
    for invalid in ["", "-S", "../x", "a b", "a;id"] {
        assert!(!valid(invalid))
    }
}
#[test]
fn no_false_scan() {
    if !exists("clamscan") {
        assert!(!scan("spotify").0)
    }
}
#[test]
#[ignore]
fn local_catalog() {
    let list = extended();
    println!(
        "{} total, {} arch, {} aur, {}",
        list.len(),
        list.iter().filter(|a| !a.arch.is_empty()).count(),
        feeds::aur().unwrap().len(),
        distro()
    );
    assert!(list.iter().any(|a| a.arch == "kate"));
}
thread_local! {static LIST_VIEW:std::cell::Cell<bool>=const{std::cell::Cell::new(false)}; static SORT_MODE:std::cell::Cell<u32>=const{std::cell::Cell::new(0)};}
fn popularity(id: &str) -> Option<u64> {
    static STATS: std::sync::OnceLock<std::collections::HashMap<String, u64>> =
        std::sync::OnceLock::new();
    STATS
        .get_or_init(|| serde_json::from_str(include_str!("popularity.json")).unwrap_or_default())
        .get(id)
        .copied()
}
fn autoload(panel: &Panel, trigger: Button) {
    trigger.emit_clicked();
    let Some(scroll) = panel
        .ancestor(gtk::ScrolledWindow::static_type())
        .and_then(|w| w.downcast::<gtk::ScrolledWindow>().ok())
    else {
        return;
    };
    let adj = scroll.vadjustment();
    let weak = panel.downgrade();
    let marker = Panel::new(Vertical, 0);
    panel.append(&marker);
    let mark = marker.downgrade();
    glib::timeout_add_local(std::time::Duration::from_millis(160), move || {
        if weak.upgrade().is_none() || mark.upgrade().is_none() || !trigger.is_sensitive() {
            return glib::ControlFlow::Break;
        }
        if adj.page_size() > 0. && adj.value() + adj.page_size() * 2. >= adj.upper() {
            trigger.emit_clicked()
        }
        glib::ControlFlow::Continue
    });
}
#[test]
fn ranking() {
    assert!(popularity("org.mozilla.firefox").is_some());
    assert!(popularity("").is_none())
}

fn advanced_updates(p: &Panel) {
    let exp = gtk::Expander::new(Some("Каталоги, драйверы и ручное обновление"));
    let panel = Panel::new(Vertical, 10);
    let body = &panel;
    github::controls(body);
    feeds::controls(body);
    radar::section(body);
    radar::hardware(body);
    body.append(&label(
        "Команды откроются в терминале. Проверьте список пакетов перед подтверждением.",
        "hint",
    ));
    for cmd in [
        vec!["flatpak", "update"],
        vec!["paru", "-Sua"],
        vec!["yay", "-Sua"],
        vec!["sudo", "pacman", "-Syu"],
        vec!["sudo", "apt", "upgrade"],
        vec!["sudo", "dnf", "upgrade"],
        vec!["sudo", "zypper", "update"],
    ] {
        if exists(if cmd[0] == "sudo" { cmd[1] } else { cmd[0] }) {
            body.append(&terminal(cmd))
        }
    }
    exp.set_child(Some(body));
    p.append(&exp)
}
