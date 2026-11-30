//! Right-to-left layout and truncation on libnevis's patched GPUI and cosmic-text, through
//! `shape_text`, `truncate_line` and `truncate_wrapped_line` as the editor and its boxes use
//! them, judged by `rtl_layout/oracle.rs` against UAX #9 and UAX #14 (the Parley spike's
//! cases, docs/parley-spike.md on branch `parley-spike`). Each case prints one line; see them
//! with `cargo test -p libnevis --test rtl_layout -- --nocapture`.
#[path = "rtl_layout/oracle.rs"]
mod oracle;

use gpui::{
    Font, FontFallbacks, FontFeatures, FontStyle, FontWeight, PlatformTextSystem, SharedString, TextRun, TextSystem,
    TruncateFrom, WindowTextSystem, WrappedLine, px,
};
use gpui_wgpu::CosmicTextSystem;
use oracle::{G, Laid};
use std::sync::Arc;

fn system() -> Arc<TextSystem> {
    let ts = CosmicTextSystem::new("Vazirmatn");
    ts.add_fonts(vec![
        include_bytes!("../fonts/onest.ttf").as_slice().into(),
        include_bytes!("../fonts/Vazirmatn-Regular.ttf").as_slice().into(),
        include_bytes!("../fonts/Vazirmatn-Bold.ttf").as_slice().into(),
    ])
    .unwrap();
    Arc::new(TextSystem::new(Arc::new(ts)))
}

fn font(family: &'static str, weight: FontWeight) -> Font {
    Font {
        family: family.into(),
        features: FontFeatures::default(),
        fallbacks: Some(FontFallbacks::from_fonts(vec!["Vazirmatn".into()])),
        weight,
        style: FontStyle::Normal,
    }
}

fn runs(text: &str, weight: FontWeight) -> Vec<TextRun> {
    oracle::by_script(text)
        .into_iter()
        .map(|(len, persian)| TextRun {
            len,
            font: font(if persian { "Vazirmatn" } else { "Onest" }, weight),
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        })
        .collect()
}

fn laid(line: &WrappedLine) -> Laid {
    let mut rows = vec![Vec::new()];
    let mut wraps = line.wrap_boundaries().iter().peekable();
    for (run_ix, run) in line.runs().iter().enumerate() {
        for (glyph_ix, g) in run.glyphs.iter().enumerate() {
            if wraps.next_if(|w| w.run_ix == run_ix && w.glyph_ix == glyph_ix).is_some() {
                rows.push(Vec::new());
            }
            rows.last_mut().unwrap().push(G { index: g.index, x: g.position.x.as_f32(), glyph: g.id.0 });
        }
    }
    Laid { rows }
}

fn shape(ts: &WindowTextSystem, text: &str, wrap: Option<f32>, weight: FontWeight) -> WrappedLine {
    ts.shape_text(SharedString::from(text.to_owned()), px(oracle::SIZE), &runs(text, weight), wrap.map(px), None)
        .unwrap()
        .remove(0)
}

/// Prints the case, and keeps it in `failed` when it fails.
fn report(failed: &mut Vec<String>, name: &str, detail: String, bad: Vec<String>) {
    let verdict = if bad.is_empty() { "PASS".into() } else { format!("FAIL {}", bad.join("; ")) };
    println!("{name} | {detail} | {verdict}");
    if !bad.is_empty() {
        failed.push(format!("{name} | {detail} | {verdict}"));
    }
}

