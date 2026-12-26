//! The page: an editor with highlighting and the project's errors, the
//! simulation controls, and the plot (Phase 15a slice; GUI.md lists what
//! comes next).

use crate::{highlight, plot, transport};
use kappa_gui_api::{Diagnostic, Plot, PlotLimit, Progress, ProjectFile, Request, Response, Severity, SimulationParameter};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast;

/// The model shown at start (examples/abc.ka)
const DEFAULT_MODEL: &str = include_str!("../../core/tests/models/abc.ka");
const FILE_NAME: &str = "model.ka";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sim {
    None,
    Running,
    Paused,
}

/// The character offset (what a textarea selection counts, for text in
/// the BMP) of line `line` (from 1), byte column `chr` (from 0) of `text`
fn offset_of(text: &str, line: i64, chr: i64) -> u32 {
    let mut off = 0usize;
    for (i, l) in text.split('\n').enumerate() {
        if i as i64 + 1 == line {
            let c = (chr.max(0) as usize).min(l.len());
            let c = (0..=c).rev().find(|c| l.is_char_boundary(*c)).unwrap_or(0);
            return (off + l[..c].chars().count()) as u32;
        }
        off += l.chars().count() + 1;
    }
    off as u32
}

fn describe(d: &Diagnostic) -> String {
    match &d.range {
        Some(r) => format!("[{}:{}:{}] {}", r.file, r.from_line, r.from_chr + 1, d.text),
        None => d.text.clone(),
    }
}

