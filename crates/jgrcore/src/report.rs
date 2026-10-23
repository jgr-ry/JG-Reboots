//! Before/after reports: a snapshot of the PC is taken when a batch starts and when it ends,
//! and the differences (apps, tweaks, free space, devices without drivers) are written as a
//! self-contained HTML page next to the logs.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{
    catalog::Catalog,
    inventory::Volume,
    queue::{Batch, ItemStatus},
    tweaks::TweakCatalog,
};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub taken_ms: u64,
    pub computer: String,
    pub os: String,
    /// Catalog app ids installed.
    pub installed: Vec<String>,
    /// Tweak ids that are on.
    pub tweaks_on: Vec<String>,
    pub volumes: Vec<Volume>,
    pub problem_devices: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diff {
    pub apps_added: Vec<String>,
    pub apps_removed: Vec<String>,
    pub tweaks_on: Vec<String>,
    pub tweaks_off: Vec<String>,
    /// (drive, free before, free after)
    pub space: Vec<(String, u64, u64)>,
    pub problem_devices: (usize, usize),
}

pub fn diff(before: &Snapshot, after: &Snapshot) -> Diff {
    let set = |v: &Vec<String>| v.iter().cloned().collect::<BTreeSet<_>>();
    let (ib, ia) = (set(&before.installed), set(&after.installed));
    let (tb, ta) = (set(&before.tweaks_on), set(&after.tweaks_on));
    Diff {
        apps_added: ia.difference(&ib).cloned().collect(),
        apps_removed: ib.difference(&ia).cloned().collect(),
        tweaks_on: ta.difference(&tb).cloned().collect(),
        tweaks_off: tb.difference(&ta).cloned().collect(),
        space: before.volumes.iter().filter_map(|v| after.volumes.iter().find(|a| a.letter == v.letter).map(|a| (v.letter.clone(), v.free_bytes, a.free_bytes))).collect(),
        problem_devices: (before.problem_devices, after.problem_devices),
    }
}

pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

fn gb(b: u64) -> String {
    format!("{:.1} GB", b as f64 / 1e9)
}

struct Words {
    title: &'static str,
    when: &'static str,
    summary: &'static str,
    steps: &'static str,
    ok: &'static str,
    failed: &'static str,
    cancelled: &'static str,
    added: &'static str,
    removed: &'static str,
    tweaks_on: &'static str,
    tweaks_off: &'static str,
    space: &'static str,
    devices: &'static str,
    before: &'static str,
    after: &'static str,
    nothing: &'static str,
    footer: &'static str,
}

const ES: Words = Words {
    title: "Informe de JG Reboots",
    when: "Hecho el",
    summary: "Resumen",
    steps: "Pasos",
    ok: "correctos",
    failed: "con error",
    cancelled: "cancelados",
    added: "Apps nuevas",
    removed: "Apps que ya no están",
    tweaks_on: "Ajustes activados",
    tweaks_off: "Ajustes desactivados",
    space: "Espacio libre",
    devices: "Dispositivos sin driver",
    before: "Antes",
    after: "Después",
    nothing: "Sin cambios",
    footer: "Generado por JG Reboots",
};

const EN: Words = Words {
    title: "JG Reboots report",
    when: "Made on",
    summary: "Summary",
    steps: "Steps",
    ok: "ok",
    failed: "failed",
    cancelled: "cancelled",
    added: "New apps",
    removed: "Apps no longer there",
    tweaks_on: "Settings turned on",
    tweaks_off: "Settings turned off",
    space: "Free space",
    devices: "Devices without a driver",
    before: "Before",
    after: "After",
    nothing: "No changes",
    footer: "Made by JG Reboots",
};

