use super::*;
use std::{
    io::{BufRead, BufReader},
    process::Stdio,
    sync::mpsc,
    time::Duration,
};
thread_local! {
 static PANEL: Panel = Panel::new(Vertical,6);
 static BUSY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
pub fn mount(root: &Panel) -> Panel {
    let outer = Panel::new(Vertical, 0);
    root.set_vexpand(true);
    outer.append(root);
    PANEL.with(|p| {
        pad(p, 12);
        p.add_css_class("card");
        p.set_visible(false);
        outer.append(p)
    });
    outer
}
pub fn prepare(mut args: Vec<String>) -> Vec<String> {
    let operation = args.get(1).cloned().unwrap_or_default();
    match args[0].as_str() {
        "sudo" => {
            args[0] = "pkexec".into();
            match operation.as_str() {
                "pacman" => args.push("--noconfirm".into()),
                "apt" | "apt-get" | "dnf" | "yum" => args.insert(2, "-y".into()),
                "zypper" => args.insert(2, "--non-interactive".into()),
                _ => (),
            }
        }
        "paru" | "yay" => {
            if args[0] == "paru" {
                args.extend(["--skipreview".into(), "--nosudoloop".into()])
            }
            args.extend(["--sudo".into(), "pkexec".into(), "--noconfirm".into()]);
        }
        "flatpak" => args.insert(2, "--noninteractive".into()),
        _ => (),
    }
    args
}
fn percent(line: &str) -> Option<f64> {
    let before = line.rsplit_once('%')?.0.trim_end();
    let n = before
        .rsplit(|c: char| !c.is_ascii_digit())
        .next()?
        .parse::<u32>()
        .ok()?;
    (n <= 100).then_some(n as f64 / 100.)
}
fn execute(args: Vec<String>, tx: mpsc::Sender<String>) -> Result<(), String> {
    let a = prepare(args);
    let mut command = if a[0] == "OrbitWine" {
        let _ = tx.send("Проверка установщика Windows…".into());
        wine::prepare(&a)?
    } else {
        let mut c = Command::new(&a[0]);
        c.args(&a[1..]);
        c
    };
    let mut child = command
        .env("PAGER", "cat")
        .env("GIT_PAGER", "cat")
        .env("NO_COLOR", "1")
        .env("ORBIT_GUI", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{} · {e}", a[0]))?;
    fn read(stream: impl std::io::Read, tx: mpsc::Sender<String>) {
        let mut input = BufReader::new(stream);
        let mut buf = Vec::new();
        loop {
            let Ok(data) = input.fill_buf() else { break };
            if data.is_empty() {
                break;
            }
            let n = data.len();
            for &c in data {
                if matches!(c, 10 | 13) {
                    let s = String::from_utf8_lossy(&buf).trim().replace('\0', "");
                    if !s.is_empty() {
                        let _ = tx.send(s);
                    }
                    buf.clear()
                } else if buf.len() < 4096 {
                    buf.push(c)
                }
            }
            input.consume(n)
        }
        if !buf.is_empty() {
            let _ = tx.send(String::from_utf8_lossy(&buf).replace('\0', ""));
        }
    }
    let err = child.stderr.take().unwrap();
    let other = tx.clone();
    let t = std::thread::spawn(move || read(err, other));
    read(child.stdout.take().unwrap(), tx);
    let status = child.wait().map_err(|e| e.to_string())?;
    let _ = t.join();
    if status.success() {
        Ok(())
    } else {
        Err(format!("{} · {}", a[0], status))
    }
}
pub fn start(args: Vec<String>) {
    let summary = library::summary(&args);
    run_task(args, summary)
}
pub fn update(args: Vec<String>) {
    let summary = format!(
        "{} · {}",
        tr("Обновить"),
        args.last().map(String::as_str).unwrap_or("")
    );
    run_task(args, summary)
}
fn run_task(args: Vec<String>, summary: String) {
    PANEL.with(|panel| {
        if BUSY.with(|b| b.replace(true)) {
            panel.append(&label(
                "Дождитесь завершения текущей операции и повторите попытку.",
                "hint",
            ));
            return;
        }
        while let Some(c) = panel.first_child() {
            panel.remove(&c)
        }
        panel.set_visible(true);
        let row = Panel::new(Horizontal, 10);
        let title = label("Подготовка установки…", "strong");
        title.set_hexpand(true);
        row.append(&title);
        let close = Button::with_label("Закрыть");
        close.set_visible(false);
        let weak = panel.downgrade();
        close.connect_clicked(move |_| {
            if let Some(p) = weak.upgrade() {
                p.set_visible(false)
            }
        });
        row.append(&close);
        panel.append(&row);
        let bar = gtk::ProgressBar::new();
        panel.append(&bar);
        let last = label("Ожидание ответа…", "hint");
        last.set_ellipsize(gtk::pango::EllipsizeMode::End);
        last.set_max_width_chars(70);
        panel.append(&last);
        let exp = gtk::Expander::new(Some("Журнал установки"));
        let log = gtk::TextView::new();
        log.set_editable(false);
        log.set_monospace(true);
        log.set_wrap_mode(gtk::WrapMode::WordChar);
        let sc = gtk::ScrolledWindow::builder()
            .height_request(120)
            .child(&log)
            .build();
        exp.set_child(Some(&sc));
        panel.append(&exp);

        let flat = args[0] == "flatpak";
        let (tx, rx) = mpsc::channel();
        let (done, result) = mpsc::channel();
        std::thread::spawn(move || {
            let result = execute(args, tx.clone());
            if result.is_ok() {
                let _ = tx.send("Обновление значков и меню приложений".into());
                launchers::after_job(flat);
            }
            let _ = done.send(result);
        });
        let mut pulse = true;
        glib::timeout_add_local(Duration::from_millis(120), move || {
            let buffer = log.buffer();
            for s in rx.try_iter() {
                let stage = s.to_lowercase();
                if stage.contains("clamav") || stage.contains("провер") {
                    title.set_text("Проверка пакета")
                } else if stage.contains("download")
                    || stage.contains("скачив")
                    || stage.contains("загруз")
                {
                    title.set_text("Загрузка пакетов")
                } else if stage.contains("build") || stage.contains("сборк") {
                    title.set_text("Сборка пакета")
                } else {
                    title.set_text("Установка")
                }
                last.set_text(&s);
                buffer.insert(&mut buffer.end_iter(), &format!("{s}\n"));
                if buffer.line_count() > 500 {
                    if let Some(mut end) = buffer.iter_at_line(100) {
                        buffer.delete(&mut buffer.start_iter(), &mut end)
                    }
                }
                pulse = percent(&s).is_none();
                if let Some(f) = percent(&s) {
                    bar.set_fraction(f)
                }
            }
            match result.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    if pulse {
                        bar.pulse()
                    }
                    return glib::ControlFlow::Continue;
                }
                Ok(Ok(())) => {
                    library::record(&summary, true);
                    inventory::reset();

                    title.set_text("Готово");
                    bar.set_fraction(1.);
                    last.set_text("Операция успешно завершена")
                }
                other => {
                    library::record(&summary, false);
                    title.set_text(&format!(
                        "Операция прервана · {}",
                        other.ok().and_then(Result::err).unwrap_or_default()
                    ));
                    bar.set_fraction(0.);
                    exp.set_expanded(true)
                }
            }
            close.set_visible(true);
            BUSY.with(|b| b.set(false));
            glib::ControlFlow::Break
        });
    })
}
#[test]
fn gui_commands() {
    assert_eq!(percent("foo 42%"), Some(0.42));
    assert_eq!(percent("101%"), None);
    let cmd = prepare(vec!["paru".into(), "-S".into(), "iriunwebcam-bin".into()]);
    assert_eq!(cmd[0], "paru");
    assert!(cmd.contains(&"--skipreview".into()));
    assert_eq!(
        prepare(vec![
            "sudo".into(),
            "apt".into(),
            "install".into(),
            "a b.deb".into()
        ]),
        ["pkexec", "apt", "-y", "install", "a b.deb"]
    );
}

pub fn busy() -> bool {
    BUSY.with(|b| b.get())
}
