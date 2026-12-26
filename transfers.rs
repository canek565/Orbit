use super::*;
use std::{
    cell::{Cell, RefCell},
    io::{self, Error},
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Child, Stdio},
    rc::Rc,
    time::{Duration, Instant},
};
const LIMIT: u64 = 4 * 1024 * 1024 * 1024;
const RESERVE: u64 = 8 * 1024 * 1024;
fn budget(free: u64, need: u64) -> io::Result<u64> {
    let usable = free.saturating_sub(RESERVE);
    if usable == 0 || need > usable {
        return Err(Error::other(format!(
            "Недостаточно места · доступно {} MiB",
            usable / 1048576
        )));
    }
    Ok(usable)
}
pub fn space(path: &Path, need: u64) -> io::Result<u64> {
    let info = gio::File::for_path(path)
        .query_filesystem_info("filesystem::free", None::<&gio::Cancellable>)
        .map_err(|e| Error::other(e.to_string()))?;
    budget(info.attribute_uint64("filesystem::free"), need)
}
struct FileJob {
    dest: PathBuf,
    tmp: PathBuf,
    url: String,
    size: Option<u64>,
    child: Option<Child>,
    tries: u8,
    stopped: bool,
    digest: String,
    report: String,
    release_at: Option<Instant>,
    checking: Option<std::sync::mpsc::Receiver<io::Result<String>>>,
}
impl FileJob {
    fn new(dest: PathBuf, url: String, size: Option<u64>) -> Self {
        let tmp = dest.with_file_name(format!(".orbit-{}.part", glib::uuid_string_random()));
        Self {
            dest,
            tmp,
            url,
            size,
            child: None,
            tries: 0,
            stopped: false,
            digest: String::new(),
            report: String::new(),
            release_at: None,
            checking: None,
        }
    }
    fn begin(&mut self) -> io::Result<()> {
        if self.dest.exists() {
            return Err(Error::other("Файл уже есть в библиотеке"));
        }
        if !self.url.starts_with("https://") {
            return Err(Error::other("Требуется HTTPS"));
        }
        let folder = self.dest.parent().ok_or(Error::other("Неверный путь"))?;
        fs::create_dir_all(folder)?;
        let max = space(folder, self.size.unwrap_or(0))?.min(LIMIT);
        if self.size.is_some_and(|n| n > max) {
            return Err(Error::other("Файл больше 4 GiB"));
        }
        let file = fs::File::create_new(&self.tmp)?;
        self.tries += 1;
        self.child = Some(
            Command::new("curl")
                .args([
                    "-q",
                    "-fsSL",
                    "--proto",
                    "=https",
                    "--connect-timeout",
                    "15",
                    "--speed-limit",
                    "128",
                    "--speed-time",
                    "40",
                    "--max-time",
                    "900",
                    "--max-filesize",
                    &max.to_string(),
                    "--",
                    &self.url,
                ])
                .stdin(Stdio::null())
                .stdout(file)
                .spawn()?,
        );
        Ok(())
    }
    fn pause(&mut self, pause: bool) -> io::Result<()> {
        if self.stopped == pause {
            return Ok(());
        }
        if let Some(child) = &mut self.child {
            // This is our unreaped child; no other thread waits on it.
            let rc = unsafe {
                libc::kill(
                    child.id() as libc::pid_t,
                    if pause { libc::SIGSTOP } else { libc::SIGCONT },
                )
            };
            if rc != 0 {
                return Err(Error::last_os_error());
            }
            self.stopped = pause
        }
        Ok(())
    }
    fn poll(&mut self) -> io::Result<bool> {
        if let Some(at) = self.release_at {
            if Instant::now() < at {
                return Ok(false);
            }
            return self.publish();
        }
        if let Some(rx) = &self.checking {
            match rx.try_recv() {
                Ok(result) => self.report = result?,
                Err(std::sync::mpsc::TryRecvError::Empty) => return Ok(false),
                Err(_) => return Err(Error::other("Проверка прервана")),
            }
            if matches!(
                downloads::kind(&self.dest.file_name().unwrap().to_string_lossy()),
                "AppImage" | "Executable"
            ) {
                self.release_at = Some(Instant::now() + Duration::from_secs(5));
                return Ok(false);
            }
            return self.publish();
        }
        if self.child.is_none() {
            self.begin()?
        }
        self.pause(false)?;
        let Some(status) = self.child.as_mut().unwrap().try_wait()? else {
            return Ok(false);
        };
        self.child = None;
        let total = fs::metadata(&self.tmp)?.len();
        if !status.success() || self.size.is_some_and(|n| n != total) {
            if self.tries < 3 && !matches!(status.code(), Some(22 | 23 | 63)) {
                fs::remove_file(&self.tmp)?;
                return Ok(false);
            }
            return Err(Error::other(if status.success() {
                format!("Неполный файл · {total} байт")
            } else {
                format!("curl · {status}")
            }));
        }
        let k = downloads::kind(&self.dest.file_name().unwrap().to_string_lossy());
        if !downloads::matches_file(&self.tmp, k) {
            return Err(Error::other(format!("Неверный формат {k}")));
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let path = self.tmp.clone();
        let digest = self.digest.clone();
        std::thread::spawn(move || {
            let _ = tx.send(safety::check(&path, &digest));
        });
        self.checking = Some(rx);
        Ok(false)
    }
    fn publish(&self) -> io::Result<bool> {
        let k = downloads::kind(&self.dest.file_name().unwrap().to_string_lossy());
        fs::set_permissions(
            &self.tmp,
            fs::Permissions::from_mode(if matches!(k, "AppImage" | "Executable") {
                0o755
            } else {
                0o644
            }),
        )?;
        fs::hard_link(&self.tmp, &self.dest)?;
        fs::remove_file(&self.tmp)?;
        Ok(true)
    }
}
impl Drop for FileJob {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = fs::remove_file(&self.tmp);
    }
}
#[cfg(test)]
pub fn test_transfer(url: &str, dest: &Path, size: Option<u64>) -> io::Result<()> {
    let mut job = FileJob::new(dest.to_owned(), url.into(), size);
    while !job.poll()? {
        std::thread::sleep(Duration::from_millis(40))
    }
    Ok(())
}
#[derive(Default)]
struct Control {
    paused: Cell<bool>,
    cancel: Cell<bool>,
    done: Cell<bool>,
}
struct Row {
    job: FileJob,
    bar: gtk::ProgressBar,
    pause: Button,
    close: Button,
    control: Rc<Control>,
    origin: glib::WeakRef<Button>,
    cmd: Option<Vec<String>>,
    page: Option<glib::WeakRef<Panel>>,
    sample: (Instant, u64),
    speed: f64,
    ready: bool,
}
thread_local! {
static QUEUE:RefCell<Vec<Row>>=const{RefCell::new(vec![])};
static ROWS:Panel=Panel::new(Vertical,5);
static DRAWER:gtk::ScrolledWindow=gtk::ScrolledWindow::builder().min_content_height(44).max_content_height(132).propagate_natural_height(true).hscrollbar_policy(gtk::PolicyType::Never).build();
}
fn dismiss_completed(close: &Button) {
    let weak = close.downgrade();
    glib::timeout_add_local_once(std::time::Duration::from_secs(2), move || {
        if let Some(row) = weak
            .upgrade()
            .and_then(|b| b.parent())
            .and_then(|p| p.downcast::<Panel>().ok())
            .filter(|r| r.parent().is_some())
        {
            remove(&row);
        }
    });
}
fn remove(row: &Panel) {
    ROWS.with(|p| {
        p.remove(row);
        if p.first_child().is_none() {
            DRAWER.with(|s| s.set_visible(false))
        }
    })
}
fn append(row: &Panel) {
    ROWS.with(|p| p.append(row));
    DRAWER.with(|s| s.set_visible(true))
}
pub fn enqueue(
    b: &Button,
    url: String,
    dest: PathBuf,
    size: Option<u64>,
    cmd: Option<Vec<String>>,
    page: Option<glib::WeakRef<Panel>>,
    digest: String,
) {
    if QUEUE.with_borrow(|q| {
        q.iter()
            .any(|r| r.job.dest == dest && !r.control.cancel.get())
    }) {
        b.set_tooltip_text(Some(tr("В очереди")));
        return;
    }
    let row = Panel::new(Horizontal, 8);
    row.add_css_class("card");
    row.add_css_class("operation");
    let name = label(&dest.file_name().unwrap().to_string_lossy(), "strong");
    name.set_max_width_chars(22);
    name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    name.set_tooltip_text(Some(&url));
    row.append(&name);
    let bar = gtk::ProgressBar::new();
    bar.set_hexpand(true);
    bar.set_show_text(true);
    bar.set_ellipsize(gtk::pango::EllipsizeMode::End);
    bar.set_text(Some(tr("В очереди")));
    row.append(&bar);
    let pause = Button::with_label(tr("Пауза"));
    let close = Button::with_label(tr("Отмена"));
    let control = Rc::new(Control::default());
    let c = control.clone();
    pause.connect_clicked(move |b| {
        let paused = !c.paused.get();
        c.paused.set(paused);
        b.set_label(tr(if paused {
            "Продолжить"
        } else {
            "Пауза"
        }))
    });
    let weak = row.downgrade();
    let c = control.clone();
    close.connect_clicked(move |_| {
        c.cancel.set(true);
        if let Some(row) = weak.upgrade() {
            remove(&row)
        }
    });
    row.append(&pause);
    row.append(&close);
    append(&row);
    b.set_sensitive(false);
    QUEUE.with_borrow_mut(|q| {
        q.push(Row {
            job: {
                let mut j = FileJob::new(dest, url, size);
                j.digest = digest;
                j
            },
            bar,
            pause,
            close,
            control,
            origin: b.downgrade(),
            cmd,
            page,
            sample: (Instant::now(), 0),
            speed: 0.,
            ready: false,
        })
    });
}
impl Row {
    fn progress(&mut self) {
        let n = self.job.tmp.metadata().map(|m| m.len()).unwrap_or(0);
        let elapsed = self.sample.0.elapsed().as_secs_f64();
        if elapsed >= 0.8 || n < self.sample.1 {
            self.speed = n.saturating_sub(self.sample.1) as f64 / elapsed.max(0.01);
            self.sample = (Instant::now(), n)
        }
        let mut msg = format!("{:.1} MiB", n as f64 / 1048576.);
        if let Some(total) = self.job.size.filter(|n| *n > 0) {
            self.bar.set_fraction((n as f64 / total as f64).min(1.));
            msg.push_str(&format!(
                " / {:.1} MiB · {:.0}%",
                total as f64 / 1048576.,
                self.bar.fraction() * 100.
            ));
        } else {
            self.bar.pulse()
        }
        if self.speed > 0. {
            msg.push_str(&format!(" · {:.2} MiB/s", self.speed / 1048576.));
            if let Some(total) = self.job.size.filter(|t| *t > n) {
                let sec = ((total - n) as f64 / self.speed).ceil() as u64;
                msg.push_str(&format!(" · ≈ {}:{:02}", sec / 60, sec % 60))
            }
        }
        self.bar.set_text(Some(&msg))
    }
    fn finish(&self, msg: &str) {
        self.control.done.set(true);
        self.pause.set_visible(false);
        self.close.set_label(tr("Закрыть"));
        self.bar.set_text(Some(msg));
        self.bar.set_tooltip_text(Some(msg));
    }
    fn tick(&mut self, occupied: &mut bool) {
        if self.control.cancel.get() {
            if let Some(b) = self.origin.upgrade() {
                b.set_sensitive(true)
            }
            return;
        }
        if self.ready {
            if self.cmd.is_some() && jobs::busy() {
                self.bar.set_text(Some("Ожидание установки…"));
                return;
            }
            if let Some(cmd) = self.cmd.take() {
                jobs::start(cmd)
            }
            self.finish(&format!(
                "{} · {}",
                self.job.report,
                self.job.dest.display()
            ));
            if let Some(origin) = self.origin.upgrade() {
                let path = self.job.dest.clone();
                let kind = downloads::kind(&path.file_name().unwrap().to_string_lossy());
                if matches!(kind, "AppImage" | "Executable") {
                    if let Some(parent) = origin.parent().and_then(|w| w.downcast::<Panel>().ok()) {
                        let weak = origin.downgrade();
                        live_actions::bind(&parent, move |p| {
                            let Some(b) = weak.upgrade() else { return };
                            let present = path.is_file() && !path.is_symlink();
                            b.set_visible(!present);
                            b.set_sensitive(!present);
                            if present {
                                inventory::local(
                                    p,
                                    App {
                                        local_image: inventory::save(&path.to_string_lossy()),
                                        ..App::default()
                                    },
                                );
                            }
                        });
                    }
                }
            }
            dismiss_completed(&self.close);
            if let Some(panel) = self.page.take().and_then(|p| p.upgrade()) {
                let k = downloads::kind(&self.job.dest.file_name().unwrap().to_string_lossy());
                if panel
                    .first_child()
                    .and_then(|w| w.widget_name().strip_prefix("portable-").map(str::to_owned))
                    .as_deref()
                    == Some(k)
                {
                    while let Some(c) = panel.first_child() {
                        panel.remove(&c)
                    }
                    portable_page(&panel, "", k)
                }
            }
            return;
        }
        if self.control.paused.get() || *occupied {
            if let Err(e) = self.job.pause(true) {
                self.finish(&e.to_string());
                return;
            }
            self.bar.set_text(Some(tr(if self.control.paused.get() {
                "Пауза"
            } else {
                "В очереди"
            })));
            self.sample = (Instant::now(), self.sample.1);
            self.speed = 0.;
            return;
        }
        *occupied = true;
        match self.job.poll() {
            Ok(false) if self.job.release_at.is_some() => {
                self.pause.set_visible(false);
                let left = self
                    .job
                    .release_at
                    .unwrap()
                    .saturating_duration_since(Instant::now())
                    .as_secs()
                    + 1;
                self.bar
                    .set_text(Some(&format!("Добавление через {left} с")));
                self.bar.set_fraction(1.);
            }
            Ok(false) if self.job.checking.is_some() => {
                self.pause.set_visible(false);
                self.bar.set_text(Some(tr("Проверка файла…")));
                self.bar.pulse()
            }
            Ok(false) => self.progress(),
            Ok(true) => {
                self.ready = true;
                if self
                    .job
                    .dest
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("appimage"))
                {
                    let path = self.job.dest.clone();
                    task(
                        move || launchers::appimage(&path).map(|_| launchers::refresh()),
                        |_| live_actions::refresh(),
                    );
                }
                self.pause.set_visible(false);
                self.bar.set_fraction(1.);
                self.bar.set_text(Some(tr("Готово")));
                inventory::reset()
            }
            Err(e) => {
                self.finish(&e.to_string());
                if let Some(b) = self.origin.upgrade() {
                    b.set_sensitive(true)
                }
            }
        }
    }
}
pub fn mount(outer: &Panel) {
    DRAWER.with(|s| {
        ROWS.with(|p| s.set_child(Some(p)));
        s.set_visible(false);
        outer.append(s)
    });
    glib::timeout_add_local(Duration::from_millis(140), || {
        QUEUE.with_borrow_mut(|q| {
            let mut occupied = false;
            q.retain_mut(|item| {
                item.tick(&mut occupied);
                !item.control.done.get() && !item.control.cancel.get()
            })
        });
        glib::ControlFlow::Continue
    });
    let drop = gtk::DropTarget::new(gio::File::static_type(), gdk::DragAction::COPY);
    drop.connect_drop(|_, v, _, _| {
        if let Ok(file) = v.get::<gio::File>() {
            if let Some(path) = file.path() {
                return offer(path);
            }
        }
        false
    });
    outer.add_controller(drop);
}
pub fn offer(path: PathBuf) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let k = downloads::kind(name);
    let flat = name.to_ascii_lowercase().ends_with(".flatpak")
        || name.to_ascii_lowercase().ends_with(".flatpakref");
    if (k == "Orbit" && !flat)
        || k == "Executable"
        || !path.is_file()
        || name.starts_with('.')
        || name.contains(char::is_control)
    {
        return false;
    }
    let row = Panel::new(Horizontal, 8);
    row.add_css_class("card");
    row.add_css_class("operation");
    let l = label(name, "strong");
    l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    l.set_hexpand(true);
    l.set_tooltip_text(Some(&path.display().to_string()));
    row.append(&l);
    let dest = downloads::folder(k).join(name);
    let cmd = downloads::installer(&dest);
    let add = Button::with_label(tr(if cmd.is_some() {
        "Установить"
    } else {
        "Добавить"
    }));
    add.add_css_class("primary");
    let weak = row.downgrade();
    let close = button("Закрыть", move || {
        if let Some(row) = weak.upgrade() {
            remove(&row)
        }
    });
    let close2 = close.clone();
    add.connect_clicked(move |b| {
        if jobs::busy() {
            l.set_text("Дождитесь окончания установки");
            return;
        }
        b.set_sensitive(false);
        close2.set_sensitive(false);
        let (src, dst, cmd, b, label, close) = (
            path.clone(),
            dest.clone(),
            cmd.clone(),
            b.clone(),
            l.clone(),
            close2.clone(),
        );
        task(
            move || {
                if src == dst {
                    if downloads::matches_file(&src, k) {
                        if k == "AppImage" {
                            launchers::appimage(&src)?;
                            launchers::refresh()
                        }
                        Ok(())
                    } else {
                        Err(Error::other("Неверный формат"))
                    }
                } else {
                    downloads::store(&src, &dst, k)
                }
            },
            move |r| {
                close.set_sensitive(true);
                match r {
                    Ok(()) => {
                        live_actions::refresh();
                        b.set_visible(false);
                        label.set_text(tr("Готово"));
                        dismiss_completed(&close);
                        if let Some(cmd) = cmd {
                            jobs::start(cmd)
                        } else if k == "DEB" {
                            label.set_text("Добавлено в DEB · Найти и установить")
                        }
                    }
                    Err(e) => {
                        label.set_text(&e.to_string());
                        b.set_sensitive(true)
                    }
                }
            },
        );
    });
    row.append(&add);
    row.append(&close);
    append(&row);
    true
}
#[test]
fn disk_budget() {
    assert!(budget(RESERVE + 100, 101).is_err());
    assert_eq!(budget(RESERVE + 100, 100).unwrap(), 100);
}

