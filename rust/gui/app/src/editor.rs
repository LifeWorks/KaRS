//! The Kappa editor: a code `TextEdit` whose layouter colours the
//! tokenizer's spans (`highlight.rs`) and underlines the ranges of the
//! project's diagnostics (red: errors, orange: warnings), with line
//! numbers; and the conversions between the engine's `Loc` ranges (line
//! from 1, byte column from 0) and the editor's offsets.

use crate::highlight::{tokenize, Tok};
use egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use egui::{Color32, FontId, Id, Stroke};
use kappa_gui_api::{Diagnostic, Range, Severity};

/// The id of the editor's `TextEdit` (its cursor state is set to jump to
/// a diagnostic)
pub fn editor_id() -> Id {
    Id::unique("kappa-editor")
}

pub const ERROR_COLOR: Color32 = Color32::from_rgb(0xe0, 0x30, 0x30);
pub const WARNING_COLOR: Color32 = Color32::from_rgb(0xe0, 0x90, 0x10);

pub fn severity_color(s: Severity) -> Color32 {
    match s {
        Severity::Error => ERROR_COLOR,
        Severity::Warning => WARNING_COLOR,
    }
}

/// The byte offset of line `line` (from 1), byte column `chr` (from 0)
/// of `text`, clamped to the line and to a character boundary
pub fn byte_offset(text: &str, line: i64, chr: i64) -> usize {
    let mut off = 0usize;
    for (i, l) in text.split('\n').enumerate() {
        if i as i64 + 1 == line {
            let c = (chr.max(0) as usize).min(l.len());
            let c = (0..=c).rev().find(|c| l.is_char_boundary(*c)).unwrap_or(0);
            return off + c;
        }
        off += l.len() + 1;
    }
    text.len()
}

/// The character offset (what egui's cursors count) of byte offset `b`
pub fn char_offset(text: &str, b: usize) -> usize {
    let b = b.min(text.len());
    let b = (0..=b).rev().find(|b| text.is_char_boundary(*b)).unwrap_or(0);
    text[..b].chars().count()
}

/// A diagnostic's range in `text` as bytes, never empty when `text` is
/// not (an empty range, e.g. "unexpected end of file", marks the
/// character next to it)
pub fn byte_range(text: &str, r: &Range) -> (usize, usize) {
    let a = byte_offset(text, r.from_line, r.from_chr);
    let b = byte_offset(text, r.to_line, r.to_chr).max(a);
    if b > a {
        return (a, b);
    }
    match text[a..].chars().next() {
        Some(c) => (a, a + c.len_utf8()),
        None => match text[..a].chars().next_back() {
            Some(c) => (a - c.len_utf8(), a),
            None => (a, a),
        },
    }
}

/// The marks of the diagnostics of `file` that have a range (bytes)
pub fn marks(text: &str, file: &str, diagnostics: &[Diagnostic]) -> Vec<(usize, usize, Severity)> {
    diagnostics
        .iter()
        .filter_map(|d| {
            let r = d.range.as_ref()?;
            (r.file == file).then(|| {
                let (a, b) = byte_range(text, r);
                (a, b, d.severity)
            })
        })
        .collect()
}

/// The highlighted, underlined layout of `text` (no wrapping)
pub fn layout_job(text: &str, marks: &[(usize, usize, Severity)], dark: bool, font: FontId, text_color: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    let mut at = 0usize;
    for (tok, s) in tokenize(text) {
        let (start, end) = (at, at + s.len());
        at = end;
        // split the span at the marks' ends inside it
        let mut cuts: Vec<usize> = marks
            .iter()
            .flat_map(|m| [m.0, m.1])
            .filter(|c| *c > start && *c < end && text.is_char_boundary(*c))
            .collect();
        cuts.push(end);
        cuts.sort_unstable();
        cuts.dedup();
        let mut from = start;
        for to in cuts {
            let mark = marks
                .iter()
                .filter(|m| m.0 <= from && to <= m.1)
                // an error wins over a warning
                .map(|m| m.2)
                .min_by_key(|s| match s {
                    Severity::Error => 0,
                    Severity::Warning => 1,
                });
            let format = TextFormat {
                font_id: font.clone(),
                color: tok.color(dark).unwrap_or(text_color),
                underline: match mark {
                    Some(s) => Stroke::new(2.0, severity_color(s)),
                    None => Stroke::NONE,
                },
                italics: tok == Tok::Comment,
                ..TextFormat::default()
            };
            job.append(&text[from..to], 0.0, format);
            from = to;
        }
    }
    job
}