/// Every case: Persian and mixed lines and paragraphs, digits, punctuation, harakat, bold, and
/// truncation from each side and clamped to two rows.
#[test]
fn right_to_left_cases_pass() {
    let system = system();
    let ts = WindowTextSystem::new(system.clone());
    let mut failed = Vec::new();
    for case in oracle::cases() {
        let line = shape(&ts, case.text, case.wrap, FontWeight::NORMAL);
        let bad = oracle::check(case.text, &laid(&line), case.wrap.is_some());
        report(&mut failed, case.name, format!("{:?}", case.wrap), bad);
    }
    for (title, width, cut) in oracle::truncations() {
        let from = match cut {
            oracle::Cut::End => TruncateFrom::End,
            oracle::Cut::Start => TruncateFrom::Start,
            oracle::Cut::Middle => TruncateFrom::Middle,
        };
        let r = runs(title, FontWeight::NORMAL);
        let mut wrapper = system.line_wrapper(font("Vazirmatn", FontWeight::NORMAL), px(oracle::SIZE));
        let (shown, shown_runs) = wrapper.truncate_line(title.into(), px(width), "…", &r, from);
        let line = ts.shape_text(shown.clone(), px(oracle::SIZE), &shown_runs, None, None).unwrap().remove(0);
        let longer = oracle::one_more(title, &shown, cut)
            .map(|s| (shape(&ts, &s, None, FontWeight::NORMAL).width().as_f32(), 1));
        let bad = oracle::check_truncated(title, cut, &shown, &laid(&line), line.width().as_f32(), oracle::Room { width, rows: 1 }, longer);
        report(&mut failed, &format!("truncate {cut:?}"), format!("{width} {shown:?}"), bad);
    }
    for width in oracle::CLAMP_WIDTHS {
        let r = runs(oracle::CLAMPED, FontWeight::NORMAL);
        let mut wrapper = system.line_wrapper(font("Vazirmatn", FontWeight::NORMAL), px(oracle::SIZE));
        let (shown, shown_runs) =
            wrapper.truncate_wrapped_line(oracle::CLAMPED.into(), px(width), 2, "…", &r, TruncateFrom::End);
        let line = ts.shape_text(shown.clone(), px(oracle::SIZE), &shown_runs, Some(px(width)), None).unwrap().remove(0);
        let longer = oracle::one_more(oracle::CLAMPED, &shown, oracle::Cut::End)
            .map(|s| (0.0, shape(&ts, &s, Some(width), FontWeight::NORMAL).wrap_boundaries().len() + 1));
        let bad = oracle::check_truncated(oracle::CLAMPED, oracle::Cut::End, &shown, &laid(&line), 0.0, oracle::Room { width, rows: 2 }, longer);
        report(&mut failed, "clamp 2 rows", format!("{width} {shown:?}"), bad);
    }
    let text = "امروز صبح زود از خانه بیرون رفتم";
    let (regular, bold) = (shape(&ts, text, None, FontWeight::NORMAL), shape(&ts, text, None, FontWeight::BOLD));
    let bad = oracle::check_bold(regular.width().as_f32(), bold.width().as_f32());
    report(&mut failed, "bold vazirmatn", String::new(), bad);
    assert!(failed.is_empty(), "{} case(s) failed:\n{}", failed.len(), failed.join("\n"));
}

/// A run of "/" with no break opportunity still wraps: each hangs at most half an em past the
/// row's edge (a lone "/" hangs so the row can break after it).
#[test]
fn a_run_of_slashes_still_wraps() {
    let ts = WindowTextSystem::new(system());
    let text = format!("a {}", "/".repeat(80));
    let line = shape(&ts, &text, Some(90.), FontWeight::NORMAL);
    let rows = laid(&line).rows;
    assert!(rows.len() > 2, "{} rows", rows.len());
    let lefts: Vec<f32> = rows.iter().map(|r| r.iter().map(|g| g.x).fold(f32::MAX, f32::min)).collect();
    for (k, left) in lefts.iter().enumerate() {
        let right = lefts.get(k + 1).copied().unwrap_or(line.width().as_f32());
        assert!(right - left <= 90. + oracle::SIZE / 2., "row {k}: {:.1} px", right - left);
    }
}

/// Persian clamped to two rows that ends in blank lines is shown whole, with no "…", as the
/// unshaped clamp shows English.
#[test]
fn a_clamp_ignores_blank_lines_at_the_end() {
    let system = system();
    for text in ["سلام\n\n\n\n", "سلام دنیا\n", "Hello\n\n\n\n"] {
        let r = runs(text, FontWeight::NORMAL);
        let mut wrapper = system.line_wrapper(font("Vazirmatn", FontWeight::NORMAL), px(oracle::SIZE));
        let (shown, _) = wrapper.truncate_wrapped_line(text.into(), px(200.), 2, "…", &r, TruncateFrom::End);
        assert_eq!(shown.as_ref(), text);
    }
}