/// The report page. `when` is the formatted date; `status_text` names an item status.
#[allow(clippy::too_many_arguments)]
pub fn html(
    batch: &Batch,
    before: &Snapshot,
    after: &Snapshot,
    catalog: &Catalog,
    tweaks: &TweakCatalog,
    lang: &str,
    when: &str,
    status_text: &dyn Fn(ItemStatus) -> String,
) -> String {
    let w = if lang == "en" { &EN } else { &ES };
    let d = diff(before, after);
    let app_name = |id: &String| catalog.app(id).map(|a| a.name.clone()).unwrap_or_else(|| id.clone());
    let tweak_name = |id: &String| tweaks.tweak(id).and_then(|t| t.name.get(lang).or_else(|| t.name.get("es")).cloned()).unwrap_or_else(|| id.clone());
    let list = |title: &str, items: Vec<String>| {
        if items.is_empty() {
            String::new()
        } else {
            format!("<h3>{}</h3><ul>{}</ul>", escape(title), items.iter().map(|i| format!("<li>{}</li>", escape(i))).collect::<String>())
        }
    };
    let count = |f: fn(ItemStatus) -> bool| batch.items.iter().filter(|i| f(i.status)).count();
    let mut changes = String::new();
    changes += &list(w.added, d.apps_added.iter().map(app_name).collect());
    changes += &list(w.removed, d.apps_removed.iter().map(app_name).collect());
    changes += &list(w.tweaks_on, d.tweaks_on.iter().map(tweak_name).collect());
    changes += &list(w.tweaks_off, d.tweaks_off.iter().map(tweak_name).collect());
    if changes.is_empty() {
        changes = format!("<p class=muted>{}</p>", w.nothing);
    }
    let space: String = d
        .space
        .iter()
        .map(|(l, b, a)| {
            let delta = *a as i128 - *b as i128;
            format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td class={}>{}{}</td></tr>",
                escape(l),
                gb(*b),
                gb(*a),
                if delta < 0 { "neg" } else { "pos" },
                if delta < 0 { "−" } else { "+" },
                gb(delta.unsigned_abs() as u64)
            )
        })
        .collect();
    let steps: String = batch
        .items
        .iter()
        .map(|i| {
            let cls = match i.status {
                ItemStatus::Failed => "bad",
                ItemStatus::Cancelled | ItemStatus::Queued => "muted",
                _ => "good",
            };
            format!("<tr><td>{}</td><td class={cls}>{}</td><td class=muted>{}</td></tr>", escape(&i.name), escape(&status_text(i.status)), escape(i.code.as_deref().unwrap_or("")))
        })
        .collect();
    format!(
        r#"<!doctype html><html lang="{lang}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title}</title>
<style>
:root{{color-scheme:light dark;--bg:#f5f5f7;--card:#fff;--text:#1d1d1f;--muted:#86868b;--good:#1f9d3f;--bad:#d70015;--accent:#5a4bf5;--sep:rgba(0,0,0,.08)}}
@media (prefers-color-scheme:dark){{:root{{--bg:#1c1c1e;--card:#2c2c2e;--text:#f5f5f7;--muted:#98989d;--good:#32d74b;--bad:#ff453a;--sep:rgba(255,255,255,.1)}}}}
body{{margin:0;background:var(--bg);color:var(--text);font:15px/1.5 "Segoe UI Variable Text","Segoe UI",system-ui,sans-serif}}
main{{max-width:820px;margin:0 auto;padding:32px 20px 60px}}
header{{padding:28px;border-radius:18px;background:linear-gradient(135deg,#8b6bff,#2f7cf6);color:#fff;margin-bottom:20px}}
header h1{{margin:0 0 4px;font-size:28px;letter-spacing:-.02em}} header p{{margin:0;opacity:.85}}
section{{background:var(--card);border-radius:14px;padding:18px 22px;margin:14px 0;box-shadow:0 1px 3px rgba(0,0,0,.06)}}
h2{{font-size:17px;margin:0 0 10px}} h3{{font-size:14px;margin:14px 0 4px;color:var(--muted)}}
table{{width:100%;border-collapse:collapse}} td,th{{text-align:left;padding:7px 4px;border-top:1px solid var(--sep)}} th{{color:var(--muted);font-weight:600;border-top:0}}
.good{{color:var(--good)}} .bad{{color:var(--bad)}} .muted{{color:var(--muted)}} .neg{{color:var(--bad)}} .pos{{color:var(--good)}}
.chips{{display:flex;gap:10px;flex-wrap:wrap}} .chip{{padding:6px 12px;border-radius:99px;background:var(--bg);font-weight:600}}
ul{{margin:4px 0;padding-left:20px}} footer{{color:var(--muted);font-size:12px;text-align:center;margin-top:24px}}
</style></head><body><main>
<header><h1>{title}</h1><p>{computer} · {os}</p><p>{when_label} {when}{batch_title}</p></header>
<section><h2>{summary}</h2><div class=chips><span class="chip good">{ok} {ok_w}</span><span class="chip bad">{failed} {failed_w}</span><span class="chip muted">{cancelled} {cancelled_w}</span></div>{changes}</section>
<section><h2>{steps_w}</h2><table>{steps}</table></section>
<section><h2>{space_w}</h2><table><tr><th></th><th>{before_w}</th><th>{after_w}</th><th></th></tr>{space}</table>
<h3>{devices_w}</h3><p>{before_w}: {db} · {after_w}: {da}</p></section>
<footer>{footer}</footer></main></body></html>"#,
        title = w.title,
        computer = escape(&after.computer),
        os = escape(&after.os),
        when_label = w.when,
        when = escape(when),
        batch_title = batch.title.as_ref().map(|t| format!(" · {}", escape(t))).unwrap_or_default(),
        summary = w.summary,
        ok = count(ItemStatus::is_success),
        ok_w = w.ok,
        failed = count(|s| s == ItemStatus::Failed),
        failed_w = w.failed,
        cancelled = count(|s| s == ItemStatus::Cancelled),
        cancelled_w = w.cancelled,
        steps_w = w.steps,
        space_w = w.space,
        before_w = w.before,
        after_w = w.after,
        devices_w = w.devices,
        db = d.problem_devices.0,
        da = d.problem_devices.1,
        footer = w.footer,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::new_batch;

    #[test]
    fn diff_and_html() {
        let before = Snapshot {
            installed: vec!["7zip".into()],
            tweaks_on: vec![],
            volumes: vec![Volume { letter: "C:".into(), size_bytes: 500_000_000_000, free_bytes: 300_000_000_000 }],
            problem_devices: 2,
            computer: "PC".into(),
            ..Default::default()
        };
        let after = Snapshot {
            installed: vec!["7zip".into(), "vlc".into()],
            tweaks_on: vec!["x".into()],
            volumes: vec![Volume { letter: "C:".into(), size_bytes: 500_000_000_000, free_bytes: 299_000_000_000 }],
            problem_devices: 0,
            computer: "PC <script>".into(),
            ..Default::default()
        };
        let d = diff(&before, &after);
        assert_eq!(d.apps_added, ["vlc"]);
        assert_eq!(d.tweaks_on, ["x"]);
        assert_eq!(d.space[0], ("C:".into(), 300_000_000_000, 299_000_000_000));
        let c = Catalog::bundled().unwrap();
        let t = TweakCatalog::bundled().unwrap();
        let mut b = new_batch(1, &[]);
        b.title = Some("Mi PC".into());
        let h = html(&b, &before, &after, &c, &t, "es", "23/10/2026", &|s| format!("{s:?}"));
        assert!(h.contains("VLC") && h.contains("Mi PC") && h.contains("−1.0 GB"));
        assert!(h.contains("PC &lt;script&gt;") && !h.contains("<script>"));
    }
}