#[test]
#[ignore]
fn pause_resume_cancel() {
    let folder = std::env::temp_dir().join(format!("orbit-pause-{}", glib::uuid_string_random()));
    let dest = folder.join("orbit-store");
    let url = "https://github.com/canek565/Orbit/releases/download/v0.1.4/orbit-store";
    let mut j = FileJob::new(dest.clone(), url.into(), None);
    j.begin().unwrap();
    j.pause(true).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    assert!(j.child.as_mut().unwrap().try_wait().unwrap().is_none());
    let tmp = j.tmp.clone();
    drop(j);
    assert!(!tmp.exists() && !dest.exists());
    let mut j = FileJob::new(dest.clone(), url.into(), None);
    j.begin().unwrap();
    j.pause(true).unwrap();
    j.pause(false).unwrap();
    while !j.poll().unwrap() {
        std::thread::sleep(Duration::from_millis(100))
    }
    assert_eq!(
        fs::read(&dest).unwrap(),
        fs::read("../v0.1.4/orbit-store").unwrap()
    );
    fs::remove_file(dest).unwrap();
    fs::remove_dir(folder).unwrap()
}

pub fn shutdown() {
    QUEUE.with_borrow_mut(|q| q.clear())
}
#[test]
fn failed_verification_never_publishes() {
    let root = std::env::temp_dir().join(glib::uuid_string_random().as_str());
    fs::create_dir(&root).unwrap();
    let dest = root.join("example.zip");
    let mut j = FileJob::new(dest.clone(), "".into(), None);
    fs::write(&j.tmp, b"file").unwrap();
    let tmp = j.tmp.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    j.checking = Some(rx);
    tx.send(safety::check(&tmp, "sha256:invalid")).unwrap();
    assert!(j.poll().is_err());
    drop(j);
    assert!(!dest.exists() && !tmp.exists());
    fs::remove_dir(root).unwrap()
}
#[test]
fn cancel_before_appimage_publish() {
    let dir = std::env::temp_dir().join(glib::uuid_string_random().as_str());
    fs::create_dir(&dir).unwrap();
    let dest = dir.join("demo.AppImage");
    let mut file = FileJob::new(dest.clone(), String::new(), None);
    fs::write(&file.tmp, b"temporary").unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    tx.send(Ok("checked".into())).unwrap();
    file.checking = Some(rx);
    assert!(!file.poll().unwrap());
    assert!(file.release_at.is_some());
    drop(file);
    assert!(!dest.exists());
    fs::remove_dir(dir).unwrap()
}
