use super::*;
use std::collections::{BTreeMap, BTreeSet};
#[derive(Debug, Default, Clone, Copy)]
struct Size {
    download: u64,
    disk: u64,
}
impl Size {
    fn add(&mut self, other: Self) {
        self.download = self.download.saturating_add(other.download);
        self.disk = self.disk.saturating_add(other.disk);
    }
}
#[derive(Default)]
struct Estimate {
    total: Size,
    partial: bool,
    platforms: BTreeMap<String, Option<Size>>,
}
fn estimate(data: &str, ids: &[String], installed: &str) -> Estimate {
    let mut needed = ids.iter().map(String::as_str).collect::<BTreeSet<_>>();
    let installed = installed
        .lines()
        .map(|s| s.trim_start_matches("runtime/"))
        .collect::<BTreeSet<_>>();
    let mut out = Estimate::default();
    let mut runtimes = BTreeMap::new();
    for line in data.lines() {
        let mut fields = line.split('\t');
        let Some(reference) = fields.next() else {
            continue;
        };
        let Some(runtime) = fields.next() else {
            continue;
        };
        let size = fields
            .next()
            .and_then(discover::bytes)
            .zip(fields.next().and_then(discover::bytes))
            .map(|(download, disk)| Size { download, disk });
        if let Some(r) = reference.strip_prefix("runtime/") {
            runtimes.insert(r, size);
            continue;
        }
        let Some(r) = reference.strip_prefix("app/") else {
            continue;
        };
        let mut parts = r.split('/');
        let Some(id) = parts.next() else { continue };
        if parts.next() != Some(std::env::consts::ARCH)
            || parts.next() != Some("stable")
            || !needed.remove(id)
        {
            continue;
        }
        if let Some(size) = size {
            out.total.add(size)
        } else {
            out.partial = true
        }
        let runtime = runtime.trim_start_matches("runtime/");
        if runtime.is_empty() || runtime == "-" {
            out.partial = true
        } else if !installed.contains(runtime) {
            out.platforms.insert(runtime.into(), None);
        }
    }
    out.partial |= !needed.is_empty();
    for (key, entry) in &mut out.platforms {
        *entry = runtimes.get(key.as_str()).copied().flatten();
        if let Some(size) = entry {
            out.total.add(*size)
        } else {
            out.partial = true
        }
    }
    out
}
pub fn amount(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        format!("{:.2} GB", bytes as f64 / 1e9)
    } else if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1e6)
    } else {
        format!("{} kB", bytes.div_ceil(1000))
    }
}
fn location(scope: &str) -> PathBuf {
    if scope == "--user" {
        std::env::var_os("FLATPAK_USER_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| glib::user_data_dir().join("flatpak"))
    } else {
        std::env::var_os("FLATPAK_SYSTEM_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/var/lib/flatpak"))
    }
}
fn free(path: &std::path::Path) -> Option<u64> {
    let info = gio::File::for_path(path)
        .query_filesystem_info("filesystem::free", None::<&gio::Cancellable>)
        .ok()?;
    info.has_attribute("filesystem::free")
        .then(|| info.attribute_uint64("filesystem::free"))
}
fn calculate(scope: &str, ids: &[String]) -> Option<(Estimate, Option<u64>)> {
    let catalog = maintenance::read(
        "flatpak",
        &[
            "remote-ls",
            scope,
            "--cached",
            "--columns=ref,runtime,download-size,installed-size",
            "flathub",
        ],
    )
    .ok()?;
    let mut installed =
        maintenance::read("flatpak", &["list", scope, "--runtime", "--columns=ref"]).ok();
    if scope == "--user" {
        if let Some(ref mut local) = installed {
            local.push('\n');
            local.push_str(
                &maintenance::read(
                    "flatpak",
                    &["list", "--system", "--runtime", "--columns=ref"],
                )
                .unwrap_or_default(),
            );
        }
    }
    let mut plan = estimate(&catalog, ids, installed.as_deref().unwrap_or(""));
    plan.partial |= installed.is_none();
    Some((plan, free(&location(scope))))
}
pub fn show(parent: &Panel, scope: &'static str, ids: Vec<String>) {
    let row = Panel::new(Vertical, 4);
    parent.append(&row);
    let status = label("Flatpak · …", "hint");
    status.set_wrap(true);
    row.append(&status);
    let weak = row.downgrade();
    task(
        move || calculate(scope, &ids),
        move |result| {
            let Some(row) = weak.upgrade() else { return };
            let Some((plan, space)) = result.filter(|(p, _)| p.total.disk > 0) else {
                status.set_text(tr("Размер установки неизвестен"));
                return;
            };
            let mut summary = format!(
                "{} ≈ {}   ·   {} ≈ {}",
                tr("Загрузка"),
                amount(plan.total.download),
                tr("После установки"),
                amount(plan.total.disk)
            );
            if let Some(n) = space {
                summary.push_str(&format!("   ·   {} {}", tr("Свободно"), amount(n)))
            }
            status.set_text(&summary);
            if plan.partial {
                row.append(&label("Неполная оценка", "hint"))
            }
            if space.is_some_and(|n| n < plan.total.disk) {
                let l = label("Места на диске может не хватить", "strong");
                l.set_wrap(true);
                row.append(&l)
            }
            let exp = gtk::Expander::new(Some(&format!(
                "{} · {}",
                tr("Новые среды выполнения"),
                plan.platforms.len()
            )));
            let details = Panel::new(Vertical, 3);
            for (id, cost) in plan.platforms {
                let size = cost.map(|s| amount(s.disk)).unwrap_or_else(|| "—".into());
                let l = label(&format!("{id} · {size}"), "hint");
                l.set_wrap(true);
                details.append(&l)
            }
            let note=label("Общие среды учтены один раз. Дополнения, языковые пакеты и временные файлы могут изменить итог.","hint");
            note.set_wrap(true);
            details.append(&note);
            exp.set_child(Some(&details));
            row.append(&exp);
        },
    )
}
#[test]
fn shared() {
    let arch = std::env::consts::ARCH;
    let runtime = format!("org.example.Platform/{arch}/2");
    let data=format!("app/org.demo.A/{arch}/stable\t{runtime}\t10 MB\t20 MB\napp/org.demo.B/{arch}/stable\t{runtime}\t1 MB\t5 MB\nruntime/{runtime}\t\t100 MB\t1.2 GB\napp/org.demo.B/{arch}/beta\t{runtime}\t90 MB\t95 MB");
    let ids = ["org.demo.A", "org.demo.B", "org.demo.A"].map(String::from);
    let plan = estimate(&data, &ids, "");
    assert!(!plan.partial);
    assert_eq!(plan.total.download, 111_000_000);
    assert_eq!(plan.total.disk, 1_225_000_000);
    assert_eq!(plan.platforms.len(), 1);
    let reused = estimate(&data, &ids, &runtime);
    assert_eq!(reused.total.disk, 25_000_000);
    assert!(reused.platforms.is_empty());
    assert!(estimate(&data, &["unknown".into()], "").partial);
    assert!(estimate(&data.replace("1.2 GB", "?"), &ids, "").partial);
}
#[test]
#[ignore = "needs Flathub cache"]
fn cached() {
    let scope = flatpak_setup::scope().unwrap().unwrap();
    let (plan, space) = calculate(
        scope,
        &["org.mozilla.firefox".into(), "org.gnome.Calculator".into()],
    )
    .unwrap();
    assert!(!plan.partial);
    assert!(plan.total.disk > 0);
    assert!(space.is_some());
    println!(
        "{scope} download {} disk {} new runtimes {}",
        amount(plan.total.download),
        amount(plan.total.disk),
        plan.platforms.len()
    );
}
