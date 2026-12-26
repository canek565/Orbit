use super::*;
fn releases(data: Value) -> Vec<Value> {
    let mut rows = match data {
        Value::Array(rows) => rows,
        _ => return vec![],
    };
    let mut seen = std::collections::HashSet::new();
    rows.retain(|r| {
        r["draft"] != true
            && r["tag_name"].as_str().is_some_and(|t| {
                !t.trim().is_empty() && !t.contains(char::is_control) && seen.insert(t.to_owned())
            })
    });
    rows.sort_by_key(|r| r["prerelease"] == true || r["upcoming_release"] == true);
    rows
}
fn caption(r: &Value) -> String {
    let date = ["published_at", "released_at", "created_at"]
        .iter()
        .find_map(|&k| r[k].as_str()?.get(..10))
        .unwrap_or("");
    let test = if r["prerelease"] == true || r["upcoming_release"] == true {
        "   ·   Preview"
    } else {
        ""
    };
    let tag = r["tag_name"].as_str().unwrap_or_default();
    let mut platforms = Vec::new();
    for a in r["assets"].as_array().into_iter().flatten() {
        let os = downloads::platform(a["name"].as_str().unwrap_or_default(), tag);
        if !os.is_empty() && !platforms.contains(&os) {
            platforms.push(os)
        }
    }
    format!("{tag}   {date}   {}{test}", platforms.join(" / "))
        .trim_end()
        .to_owned()
}
fn notes(p: &Panel, r: &Value) {
    let Some(text) = ["body", "description"]
        .iter()
        .filter_map(|&k| r[k].as_str())
        .map(str::trim)
        .find(|s| !s.is_empty())
    else {
        return;
    };
    let exp = gtk::Expander::new(Some(tr("Что нового")));
    let l = label("", "hint");
    l.set_text(&text.replace('\0', ""));
    l.set_selectable(true);
    l.set_wrap(true);
    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(230)
        .child(&l)
        .build();
    exp.set_child(Some(&scroll));
    p.append(&exp);
}
pub fn picker(p: &Panel, data: Value, auto: bool, render: impl Fn(&Panel, &Value) + 'static) {
    let rows = releases(data);
    if rows.is_empty() {
        p.append(&label("Пока нет опубликованных версий", "hint"));
        return;
    }
    let mut names: Vec<String> = rows.iter().map(caption).collect();
    if auto {
        names.insert(0, tr("Последние сборки по платформам").into())
    }
    let menu = gtk::DropDown::from_strings(&names.iter().map(String::as_str).collect::<Vec<_>>());
    menu.set_enable_search(true);
    let header = Panel::new(Horizontal, 10);
    header.append(&label("Выбор версии", "strong"));
    header.append(&menu);
    p.append(&header);
    let output = Panel::new(Vertical, 8);
    p.append(&output);
    let all = Value::Array(rows);
    let refresh = move |menu: &gtk::DropDown| {
        while let Some(child) = output.first_child() {
            output.remove(&child)
        }
        let index = menu.selected() as usize;
        if auto && index == 0 {
            render(&output, &all);
            return;
        }
        let Some(r) = all.get(index - usize::from(auto)) else {
            return;
        };
        notes(&output, r);
        render(&output, &Value::Array(vec![r.clone()]));
    };
    refresh(&menu);
    menu.connect_selected_notify(refresh);
}
pub fn github(p: &Panel, repo: &'static str, data: Value) {
    picker(p, data, true, move |out, selected| {
        if downloads::show(out, repo, selected) {
            return;
        }
        let Some(r) = selected.get(0) else { return };
        let mut found = false;
        for a in r["assets"].as_array().into_iter().flatten() {
            let (Some(name), Some(url)) = (a["name"].as_str(), a["browser_download_url"].as_str())
            else {
                continue;
            };
            if url.starts_with(&format!("https://github.com/{repo}/releases/download/"))
                && !name.starts_with('.')
                && !name.contains('/')
                && !name.contains(char::is_control)
                && !name.is_empty()
            {
                out.append(&downloads::download(
                    name,
                    url,
                    a["size"].as_u64(),
                    None,
                    a["digest"].as_str(),
                ));
                found = true
            }
        }
        if !found {
            out.append(&label("Нет файлов в этом выпуске", "hint"))
        }
    })
}
#[test]
fn versions_and_dates() {
    let rows = releases(
        serde_json::json!([{"tag_name":"beta","prerelease":true},{"tag_name":"draft","draft":true},{"tag_name":"v3","released_at":"2026-09-10T12:00:00Z"},{"tag_name":"v3"},{"tag_name":"v2"},{"tag_name":""}]),
    );
    assert_eq!(rows.len(), 3);
    assert!(caption(&rows[0]).contains("2026-09-10"));
    assert_eq!(rows[1]["tag_name"], "v2");
    assert!(caption(&rows[2]).contains("Preview"))
}
