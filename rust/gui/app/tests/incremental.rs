//! Incremental analysis in the app (17f, kittest): with the preference
//! "Enable incremental analysis", the file shown is the current chapter;
//! its rules are listed with a checkbox each (upstream's editor gutter);
//! unchecking one disables the rule in KaSa's analysis (the dead rules
//! change), "Restart analysis" enables them all again, "remove" takes a
//! rule out for good; an edit of the chapter patches the analysis.
//! Upstream's use case (examples/incremental_analysis/use_case).

use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use kappa_gui_app::KappaApp;
use kappa_gui_core::EngineHandle;
use std::time::{Duration, Instant};

type R<T> = Result<T, String>;

const WRONG: &str = include_str!("../../../../examples/incremental_analysis/use_case/wrong_model.ka");
const CORRECT: &str = include_str!("../../../../examples/incremental_analysis/use_case/correct_model.ka");

fn harness() -> R<Harness<'static, KappaApp>> {
    let engine = EngineHandle::spawn().map_err(|e| e.to_string())?;
    let app = KappaApp::new(engine, None);
    Ok(Harness::builder()
        .with_size(egui::vec2(1400.0, 900.0))
        .build_ui_state(|ui: &mut egui::Ui, app: &mut KappaApp| app.show(ui), app))
}

fn frames(h: &mut Harness<'_, KappaApp>) {
    let _ = h.run_ok();
}

fn wait(h: &mut Harness<'_, KappaApp>, what: &str, cond: impl Fn(&KappaApp) -> bool) -> R<()> {
    let t0 = Instant::now();
    loop {
        frames(h);
        if cond(h.state()) {
            return Ok(());
        }
        if t0.elapsed() > Duration::from_secs(300) {
            let a = h.state();
            return Err(format!(
                "timeout waiting for {what}: messages {:?}, busy {}, dead rules {}, working set {:?}",
                a.messages,
                a.is_busy(),
                dead_rules(a),
                a.views.working_set.iter().map(|r| (r.id, r.enabled)).collect::<Vec<_>>()
            ));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn dead_rules(a: &KappaApp) -> usize {
    a.diagnostics.iter().filter(|d| d.text.starts_with("Dead rule")).count()
}

fn settled(a: &KappaApp) -> bool {
    a.project_ok.is_some() && !a.is_busy()
}

fn set_model(h: &mut Harness<'_, KappaApp>, text: &str) -> R<()> {
    h.get_by_label("Model").set_text_value_accesskit(text);
    frames(h);
    wait(h, "the project reloaded", settled)
}

/// The label of the checkbox of rule `id`
fn rule_label(a: &KappaApp, id: i64) -> R<String> {
    let r = a.views.working_set.iter().find(|r| r.id == id).ok_or(format!("no rule {id}"))?;
    let line = r.range.as_ref().map(|r| r.from_line).unwrap_or(0);
    let src: String = a.text().lines().nth((line - 1) as usize).unwrap_or("").chars().take(60).collect();
    Ok(format!("line {line}: {src}"))
}

#[test]
fn working_set_checkboxes() -> R<()> {
    let mut h = harness()?;
    wait(&mut h, "the first load", settled)?;
    assert!(h.query_by_label_contains("Working set").is_none());
    h.state_mut().prefs.incremental = true;
    h.state_mut().edited();
    set_model(&mut h, WRONG)?;
    wait(&mut h, "the working set", |a| a.views.working_set.len() == 9 && settled(a))?;
    assert_eq!(h.state().project_ok, Some(true));
    assert_eq!(dead_rules(h.state()), 0);
    assert!(h.query_by_label("Working set (9 rules)").is_some());
    let label = rule_label(h.state(), 1)?;
    assert!(h.query_by_label(&label).is_some(), "{label}");

    // the corrected model: the analysis is patched, one dead rule
    set_model(&mut h, CORRECT)?;
    wait(&mut h, "the patched analysis", |a| settled(a) && dead_rules(a) == 1)?;

    // uncheck rule 1: 7 dead rules
    let label = rule_label(h.state(), 1)?;
    h.get_by_label(&label).click();
    frames(&mut h);
    wait(&mut h, "rule 1 disabled", |a| {
        settled(a)
            && dead_rules(a) == 7
            && a.views.working_set.iter().any(|r| r.id == 1 && r.enabled == Some(false))
    })?;
    // check it again
    h.get_by_label(&label).click();
    frames(&mut h);
    wait(&mut h, "rule 1 enabled", |a| {
        settled(a) && dead_rules(a) == 1 && a.views.working_set.iter().all(|r| r.enabled == Some(true))
    })?;
    // disable it, then restart the analysis
    h.get_by_label(&label).click();
    frames(&mut h);
    wait(&mut h, "rule 1 disabled", |a| settled(a) && dead_rules(a) == 7)?;
    h.get_by_label("Restart analysis").click();
    frames(&mut h);
    wait(&mut h, "the analysis restarted", |a| {
        settled(a) && dead_rules(a) == 1 && a.views.working_set.iter().all(|r| r.enabled == Some(true))
    })?;

    // remove the first rule listed for good
    // (the list is in the order of the lines)
    let first = h.state().views.working_set.iter().min_by_key(|r| r.range.as_ref().map(|r| (r.from_line, r.from_chr))).ok_or("empty")?.id;
    h.get_all_by_label("remove").next().ok_or("no remove button")?.click();
    frames(&mut h);
    wait(&mut h, "the rule removed", |a| {
        settled(a) && a.views.working_set.iter().all(|r| r.id != first || r.enabled.is_none())
    })?;
    assert!(h.query_by_label_contains("(removed)").is_some() || h.state().views.working_set.iter().all(|r| r.id != first));

    // incremental analysis off: no working set
    h.state_mut().prefs.incremental = false;
    h.state_mut().edited();
    wait(&mut h, "the project reloaded", |a| settled(a) && a.views.working_set.is_empty())?;
    assert!(h.query_by_label_contains("Working set").is_none());
    assert_eq!(dead_rules(h.state()), 1);
    Ok(())
}
