//! The files the old UI and the KaSim agent make of a simulation's
//! outputs: the plot exports (`Data.export_plot`, `Data.string_of_plot`)
//! and the outputs zip (the agent's `simulation_outputs_zip`).
//!
//! The agent's own functions (`kasim::agent`'s `export_plot`, `write_plot`,
//! `outputs_zip`) are private to its module; these are the same code over
//! the same public printers (`kasim::outputs`, `kasim::agent::zip`), with
//! `export_plot`'s `is_tsv` of `Data.export_plot` (the agent only uses
//! `~is_tsv:false`). Test: `outputs_zip_equals_agent` compares the zip
//! with the agent's for the same run, entry by entry.

use kasim::agent::facade::Facade;
use kasim::agent::zip::ZipOut;
use kasim::kappa_files::{check_suffix, chop_suffix_or_extension};
use kasim::outputs::{print_dot_din, print_dot_snapshot, print_html_din, write_din, write_snapshot, Colors};
use ocaml_compat::format::Formatter;
use ocaml_compat::printf::{format_e, yojson_float};

/// `Data.export_plot ~is_tsv plot` (`series` oldest first)
pub fn export_plot(legend: &[String], series: &[Vec<Option<f64>>], is_tsv: bool) -> Vec<u8> {
    let sep = if is_tsv { "\t" } else { "," };
    let mut f = Formatter::new();
    f.open_hbox();
    for (i, x) in legend.iter().enumerate() {
        if i > 0 {
            f.print_string(sep);
        }
        f.print_string(format!("\"{x}\""));
    }
    f.close_box();
    f.print_newline();
    for l in series {
        f.open_hbox();
        for (i, v) in l.iter().enumerate() {
            if i > 0 {
                f.print_string(sep);
            }
            if let Some(x) = v {
                // Pp.option ~with_space:true
                f.print_space();
                f.print_string(format_e(*x, 6, false));
            }
        }
        f.close_box();
        f.print_newline();
    }
    f.take_buffer()
}

/// `Data.write_plot` (`series` oldest first; written newest first, as the
/// agent's `plot_series`)
pub fn write_plot(legend: &[String], series: &[Vec<Option<f64>>]) -> String {
    let mut o = String::from("{\"legend\":");
    o.push_str(&kasim::agent::proto::jstr_list(legend.iter()));
    o.push_str(",\"series\":[");
    for (i, l) in series.iter().rev().enumerate() {
        if i > 0 {
            o.push(',');
        }
        o.push('[');
        for (j, v) in l.iter().enumerate() {
            if j > 0 {
                o.push(',');
            }
            match v {
                Some(x) => o.push_str(&yojson_float(*x)),
                None => o.push_str("null"),
            }
        }
        o.push(']');
    }
    o.push_str("]}");
    o
}

/// `simulation_outputs_zip`'s projection: `simulation_outputs/` with
/// `inputs.ka`, `log.txt`, `data.csv`, the `$PRINT` files, the flux maps
/// and the snapshots
pub fn outputs_zip(f: &Facade, colors: &mut Colors) -> Result<Vec<u8>, String> {
    let dir = "simulation_outputs";
    let mut z = ZipOut::default();
    let name = |n: &str| ocaml_compat::ostr::to_bytes(&format!("{dir}/{n}")).into_owned();
    z.add_entry(&f.inputs, &name("inputs.ka"))?;
    z.add_entry(&f.sink.log.bytes, &name("log.txt"))?;
    z.add_entry(&export_plot(&f.sink.legend, &f.sink.series, false), &name("data.csv"))?;
    for (n, lines) in &f.sink.files {
        let text = lines.join("\n");
        z.add_entry(&ocaml_compat::ostr::to_bytes(&text), &name(n))?;
    }
    for (n, d) in f.sink.dins.iter().rev() {
        let body = if check_suffix(n, ".html") {
            let mut fm = Formatter::new();
            print_html_din(&mut fm, &d.rules, &d.data, d.end);
            fm.print_newline();
            fm.take_buffer()
        } else if check_suffix(n, ".json") {
            ocaml_compat::ostr::into_bytes(write_din(&d.rules, &d.data, d.end))
        } else {
            let mut fm = Formatter::new();
            print_dot_din(&mut fm, None, &d.rules, &d.data);
            fm.print_newline();
            fm.take_buffer()
        };
        z.add_entry(&body, &name(n))?;
    }
    for (n, s) in &f.sink.snapshots {
        if check_suffix(n, ".dot") {
            let mut fm = Formatter::new();
            print_dot_snapshot(&mut fm, colors, None, s);
            fm.print_newline();
            z.add_entry(&fm.take_buffer(), &name(n))?;
        } else if check_suffix(n, ".json") {
            z.add_entry(&ocaml_compat::ostr::to_bytes(&write_snapshot(s)), &name(n))?;
        } else {
            let n2 = chop_suffix_or_extension(n, ".ka");
            let mut fm = Formatter::new();
            kappa_sim::data::print_snapshot(&mut fm, None, s);
            fm.print_newline();
            z.add_entry(&fm.take_buffer(), &name(&n2))?;
        }
    }
    z.close_out()
}
