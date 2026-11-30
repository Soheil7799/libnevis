//! Right-to-left cases and an engine-neutral checker, from the Parley spike (docs/parley-spike.md
//! on branch `parley-spike`, where it also judged xgpui). An adapter lays the cases out and
//! hands over plain glyph data; this file judges it against the Unicode Bidirectional Algorithm
//! (unicode-bidi) and line-break opportunities (unicode-linebreak). Used by `tests/rtl_layout.rs`.
#![allow(dead_code)]

use std::collections::HashMap;
use unicode_bidi::BidiInfo;

/// One glyph as drawn: its cluster's start byte, its left x, its glyph id (0 = missing).
#[derive(Clone, Copy, Debug)]
pub struct G {
    pub index: usize,
    pub x: f32,
    pub glyph: u32,
}

/// A laid-out paragraph: its rows top to bottom, each row's glyphs in any order.
pub struct Laid {
    pub rows: Vec<Vec<G>>,
}

pub struct Case {
    pub name: &'static str,
    pub text: &'static str,
    /// Wrap width in px, or one unwrapped line.
    pub wrap: Option<f32>,
}

pub const SIZE: f32 = 14.67;

const PERSIAN: &str = "امروز صبح زود از خانه بیرون رفتم و در کوچه‌های قدیمی شهر قدم زدم تا به بازار \
رسیدم و نان تازه خریدم.";
const LINK: &str = "برای جزئیات به https://example.com/docs?id=42 بروید و فایل README.md را بخوانید.";
const MIXED: &str = "در سال ۱۴۰۳ نسخه 2.5 از Nevis را با فونت Vazirmatn نوشتم، و بعد page 42 of \
the manual را خواندم.";
const PUNCT: &str = "آیا فردا به جلسه می‌آیی؟ اگر نه، لطفاً خبر بده، چون باید برنامه را عوض کنیم؛ ممنون.";
const HARAKAT: &str = "مُحَمَّد و عَلِیّ به مَدرِسه رَفتَند و کِتابِ تازه‌ای خَریدَند.";

pub fn cases() -> Vec<Case> {
    let mut out = vec![
        Case { name: "persian word", text: "سلام", wrap: None },
        Case { name: "persian sentence ؟", text: "آیا امروز می‌آیی؟", wrap: None },
        Case { name: "persian ، ؟", text: "سلام، خوبی؟", wrap: None },
        Case { name: "persian digits open", text: "۲۸۶ سلام", wrap: None },
        Case { name: "latin digits open", text: "286. سلام", wrap: None },
        Case { name: "arabic-indic digits", text: "٣٤٥ مرحبا بالعالم", wrap: None },
        Case { name: "digits mid", text: "در سال ۱۴۰۳ و 2024 قیمت ۱۲٫۵ درصد بالا رفت", wrap: None },
        Case { name: "version + phone", text: "نسخه 2.5.1 منتشر شد، تلفن: 021-1234-5678", wrap: None },
        Case { name: "persian + english run", text: "فایل README.md را باز کن", wrap: None },
        Case { name: "english opens (LTR para)", text: "Fix: بررسی مستندات و رفع اشکال", wrap: None },
        Case { name: "brackets", text: "این (یک پرانتز) و [کروشه] است.", wrap: None },
        Case { name: "harakat", text: HARAKAT, wrap: None },
    ];
    for (name, text) in [
        ("persian para", PERSIAN),
        ("link para", LINK),
        ("mixed para", MIXED),
        ("punct para", PUNCT),
        ("english link para", "See https://example.com/docs?id=42 for the details, then (a/b) and what?!"),
    ] {
        out.push(Case { name, text, wrap: None });
        for w in [90., 150., 333.] {
            out.push(Case { name, text, wrap: Some(w) });
        }
    }
    out
}

/// Titles truncated in a box of a width (sidebar titles), from each side.
pub fn truncations() -> Vec<(&'static str, f32, Cut)> {
    let mut out = Vec::new();
    for from in [Cut::End, Cut::Start, Cut::Middle] {
        for t in ["بررسی مستندات و رفع اشکال‌های پروژه", "نسخه ۲.۵ از برنامه، با 42 تغییر؟"] {
            for w in [60., 100., 140., 180.] {
                out.push((t, w, from));
            }
        }
    }
    out
}

/// A paragraph clamped to two rows with an ellipsis (a chat or note preview), at these widths.
pub const CLAMPED: &str = "امروز صبح زود از خانه بیرون رفتم و در کوچه‌های قدیمی شهر قدم زدم تا به بازار رسیدم و نان تازه خریدم.";
pub const CLAMP_WIDTHS: [f32; 3] = [120., 180., 260.];