#[component]
pub fn App() -> impl IntoView {
    let (text, set_text) = signal(DEFAULT_MODEL.to_string());
    let (diags, set_diags) = signal(Vec::<Diagnostic>::new());
    let (project_ok, set_project_ok) = signal(false);
    let (observables, set_observables) = signal(Vec::<String>::new());
    let (pause, set_pause) = signal("[T] > 100".to_string());
    let (period, set_period) = signal("1".to_string());
    let (seed, set_seed) = signal(String::new());
    let (progress, set_progress) = signal(None::<Progress>);
    let (plot_data, set_plot) = signal(Plot::default());
    let (sim, set_sim) = signal(Sim::None);
    let (status, set_status) = signal(String::new());
    let (log_x, set_log_x) = signal(false);
    let (log_y, set_log_y) = signal(false);
    let (hidden, set_hidden) = signal(Vec::<bool>::new());
    let parse_gen = StoredValue::new(0u64);
    let poll_gen = StoredValue::new(0u64);
    let textarea = NodeRef::<leptos::html::Textarea>::new();
    let overlay = NodeRef::<leptos::html::Pre>::new();
    let gutter = NodeRef::<leptos::html::Pre>::new();

    // parse + compile the project, 300 ms after the last edit
    let parse = move |delay: i32| {
        let g = parse_gen.get_value() + 1;
        parse_gen.set_value(g);
        spawn_local(async move {
            transport::sleep_ms(delay).await;
            if parse_gen.get_value() != g {
                return;
            }
            let files = vec![ProjectFile { name: FILE_NAME.into(), content: text.get_untracked() }];
            poll_gen.set_value(poll_gen.get_value() + 1);
            match transport::call(Request::LoadProject { files }).await {
                Ok(Response::Project(p)) => {
                    set_diags.set(p.diagnostics);
                    set_project_ok.set(p.ok);
                    set_observables.set(p.observables);
                }
                Ok(r) => set_status.set(format!("unexpected answer {r:?}")),
                Err(e) => {
                    set_project_ok.set(false);
                    set_diags.set(e.messages);
                }
            }
            set_sim.set(Sim::None);
            set_progress.set(None);
            set_plot.set(Plot::default());
        });
    };
    parse(0);

    // follow a running simulation: progress and plot every 250 ms
    let follow = move || {
        let g = poll_gen.get_value() + 1;
        poll_gen.set_value(g);
        spawn_local(async move {
            loop {
                if poll_gen.get_value() != g {
                    return;
                }
                let running = match transport::call(Request::Progress).await {
                    Ok(Response::Progress(p)) => {
                        let r = p.is_running;
                        set_progress.set(Some(p));
                        r
                    }
                    Ok(_) => false,
                    Err(e) => {
                        set_status.set(e.to_string());
                        false
                    }
                };
                if let Ok(Response::Plot(p)) = transport::call(Request::Plot(PlotLimit::default())).await {
                    if poll_gen.get_value() == g {
                        set_plot.set(p);
                    }
                }
                if !running {
                    if poll_gen.get_value() == g {
                        set_sim.set(Sim::Paused);
                    }
                    return;
                }
                transport::sleep_ms(250).await;
            }
        });
    };

    let start = move |_| {
        set_status.set(String::new());
        let plot_period = match period.get_untracked().trim().parse::<f64>() {
            Ok(p) if p > 0. => p,
            _ => return set_status.set("the plot period must be a positive number".into()),
        };
        let seed = match seed.get_untracked().trim() {
            "" => None,
            s => match s.parse::<i64>() {
                Ok(s) => Some(s),
                Err(_) => return set_status.set("the seed must be an integer".into()),
            },
        };
        let p = SimulationParameter { plot_period, pause_condition: pause.get_untracked(), seed, store_trace: false };
        spawn_local(async move {
            match transport::call(Request::Start(p)).await {
                Ok(Response::Started { seed }) => {
                    set_seed.set(seed.to_string());
                    set_sim.set(Sim::Running);
                    follow();
                }
                Ok(r) => set_status.set(format!("unexpected answer {r:?}")),
                Err(e) => set_status.set(e.to_string()),
            }
        });
    };
    let pause_sim = move |_| {
        spawn_local(async move {
            if let Err(e) = transport::call(Request::Pause).await {
                set_status.set(e.to_string());
            }
        })
    };
    let continue_sim = move |_| {
        set_status.set(String::new());
        spawn_local(async move {
            match transport::call(Request::Continue { pause_condition: pause.get_untracked() }).await {
                Ok(_) => {
                    set_sim.set(Sim::Running);
                    follow();
                }
                Err(e) => set_status.set(e.to_string()),
            }
        })
    };
    let stop = move |_| {
        poll_gen.set_value(poll_gen.get_value() + 1);
        spawn_local(async move {
            if let Err(e) = transport::call(Request::Stop).await {
                set_status.set(e.to_string());
            }
            set_sim.set(Sim::None);
            set_progress.set(None);
            set_plot.set(Plot::default());
        })
    };

    // select the text of a diagnostic in the editor
    let goto = move |d: &Diagnostic| {
        let (Some(r), Some(ta)) = (&d.range, textarea.get()) else { return };
        let t = text.get_untracked();
        let a = offset_of(&t, r.from_line, r.from_chr);
        let b = offset_of(&t, r.to_line, r.to_chr).max(a);
        let _ = ta.focus();
        let _ = ta.set_selection_range(a, b);
    };

    let error_lines = move || {
        diags.with(|l| l.iter().filter_map(|d| d.range.as_ref().map(|r| r.from_line)).collect::<Vec<i64>>())
    };

    let on_scroll = move |ev: leptos::ev::Event| {
        let Some(ta) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlTextAreaElement>().ok()) else { return };
        if let Some(o) = overlay.get() {
            o.set_scroll_top(ta.scroll_top());
            o.set_scroll_left(ta.scroll_left());
        }
        if let Some(g) = gutter.get() {
            g.set_scroll_top(ta.scroll_top());
        }
    };

    view! {
        <header class="toolbar">
            <span class="brand">"Kappa"</span>
            <span class="mode">{if transport::in_tauri() { "desktop" } else { "browser" }}</span>
            <label>"pause if " <input id="pause-condition" class="wide" prop:value=move || pause.get()
                on:input=move |ev| set_pause.set(event_target_value(&ev)) /></label>
            <label>"plot period " <input id="plot-period" class="narrow" prop:value=move || period.get()
                on:input=move |ev| set_period.set(event_target_value(&ev)) /></label>
            <label>"seed " <input id="seed" class="narrow" placeholder="random" prop:value=move || seed.get()
                on:input=move |ev| set_seed.set(event_target_value(&ev)) /></label>
            <button id="start" on:click=start disabled=move || !project_ok.get() || sim.get() != Sim::None>"start"</button>
            <button id="pause" on:click=pause_sim disabled=move || sim.get() != Sim::Running>"pause"</button>
            <button id="continue" on:click=continue_sim disabled=move || sim.get() != Sim::Paused>"continue"</button>
            <button id="stop" on:click=stop disabled=move || sim.get() == Sim::None>"stop"</button>
            <span id="progress" class="progress">{move || match progress.get() {
                Some(p) => format!("time {:.3}  events {}{}", p.time, p.event, if p.is_running { "  (running)" } else { "" }),
                None => String::new(),
            }}</span>
        </header>
        <main>
            <section class="editor-panel" id="editor-panel">
                <div class="editor">
                    <pre class="gutter" node_ref=gutter aria-hidden="true">{move || {
                        let errs = error_lines();
                        let n = text.with(|t| t.split('\n').count());
                        (1..=n).map(|i| {
                            let err = errs.contains(&(i as i64));
                            view! { <span class:err=err>{format!("{i}\n")}</span> }
                        }).collect_view()
                    }}</pre>
                    <div class="code">
                        <pre class="highlight" node_ref=overlay aria-hidden="true">{move || {
                            text.with(|t| highlight::tokenize(t).into_iter()
                                .map(|(k, s)| view! { <span class=k.class()>{s.to_string()}</span> })
                                .collect_view())
                        }}"\n"</pre>
                        <textarea node_ref=textarea spellcheck="false" aria-label="model"
                            prop:value=move || text.get()
                            on:input=move |ev| { set_text.set(event_target_value(&ev)); parse(300); }
                            on:scroll=on_scroll></textarea>
                    </div>
                </div>
                <ul class="diagnostics" id="diagnostics">
                    {move || {
                        let l = diags.get();
                        if l.is_empty() {
                            view! { <li class="ok">{move || if project_ok.get() { "no error" } else { "" }}</li> }.into_any()
                        } else {
                            l.into_iter().map(|d| {
                                let cls = if d.severity == Severity::Error { "error" } else { "warning" };
                                let txt = describe(&d);
                                view! { <li class=cls on:click=move |_| goto(&d)>{txt}</li> }
                            }).collect_view().into_any()
                        }
                    }}
                </ul>
            </section>
            <section class="plot-panel" id="plot-panel">
                <div class="plot-options">
                    <label><input type="checkbox" prop:checked=move || log_x.get()
                        on:change=move |ev| set_log_x.set(event_target_checked(&ev)) />"Log X"</label>
                    <label><input type="checkbox" prop:checked=move || log_y.get()
                        on:change=move |ev| set_log_y.set(event_target_checked(&ev)) />"Log Y"</label>
                    {move || observables.get().into_iter().enumerate().map(|(i, name)| {
                        let color = plot::COLORS[i % plot::COLORS.len()];
                        view! {
                            <label style=format!("color: {color}")>
                                <input type="checkbox"
                                    prop:checked=move || !hidden.with(|h| h.get(i).copied().unwrap_or(false))
                                    on:change=move |ev| {
                                        let on = event_target_checked(&ev);
                                        set_hidden.update(|h| { if h.len() <= i { h.resize(i + 1, false); } h[i] = !on; });
                                    } />
                                {name}
                            </label>
                        }
                    }).collect_view()}
                </div>
                {move || {
                    let p = plot_data.get();
                    let visible: Vec<bool> = hidden.with(|h| (0..p.legend.len()).map(|i| !h.get(i).copied().unwrap_or(false)).collect());
                    let g = plot::geometry(&p, log_x.get(), log_y.get(), &visible);
                    let (l, t, r, b) = g.area;
                    view! {
                        <svg role="img" aria-label="plot" class="plot"
                            viewBox=format!("0 0 {} {}", plot::WIDTH, plot::HEIGHT)>
                            <line x1=l y1=b x2=r y2=b class="axis" />
                            <line x1=l y1=t x2=l y2=b class="axis" />
                            {g.x_ticks.into_iter().map(|k| view! {
                                <line x1=k.at y1=b x2=k.at y2=b + 5. class="axis" />
                                <text x=k.at y=b + 18. text-anchor="middle" class="tick">{k.label}</text>
                            }).collect_view()}
                            {g.y_ticks.into_iter().map(|k| view! {
                                <line x1=l - 5. y1=k.at x2=l y2=k.at class="axis" />
                                <line x1=l y1=k.at x2=r y2=k.at class="grid" />
                                <text x=l - 8. y=k.at + 4. text-anchor="end" class="tick">{k.label}</text>
                            }).collect_view()}
                            <text x=(l + r) / 2. y=b + 34. text-anchor="middle" class="tick">{g.x_label}</text>
                            {g.series.into_iter().map(|s| view! {
                                <polyline points=s.points fill="none" stroke=s.color stroke-width="1.5">
                                    <title>{s.name}</title>
                                </polyline>
                            }).collect_view()}
                        </svg>
                    }
                }}
                <p class="status" id="status">{move || status.get()}</p>
            </section>
        </main>
    }
}

#[cfg(test)]
mod tests {
    use super::offset_of;

    #[test]
    fn offsets() {
        let t = "ab\ncdé\nxyz";
        assert_eq!(offset_of(t, 1, 0), 0);
        assert_eq!(offset_of(t, 2, 1), 4);
        assert_eq!(offset_of(t, 3, 0), 7);
        // a byte column inside 'é' falls back to its start; past the end of line clamps
        assert_eq!(offset_of(t, 2, 3), 5);
        assert_eq!(offset_of(t, 2, 99), 6);
    }
}