/// What the editor did this frame
pub struct EditorOutput {
    pub changed: bool,
    /// the selection (characters), if the editor has a cursor
    pub selection: Option<(usize, usize)>,
}

/// The editor: line numbers and the text. `jump`: a range (characters) to
/// select and scroll to, taken by this call. `label`: the id of the
/// widget that names it (accessibility).
pub fn editor_ui(
    ui: &mut egui::Ui,
    text: &mut String,
    file: &str,
    diagnostics: &[Diagnostic],
    jump: &mut Option<(usize, usize)>,
    label: Id,
) -> EditorOutput {
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let dark = ui.visuals().dark_mode;
    let text_color = ui.visuals().text_color();
    let id = editor_id();
    let jump_now = jump.take();
    if let Some((a, b)) = jump_now {
        let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
        state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(a), CCursor::new(b))));
        state.store(ui.ctx(), id);
        ui.ctx().memory_mut(|m| m.request_focus(id));
    }
    let mut out = EditorOutput { changed: false, selection: None };
    egui::ScrollArea::both().id_salt("editor-scroll").auto_shrink([false, false]).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            let lines = text.split('\n').count().max(1);
            let numbers: String = (1..=lines).map(|i| format!("{i:>4}\n")).collect();
            ui.add(
                egui::Label::new(egui::RichText::new(numbers.trim_end()).font(font.clone()).color(ui.visuals().weak_text_color()))
                    .selectable(false),
            );
            let m = marks(text, file, diagnostics);
            let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, _wrap: f32| {
                let job = layout_job(buf.as_str(), &m, dark, font.clone(), text_color);
                ui.ctx().fonts_mut(|f| f.layout_job(job))
            };
            let o = egui::TextEdit::multiline(text)
                .id(id)
                .code_editor()
                .desired_width(f32::INFINITY)
                .desired_rows(24)
                .layouter(&mut layouter)
                .show(ui);
            let response = o.response.response.clone().labelled_by(label);
            out.changed = response.changed();
            out.selection = o.cursor_range.map(|r| {
                let [a, b] = r.sorted_cursors();
                (a.index.0, b.index.0)
            });
            if let Some((a, _)) = jump_now {
                let rect = o.galley.pos_from_cursor(CCursor::new(a)).translate(o.galley_pos.to_vec2());
                ui.scroll_to_rect(rect.expand(8.0), Some(egui::Align::Center));
            }
        });
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets() {
        let t = "ab\ncdé f\n\nx";
        assert_eq!(byte_offset(t, 1, 0), 0);
        assert_eq!(byte_offset(t, 2, 1), 4);
        // é is 2 bytes: column 5 is the f
        assert_eq!(byte_offset(t, 2, 5), 8);
        // inside é: the start of é
        assert_eq!(byte_offset(t, 2, 3), 5);
        assert_eq!(char_offset(t, 8), 7);
        assert_eq!(char_offset(t, 6), 5);
        assert_eq!(byte_offset(t, 2, 99), 9);
        assert_eq!(byte_offset(t, 4, 0), 11);
        assert_eq!(byte_offset(t, 9, 0), t.len());
    }

    #[test]
    fn ranges_and_marks() {
        let t = "%agent: A(x{u p)\n%init: 10 A()\n";
        let r = |fl, fc, tl, tc| Range { file: "m.ka".into(), from_line: fl, from_chr: fc, to_line: tl, to_chr: tc };
        assert_eq!(byte_range(t, &r(1, 8, 1, 9)), (8, 9));
        // empty: the next character, or the previous one at the end
        assert_eq!(byte_range(t, &r(1, 8, 1, 8)), (8, 9));
        assert_eq!(byte_range(t, &r(3, 0, 3, 0)), (t.len() - 1, t.len()));
        let d = |s, file: &str| Diagnostic { severity: s, text: "x".into(), range: Some(Range { file: file.into(), ..r(2, 0, 2, 5) }) };
        let m = marks(t, "m.ka", &[d(Severity::Error, "m.ka"), d(Severity::Warning, "other.ka")]);
        assert_eq!(m, vec![(17, 22, Severity::Error)]);
    }

    #[test]
    fn layout_covers_text_and_underlines() {
        let t = "%agent: A(x)\n%init: 10 B()\n";
        let m = vec![(23, 26, Severity::Error)];
        let job = layout_job(t, &m, true, FontId::monospace(12.0), Color32::WHITE);
        assert_eq!(job.text, t);
        let under: String = job
            .sections
            .iter()
            .filter(|s| s.format.underline != Stroke::NONE)
            .map(|s| &job.text[s.byte_range.start.0..s.byte_range.end.0])
            .collect();
        assert_eq!(under, "B()");
    }
}