/// libnevis's `fonts::by_script`, copied: (byte length, Persian?) pieces, set in Vazirmatn and
/// Onest. Both engines get the same runs.
pub fn by_script(text: &str) -> Vec<(usize, bool)> {
    let arabic = |c: char| {
        matches!(c as u32, 0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF)
    };
    let mut out = Vec::new();
    let (mut start, mut current) = (0, None::<bool>);
    for (i, c) in text.char_indices().filter(|(_, c)| c.is_alphabetic()) {
        let rtl = arabic(c);
        match current {
            Some(r) if r != rtl => {
                out.push((i - start, r));
                start = i;
                current = Some(rtl);
            }
            None => current = Some(rtl),
            _ => {}
        }
    }
    if start < text.len() {
        out.push((text.len() - start, current == Some(true)));
    }
    out
}

fn invisible(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{200C}' | '\u{200D}' | '\u{200E}' | '\u{200F}')
}

fn char_at(text: &str, i: usize) -> Option<char> {
    text.get(i..).and_then(|t| t.chars().next())
}

/// Everything wrong with `laid` as a layout of `text`; empty when it passes.
pub fn check(text: &str, laid: &Laid, wrapped: bool) -> Vec<String> {
    let mut bad = Vec::new();
    let all: Vec<G> = laid.rows.iter().flatten().copied().collect();

    // 1. Drawn: no missing glyph, and every visible character belongs to a drawn cluster.
    let tofu = all.iter().filter(|g| g.glyph == 0).count();
    if tofu > 0 {
        bad.push(format!("{tofu} missing glyph(s)"));
    }
    let mut starts: Vec<usize> = all.iter().map(|g| g.index).collect();
    starts.sort();
    starts.dedup();
    let undrawn: String = text
        .char_indices()
        .filter(|&(i, c)| !invisible(c) && starts.binary_search(&i).is_err())
        .filter(|&(i, _)| {
            // Inside a cluster that starts earlier (a ligature, a mark): drawn.
            let p = starts.partition_point(|&s| s <= i);
            p == 0 || text[starts[p - 1]..i].chars().any(invisible)
        })
        .map(|(_, c)| c)
        .collect();
    if !undrawn.is_empty() {
        bad.push(format!("not drawn: {undrawn:?}"));
    }

    // 2. Rows in reading order: each row's text comes after the previous row's.
    let lows: Vec<(usize, usize)> = laid
        .rows
        .iter()
        .filter(|r| !r.is_empty())
        .map(|r| (r.iter().map(|g| g.index).min().unwrap(), r.iter().map(|g| g.index).max().unwrap()))
        .collect();
    let ordered = lows.windows(2).all(|w| w[0].1 < w[1].0);
    if !ordered {
        bad.push(format!("rows out of reading order: {lows:?}"));
    }

    // 3. Rows break only where a line may break (no word cut in two).
    if wrapped && ordered {
        let opportunities: Vec<usize> = unicode_linebreak::linebreaks(text).map(|(i, _)| i).collect();
        for row in laid.rows.iter().skip(1) {
            let Some(start) = row.iter().filter(|g| char_at(text, g.index).is_some_and(|c| !invisible(c))).map(|g| g.index).min() else {
                continue;
            };
            if opportunities.binary_search(&start).is_err() {
                let from = text[..start].char_indices().rev().nth(6).map_or(0, |(i, _)| i);
                let to = text[start..].char_indices().nth(6).map_or(text.len(), |(i, _)| start + i);
                bad.push(format!("row cut mid-word: {:?}|{:?}", &text[from..start], &text[start..to]));
            }
        }
    }

    // 4. Visual order per row against UAX #9 (rule L2 on the row's range).
    if ordered {
        let bidi = BidiInfo::new(text, None);
        let para = &bidi.paragraphs[0];
        let bounds: Vec<usize> = lows.iter().map(|l| l.0).skip(1).chain([text.len()]).collect();
        let mut lo = 0;
        for (row, &hi) in laid.rows.iter().filter(|r| !r.is_empty()).zip(&bounds) {
            let (levels, runs) = bidi.visual_runs(para, lo..hi);
            let mut rank = HashMap::new();
            for run in runs {
                let mut chars: Vec<usize> = text[run.clone()].char_indices().map(|(i, _)| run.start + i).collect();
                if levels[run.start].is_rtl() {
                    chars.reverse();
                }
                for i in chars {
                    let n = rank.len();
                    rank.insert(i, n);
                }
            }
            let mut glyphs: Vec<&G> = row
                .iter()
                .filter(|g| char_at(text, g.index).is_some_and(|c| !invisible(c)))
                .collect();
            glyphs.sort_by(|a, b| a.x.total_cmp(&b.x));
            let seq: Vec<(usize, usize)> = glyphs.iter().filter_map(|g| rank.get(&g.index).map(|&r| (r, g.index))).collect();
            if let Some(w) = seq.windows(2).find(|w| w[0].0 > w[1].0) {
                let show = |i: usize| text[i..].chars().take(4).collect::<String>();
                bad.push(format!(
                    "row {}..{} out of visual order: {:?} drawn left of {:?}",
                    lo,
                    hi,
                    show(w[0].1),
                    show(w[1].1)
                ));
            }
            lo = hi;
        }
    }
    bad
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cut {
    End,
    Start,
    Middle,
}

/// Dropped before an ellipsis: a space, ASCII punctuation, "،", "؛" or "؟".
fn droppable(c: char) -> bool {
    c.is_whitespace() || c.is_ascii_punctuation() || matches!(c, '،' | '؛' | '؟')
}

/// The title kept one character longer than `shown` on its cut side, to check the cut is tight
/// (a middle cut: one more on each side, whichever side its split would give the next one);
/// `None` when nothing was cut.
pub fn one_more(title: &str, shown: &str, from: Cut) -> Option<String> {
    match from {
        Cut::Middle => {
            let at = shown.find('…')?;
            let (front, back) = (&shown[..at], &shown[at + '…'.len_utf8()..]);
            let rest = title.get(front.len()..)?;
            let front_end = front.len() + rest.char_indices().find(|&(_, c)| !droppable(c)).map(|(i, c)| i + c.len_utf8())?;
            let before = title.get(..title.len().checked_sub(back.len())?)?;
            let back_start = before.char_indices().rev().find(|&(_, c)| !droppable(c)).map(|(i, _)| i)?;
            (front_end < back_start).then(|| format!("{}…{}", &title[..front_end], &title[back_start..]))
        }
        // Spaces and punctuation at the cut are dropped by design: add up to the next letter.
        Cut::End => {
            let kept = shown.strip_suffix('…')?;
            let rest = title.get(kept.len()..)?;
            let n = rest.char_indices().find(|&(_, c)| !droppable(c)).map(|(i, c)| i + c.len_utf8())?;
            Some(format!("{kept}{}…", &rest[..n]))
        }
        Cut::Start => {
            let kept = shown.strip_prefix('…')?;
            let at = title.len().checked_sub(kept.len())?;
            let rest = title.get(..at)?;
            let n = rest.char_indices().rev().find(|&(_, c)| !droppable(c)).map(|(i, _)| i)?;
            Some(format!("…{}{kept}", &rest[n..]))
        }
    }
}

/// The box a truncated title must fit: its width and the rows it may take.
#[derive(Clone, Copy)]
pub struct Room {
    pub width: f32,
    pub rows: usize,
}

/// Truncation: `shown` (the truncated string) laid out as `laid`, `width` its widest row (0
/// when wrapped: the rows then bound it), `longer` how the cut one character later lays out
/// (its widest row and its row count; see `one_more`).
pub fn check_truncated(
    title: &str,
    from: Cut,
    shown: &str,
    laid: &Laid,
    width: f32,
    room: Room,
    longer: Option<(f32, usize)>,
) -> Vec<String> {
    let Room { width: box_width, rows: rows_allowed } = room;
    let mut bad = check(shown, laid, rows_allowed > 1);
    if shown == title {
        return bad;
    }
    let Some(at) = shown.find('…') else {
        if !shown.is_empty() {
            bad.push(format!("no ellipsis: {shown:?}"));
        }
        return bad;
    };
    let (front, back) = (&shown[..at], &shown[at + '…'.len_utf8()..]);
    if !title.starts_with(front) || !title.ends_with(back) {
        bad.push(format!("kept parts are not the title's: {front:?} … {back:?}"));
    }
    if front.ends_with(droppable) && from != Cut::Start {
        bad.push(format!("space or punctuation left before …: {shown:?}"));
    }
    if back.starts_with(char::is_whitespace) && from == Cut::Middle {
        bad.push(format!("space left after …: {shown:?}"));
    }
    if width > box_width + 0.5 {
        bad.push(format!("overflows: {width:.1} > {box_width}"));
    }
    let rows = laid.rows.iter().filter(|r| !r.is_empty()).count();
    if rows > rows_allowed {
        bad.push(format!("{rows} rows, {rows_allowed} allowed"));
    }
    if let Some((w, r)) = longer
        && w <= box_width + 0.5
        && r <= rows_allowed
    {
        bad.push(format!("cut too early: one more character fits ({w:.1} <= {box_width})"));
    }
    // The ellipsis sits at the cut's side of its row: logical end/start in the paragraph's direction.
    if from != Cut::Middle {
        let row = laid.rows.iter().find(|r| r.iter().any(|g| g.index == at));
        let mut glyphs: Vec<G> = row.map(|r| r.to_vec()).unwrap_or_default();
        glyphs.sort_by(|a, b| a.x.total_cmp(&b.x));
        let rtl = BidiInfo::new(shown, None).paragraphs[0].level.is_rtl();
        let pos = glyphs.iter().position(|g| g.index == at);
        let left = rtl == (from == Cut::End);
        let want = if left { Some(0) } else { glyphs.len().checked_sub(1) };
        if pos != want {
            bad.push(format!("ellipsis at glyph {pos:?} of its row's {}, want {want:?}", glyphs.len()));
        }
    }
    bad
}

/// Bold Vazirmatn draws bold: wider than regular (the same face would give the same width).
pub fn check_bold(regular: f32, bold: f32) -> Vec<String> {
    if bold > regular + 0.5 {
        vec![]
    } else {
        vec![format!("bold {bold:.1} not wider than regular {regular:.1}")]
    }
}
