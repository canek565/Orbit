use super::*;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::{
    io::{BufRead, BufReader},
    process::Stdio,
    sync::mpsc,
    time::Duration,
};
thread_local! {
 static PANEL: Panel = Panel::new(Vertical,2);
 static BUSY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
pub fn mount(root: &Panel) -> Panel {
    let outer = Panel::new(Vertical, 0);
    root.set_vexpand(true);
    outer.append(root);
    PANEL.with(|p| {
        pad(p, 4);
        p.add_css_class("operation");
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
        "flatpak" if operation != "remote-modify" => args.insert(2, "--noninteractive".into()),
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
fn interruptible(args: &[String]) -> bool {
    args.first().is_some_and(|p| p == "flatpak")
        && args
            .get(1)
            .is_some_and(|v| matches!(v.as_str(), "install" | "update"))
        && args.iter().any(|v| v == "--user")
}
fn execute(args: Vec<String>, tx: mpsc::Sender<String>, stop: &AtomicBool) -> Result<(), String> {
    let can_interrupt = interruptible(&args);
    let a = prepare(args);
    let mut command = if a[0] == "OrbitWine" {
        let _ = tx.send("Проверка установщика Windows…".into());
        wine::prepare(&a)?
    } else {
        let mut c = Command::new(&a[0]);
        c.args(&a[1..]);
        c
    };
    if stop.load(Ordering::SeqCst) {
        return Err("Отменено до запуска".into());
    }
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
    let stdout = child.stdout.take().unwrap();
    let reader = std::thread::spawn(move || read(stdout, tx));
    let mut sent = false;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if can_interrupt && !sent && stop.load(Ordering::SeqCst) {
            // This worker exclusively owns and reaps the child. Never signal privileged installers.
            sent = true;
            if unsafe { libc::kill(child.id() as i32, libc::SIGINT) } != 0 {
                sent = false
            }
        }
        std::thread::sleep(Duration::from_millis(80))
    };
    let _ = reader.join();
    let _ = t.join();
    if status.success() {
        revisions::verify(&a)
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
    run(vec![args], summary, false, || {})
}
pub fn remote(cmd: Vec<String>, finish: impl Fn() + 'static) {
    let summary = format!("Flatpak · {} · {} · {}", cmd[2], cmd[3], cmd[4]);
    run(vec![cmd], summary, false, finish)
}
pub fn install_snap(commands: Vec<Vec<String>>, id: &str) {
    run(commands, format!("Snap · {id}"), false, || {})
}
pub fn flatpak_group(commands: Vec<Vec<String>>, action: &str, finish: impl Fn() + 'static) {
    if !commands.is_empty() {
        run(commands, action.into(), true, finish)
    }
}
pub fn batch(commands: Vec<Vec<String>>, finish: impl Fn() + 'static) {
    if !commands.is_empty() {
        run(commands, "Обновления".into(), true, finish)
    }
}
fn sequence<T>(
    items: Vec<T>,
    stop: &AtomicBool,
    mut perform: impl FnMut(usize, T) -> Result<(), String>,
) -> Result<(), String> {
    let total = items.len();
    for (i, item) in items.into_iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return Err(format!("Очередь остановлена · {i} из {total}"));
        }
        perform(i + 1, item).map_err(|e| {
            if total > 1 {
                format!("Шаг {} из {total} · {e}", i + 1)
            } else {
                e
            }
        })?
    }
    Ok(())
}
fn run(commands: Vec<Vec<String>>, summary: String, batch: bool, finish: impl Fn() + 'static) {
    let batch_title = if summary == "Обновления" {
        tr("Обновить").to_owned()
    } else {
        summary.clone()
    };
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

        let total = commands.len();
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = Button::with_label(tr("Отменить"));
        let now = Button::with_label(tr("Начать сейчас"));
        let (permit, gate) = mpsc::channel();
        let start = permit.clone();
        let early = std::rc::Rc::new(std::cell::Cell::new(false));
        let clicked = early.clone();
        now.connect_clicked(move |b| {
            b.set_visible(false);
            clicked.set(true);
            let _ = start.send(true);
        });
        let flag = stop.clone();
        let abort = permit.clone();
        cancel.connect_clicked(move |b| {
            flag.store(true, Ordering::SeqCst);
            let _ = abort.send(false);
            b.set_sensitive(false);
            b.set_label("Остановка…")
        });
        row.append(&now);
        row.append(&cancel);
        let waiting = std::time::Instant::now();
        let (mode, activity) = mpsc::channel();
        let requested = stop.clone();
        let mut pending = true;
        last.set_text(&summary);
        let step = label("", "strong");
        step.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        step.set_max_width_chars(58);
        step.set_visible(batch || total > 1);
        panel.prepend(&step);
        let (status, progress) = mpsc::channel();

        let (tx, rx) = mpsc::channel();
        let (done, result) = mpsc::channel();
        std::thread::spawn(move || {
            if gate.recv() != Ok(true) || stop.load(Ordering::SeqCst) {
                let _ = done.send(Err("Отменено до запуска".into()));
                return;
            }
            let mut changed = false;
            let mut icons = false;
            let result = sequence(commands, &stop, |index, args| {
                let flat = args[0] == "flatpak";
                let name = format!(
                    "{} · {}",
                    args[if flat { 0 } else { 1.min(args.len() - 1) }],
                    args.last().unwrap()
                );
                if batch || total > 1 {
                    let _ = status.send((format!("{index} / {total}   {name}"), None));
                }
                let _ = mode.send(interruptible(&args));
                let result = execute(args, tx.clone(), &stop);
                if batch && (result.is_ok() || !stop.load(Ordering::SeqCst)) {
                    let _ = status.send((name, Some(result.is_ok())));
                }
                if result.is_ok() {
                    changed = true;
                    icons |= flat;
                }
                result
            });
            if changed {
                let _ = tx.send("Обновление значков и меню приложений".into());
                launchers::after_job(icons)
            }
            let _ = done.send(result);
        });
        let mut pulse = true;
        glib::timeout_add_local(Duration::from_millis(120), move || {
            if pending {
                let left = 5u64.saturating_sub(waiting.elapsed().as_secs());
                if left == 0 || early.get() || requested.load(Ordering::SeqCst) {
                    pending = false;
                    now.set_visible(false);
                    if left == 0 {
                        let _ = permit.send(true);
                    }
                    bar.set_fraction(0.);
                    title.set_text("Подготовка…")
                } else {
                    title.set_text(&format!("Начало через {left} с"));
                    bar.set_fraction(waiting.elapsed().as_secs_f64() / 5.);
                    return glib::ControlFlow::Continue;
                }
            }
            for can_stop in activity.try_iter() {
                if !requested.load(Ordering::SeqCst) {
                    cancel.set_visible(can_stop || total > 1);
                    cancel.set_label(if can_stop {
                        "Остановить"
                    } else {
                        "Остановить после текущего"
                    });
                    if !can_stop && total == 1 {
                        title.set_text("Выполнение операции")
                    }
                }
            }
            let result_now = result.try_recv();
            let buffer = log.buffer();
            for (name, success) in progress.try_iter() {
                if let Some(ok) = success {
                    library::record(&format!("{batch_title} · {name}"), ok);
                    inventory::reset()
                } else {
                    step.set_text(&name);
                    buffer.insert(&mut buffer.end_iter(), &format!("▶ {name}\n"));
                    bar.set_fraction(0.)
                }
            }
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
            match result_now {
                Err(mpsc::TryRecvError::Empty) => {
                    if pulse {
                        bar.pulse()
                    }
                    return glib::ControlFlow::Continue;
                }
                Ok(Ok(())) => {
                    if !batch {
                        library::record(&summary, true);
                    }
                    inventory::reset();

                    title.set_text("Готово");
                    let done = row.downgrade();
                    glib::timeout_add_local_once(Duration::from_secs(2), move || {
                        if let Some(panel) = done.upgrade().and_then(|r| r.parent()) {
                            panel.set_visible(false)
                        }
                    });
                    bar.set_fraction(1.);
                    if batch {
                        step.set_text(&format!("{} · {total}", tr("Готово")));
                        last.set_text("Очередь завершена")
                    } else {
                        last.set_text("Операция успешно завершена")
                    }
                }
                Ok(Err(reason)) if requested.load(Ordering::SeqCst) => {
                    inventory::reset();
                    title.set_text("Отменено");
                    last.set_text(if reason == "Отменено до запуска" {
                        "Установщик не запущен"
                    } else {
                        "Очередь остановлена. Уже завершённые операции сохранены."
                    });
                    bar.set_fraction(0.);
                }
                other => {
                    if !batch {
                        library::record(&summary, false);
                    }
                    title.set_text(&format!(
                        "Операция прервана · {}",
                        other.ok().and_then(Result::err).unwrap_or_default()
                    ));
                    bar.set_fraction(0.);
                    exp.set_expanded(true)
                }
            }
            cancel.set_visible(false);
            close.set_visible(true);
            BUSY.with(|b| b.set(false));
            live_actions::refresh();
            snap_library::refresh();
            finish();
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
#[test]
fn queue_order() {
    let stop = AtomicBool::new(false);
    let mut done = vec![];
    assert!(sequence(vec![1, 2, 3], &stop, |_, n| {
        done.push(n);
        if n == 2 {
            Err("error".into())
        } else {
            Ok(())
        }
    })
    .is_err());
    assert_eq!(done, [1, 2]);
    done.clear();
    assert!(sequence(vec![1, 2, 3], &stop, |_, n| {
        done.push(n);
        stop.store(true, Ordering::Relaxed);
        Ok(())
    })
    .is_err());
    assert_eq!(done, [1]);
    assert!(sequence(vec![1, 2], &AtomicBool::new(false), |i, n| {
        assert_eq!(i, n);
        Ok(())
    })
    .is_ok())
}
#[test]
fn cancel_before_spawn() {
    let file = std::env::temp_dir().join(glib::uuid_string_random().as_str());
    let (tx, _) = mpsc::channel();
    assert!(execute(
        vec!["touch".into(), file.display().to_string()],
        tx,
        &AtomicBool::new(true)
    )
    .is_err());
    assert!(!file.exists());
    assert!(interruptible(&[
        "flatpak".into(),
        "install".into(),
        "--user".into()
    ]));
    assert!(!interruptible(&[
        "flatpak".into(),
        "update".into(),
        "--system".into()
    ]));
    assert!(!interruptible(&[
        "sudo".into(),
        "pacman".into(),
        "-Syu".into()
    ]));
}
#[test]
#[ignore]
fn cancel_button() {
    gtk::init().unwrap();
    let file = std::env::temp_dir().join(glib::uuid_string_random().as_str());
    start(vec!["touch".into(), file.display().to_string()]);
    PANEL.with(|p| {
        let row = p.first_child().unwrap().next_sibling().unwrap();
        let b = row.last_child().unwrap().downcast::<Button>().unwrap();
        assert_eq!(b.label().as_deref(), Some(tr("Отменить")));
        b.emit_clicked()
    });
    let until = std::time::Instant::now() + Duration::from_secs(3);
    while busy() && std::time::Instant::now() < until {
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(10))
    }
    assert!(!busy());
    assert!(!file.exists())
}
