//! The input in a headless GPUI window (no display server), with the default keys bound:
//! Enter and Shift+Enter, keeping or clearing on submit, growing then scrolling, the edge
//! events, a pasted picture, the placeholder, undo, the IME's composition, a Persian line's
//! caret and a long line scrolled sideways to its caret.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AppContext, AsyncApp, Bounds, ClipboardItem, Context, Entity, EntityInputHandler, Image, ImageFormat, IntoElement,
    Keystroke, Modifiers, MouseButton, MouseDownEvent, PlatformInput, Render, ScrollDelta, ScrollEvent, Window,
    WindowBounds, WindowHandle, WindowOptions, div, point, prelude::*, px, size,
};

use super::{Input, InputEvent};

/// The window's root: the input, 300 px wide, every event it sent, and the clipboard commands
/// that reached it (the headless platform has no clipboard to show their effect).
struct Host {
    input: Entity<Input>,
    events: Rc<RefCell<Vec<InputEvent>>>,
    clipboard: Rc<RefCell<Vec<&'static str>>>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (copied, pasted) = (self.clipboard.clone(), self.clipboard.clone());
        div()
            .w(px(300.))
            .capture_action(move |_: &super::InputCopy, _, _| copied.borrow_mut().push("copy"))
            .capture_action(move |_: &super::InputPaste, _, _| pasted.borrow_mut().push("paste"))
            .child(self.input.clone())
    }
}

/// Opens `build`'s input focused in a headless window, drawn once, and runs `test` on it.
fn with_input(
    build: impl FnOnce(Input) -> Input + 'static,
    test: impl AsyncFnOnce(WindowHandle<Host>, &mut AsyncApp) + 'static,
) {
    let open = move |cx: &mut gpui::App| {
        crate::bind_default_keys(cx, "Editor").unwrap();
        let bounds = Bounds { origin: point(px(0.), px(0.)), size: size(px(400.), px(400.)) };
        let options = WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() };
        cx.open_window(options, |window, cx| {
            let input = cx.new(|cx| build(Input::new(cx)));
            let events: Rc<RefCell<Vec<InputEvent>>> = Rc::default();
            let heard = events.clone();
            cx.subscribe(&input, move |_, e: &InputEvent, _| heard.borrow_mut().push(e.clone())).detach();
            input.update(cx, |i, cx| i.focus(window, cx));
            cx.new(|_| Host { input, events, clipboard: Rc::default() })
        })
        .unwrap()
    };
    crate::headless(open, async |window, cx| {
        draw(window, cx);
        test(window, cx).await;
    });
}

fn draw(window: WindowHandle<Host>, cx: &mut AsyncApp) {
    cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx)).unwrap();
}

fn keys(window: WindowHandle<Host>, strokes: &'static str, cx: &mut AsyncApp) {
    cx.update_window(window.into(), |_, window, cx| {
        for stroke in strokes.split_whitespace() {
            window.dispatch_keystroke(Keystroke::parse(stroke).unwrap(), cx);
        }
    })
    .unwrap();
}

/// Types `text` as the platform's input does, one character at a time.
fn type_in(window: WindowHandle<Host>, text: &str, cx: &mut AsyncApp) {
    window
        .update(cx, |host, window, cx| {
            host.input.update(cx, |i, cx| {
                for c in text.chars() {
                    i.replace_text_in_range(None, &c.to_string(), window, cx);
                }
            })
        })
        .unwrap();
}

fn read<R>(window: WindowHandle<Host>, cx: &mut AsyncApp, f: impl FnOnce(&Input) -> R) -> R {
    window.read_with(cx, |host, cx| f(host.input.read(cx))).unwrap()
}

fn update<R>(window: WindowHandle<Host>, cx: &mut AsyncApp, f: impl FnOnce(&mut Input, &mut Context<Input>) -> R) -> R {
    window.update(cx, |host, _, cx| host.input.update(cx, f)).unwrap()
}

/// The events sent so far, taken.
fn events(window: WindowHandle<Host>, cx: &mut AsyncApp) -> Vec<InputEvent> {
    window.read_with(cx, |host, _| host.events.take()).unwrap()
}

fn submits(events: &[InputEvent]) -> Vec<String> {
    events.iter().filter_map(|e| if let InputEvent::Submit(t) = e { Some(t.clone()) } else { None }).collect()
}

fn line_height(window: WindowHandle<Host>, cx: &mut AsyncApp) -> gpui::Pixels {
    cx.update_window(window.into(), |_, window, _| window.line_height()).unwrap()
}

#[test]
fn enter_submits_and_clears_shift_enter_adds_a_line() {
    with_input(|i| i.auto_grow(1, 8).submit_on_enter(true).keep_on_submit(false), async |window, cx| {
        type_in(window, "hi", cx);
        keys(window, "shift-enter", cx);
        type_in(window, "yo", cx);
        assert_eq!(read(window, cx, |i| i.text().to_owned()), "hi\nyo");
        events(window, cx);
        keys(window, "enter", cx);
        let sent = events(window, cx);
        assert_eq!(submits(&sent), ["hi\nyo"]);
        assert!(sent.contains(&InputEvent::Changed), "emptied: {sent:?}");
        assert_eq!(read(window, cx, |i| (i.text().to_owned(), i.selection())), (String::new(), 0..0));
        // A blank text is not sent.
        type_in(window, "  ", cx);
        keys(window, "enter", cx);
        assert!(submits(&events(window, cx)).is_empty());
        assert_eq!(read(window, cx, |i| i.text().to_owned()), "  ");
    });
}

#[test]
fn a_field_keeps_its_text_and_hands_shift_enter_on() {
    with_input(|i| i, async |window, cx| {
        type_in(window, "query", cx);
        keys(window, "enter enter", cx);
        assert_eq!(submits(&events(window, cx)), ["query", "query"]);
        keys(window, "shift-enter", cx);
        assert_eq!(read(window, cx, |i| i.text().to_owned()), "query", "one line: no line break");
        // A line break pasted into one line is a space.
        update(window, cx, |i, cx| i.replace_range(5..5, "\r\nmore", cx));
        assert_eq!(read(window, cx, |i| i.text().to_owned()), "query more");
    });
}

#[test]
fn a_multi_line_input_without_submit_on_enter_takes_enter_as_a_line() {
    with_input(|i| i.multi_line(true), async |window, cx| {
        type_in(window, "a", cx);
        keys(window, "enter", cx);
        type_in(window, "b", cx);
        assert_eq!(read(window, cx, |i| i.text().to_owned()), "a\nb");
        assert!(submits(&events(window, cx)).is_empty());
    });
}

#[test]
fn it_grows_to_its_rows_then_scrolls_to_the_caret() {
    with_input(|i| i.auto_grow(1, 3), async |window, cx| {
        let lh = line_height(window, cx);
        let height = |cx: &mut AsyncApp| read(window, cx, |i| i.scroll.0.borrow().viewport.size.height);
        assert_eq!(height(cx), lh, "empty: one row");
        update(window, cx, |i, cx| i.set_text("one\ntwo", cx));
        draw(window, cx);
        assert_eq!(height(cx), lh * 2.);
        let ten = (1..=10).map(|n| n.to_string()).collect::<Vec<_>>().join("\n");
        update(window, cx, |i, cx| i.set_text(&ten, cx));
        draw(window, cx);
        assert_eq!(height(cx), lh * 3., "at most three rows");
        let (scrolled, extent) = read(window, cx, |i| {
            let s = i.scroll.0.borrow();
            (s.scrolled, s.extent)
        });
        assert_eq!(extent, lh * 7.);
        assert_eq!(scrolled, extent, "the caret at the end is in view");
        // The wheel scrolls it back up, and the caret stays where it is.
        let viewport = read(window, cx, |i| i.scroll.0.borrow().viewport);
        let wheel = ScrollEvent {
            position: viewport.center(),
            delta: ScrollDelta::Pixels(point(px(0.), lh * 2.)),
            modifiers: Modifiers::none(),
            touch_phase: Default::default(),
            source: Default::default(),
        };
        cx.update_window(window.into(), |_, window, cx| {
            window.dispatch_event(PlatformInput::Scroll(wheel), cx);
        })
        .unwrap();
        draw(window, cx);
        assert_eq!(read(window, cx, |i| i.scroll.0.borrow().scrolled), lh * 5.);
        assert_eq!(read(window, cx, |i| i.cursor()), ten.len());
    });
}

#[test]
fn up_on_the_first_row_and_down_on_the_last_go_to_the_owner() {
    with_input(|i| i.auto_grow(1, 8), async |window, cx| {
        update(window, cx, |i, cx| {
            i.set_text("one\ntwo", cx);
            i.select(1..1, cx);
        });
        draw(window, cx);
        events(window, cx);
        keys(window, "up", cx);
        assert_eq!(events(window, cx), [InputEvent::UpAtTop]);
        assert_eq!(read(window, cx, |i| i.cursor()), 1, "the caret stays");
        keys(window, "down", cx);
        assert!(events(window, cx).is_empty());
        assert_eq!(read(window, cx, |i| i.cursor()), 5, "down a row, in its column");
        draw(window, cx);
        keys(window, "down", cx);
        assert_eq!(events(window, cx), [InputEvent::DownAtBottom]);
    });
}

#[test]
fn a_pasted_picture_goes_to_the_owner_and_text_is_pasted() {
    with_input(|i| i, async |window, cx| {
        let picture = Image::from_bytes(ImageFormat::Png, vec![0x89, b'P', b'N', b'G']);
        let took = update(window, cx, |i, cx| i.paste_item(Some(&ClipboardItem::new_image(&picture)), cx));
        assert!(took);
        assert_eq!(read(window, cx, |i| i.text().to_owned()), "");
        assert_eq!(events(window, cx), [InputEvent::PastePictures(vec![picture])]);
        let took = update(window, cx, |i, cx| i.paste_item(Some(&ClipboardItem::new_string("سلام".into())), cx));
        assert!(took);
        assert_eq!(read(window, cx, |i| i.text().to_owned()), "سلام");
        assert!(!update(window, cx, |i, cx| i.paste_item(None, cx)), "nothing to paste: handed on");
    });
}

#[test]
fn the_placeholder_shows_but_clicks_land_in_the_text() {
    with_input(|i| i.placeholder("Write a message, a long one that wraps onto two rows").auto_grow(1, 4), async |window, cx| {
        let lh = line_height(window, cx);
        let viewport = read(window, cx, |i| i.scroll.0.borrow().viewport);
        assert_eq!(viewport.size.height, lh * 2., "as tall as the placeholder");
        let (laid, rows) = read(window, cx, |i| {
            let laid = i.laid.as_ref().unwrap();
            (laid.len, laid.lines.row_count())
        });
        assert_eq!((laid, rows), (0, 1), "laid out as the empty text it is");
        let down = MouseDownEvent {
            button: MouseButton::Left,
            position: viewport.center(),
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        };
        cx.update_window(window.into(), |_, window, cx| {
            window.dispatch_event(PlatformInput::MouseDown(down), cx);
        })
        .unwrap();
        assert_eq!(read(window, cx, |i| i.cursor()), 0);
        keys(window, "down", cx);
        assert_eq!(events(window, cx), [InputEvent::DownAtBottom]);
    });
}

#[test]
fn undo_takes_back_a_word_at_a_time_and_redo_brings_it_back() {
    with_input(|i| i, async |window, cx| {
        type_in(window, "hello world", cx);
        keys(window, "ctrl-z", cx);
        assert_eq!(read(window, cx, |i| i.text().to_owned()), "hello ");
        keys(window, "ctrl-z", cx);
        assert_eq!(read(window, cx, |i| i.text().to_owned()), "");
        keys(window, "ctrl-shift-z ctrl-y", cx);
        assert_eq!(read(window, cx, |i| (i.text().to_owned(), i.cursor())), ("hello world".to_owned(), 11));
        // Ctrl+Backspace takes the word, as one step.
        keys(window, "ctrl-backspace", cx);
        assert_eq!(read(window, cx, |i| i.text().to_owned()), "hello ");
        keys(window, "ctrl-z", cx);
        assert_eq!(read(window, cx, |i| i.text().to_owned()), "hello world");
        // A new text has a history of its own.
        update(window, cx, |i, cx| i.set_text("other", cx));
        keys(window, "ctrl-z", cx);
        assert_eq!(read(window, cx, |i| i.text().to_owned()), "other");
    });
}

#[test]
fn ctrl_period_asks_for_the_character_palette_and_types_nothing() {
    with_input(|i| i, async |window, cx| {
        type_in(window, "a", cx);
        let bound = cx
            .update_window(window.into(), |_, window, _| {
                window.highest_precedence_binding_for_action(&super::InputShowCharacterPalette)
            })
            .unwrap();
        let strokes = bound.map(|b| b.keystrokes().iter().map(|k| (k.key().to_owned(), *k.modifiers())).collect::<Vec<_>>());
        // Bound on macOS only, where a palette answers it.
        let want = cfg!(target_os = "macos").then(|| vec![(".".to_owned(), Modifiers::control())]);
        assert_eq!(strokes, want);
        // The headless platform has no palette: the action reaches it and nothing breaks.
        keys(window, "ctrl-.", cx);
        assert_eq!(read(window, cx, |i| i.text().to_owned()), "a");
    });
}

#[test]
fn a_persian_line_puts_its_caret_and_arrows_right_to_left() {
    with_input(|i| i.auto_grow(1, 8), async |window, cx| {
        let text = "سلام دنیا\nhello";
        update(window, cx, |i, cx| {
            i.set_text(text, cx);
            i.select(0..0, cx);
        });
        draw(window, cx);
        let (start, end, english) = read(window, cx, |i| {
            let lines = &i.laid.as_ref().unwrap().lines;
            (lines.caret(0), lines.caret("سلام دنیا".len()), lines.caret(text.len() - 5))
        });
        assert!(start.x > end.x, "the Persian line starts on the right: {start:?} {end:?}");
        assert!(start.x > px(250.), "{start:?}");
        assert_eq!(english.x, px(0.), "the English line starts on the left");
        // ← in a right-to-left line goes forward, to the next letter.
        keys(window, "left", cx);
        assert_eq!(read(window, cx, |i| i.cursor()), "س".len());
        // Ctrl+← too, a word at a time.
        keys(window, "ctrl-left", cx);
        assert_eq!(read(window, cx, |i| i.cursor()), "سلام".len());
        // A click near the right edge lands at the line's start.
        let origin = read(window, cx, |i| i.laid.as_ref().unwrap().origin);
        let at = update(window, cx, |i, _| i.index_at(origin + point(px(299.), px(2.))));
        assert_eq!(at, Some(0));
    });
}

#[test]
fn a_composition_is_one_undo_step() {
    with_input(|i| i, async |window, cx| {
        window
            .update(cx, |host, window, cx| {
                host.input.update(cx, |i, cx| {
                    i.replace_and_mark_text_in_range(None, "ن", None, window, cx);
                    i.replace_and_mark_text_in_range(None, "نم", None, window, cx);
                    assert_eq!(i.marked_text_range(window, cx), Some(0..2));
                    i.replace_text_in_range(None, "نم", window, cx);
                    assert_eq!(i.marked_text_range(window, cx), None);
                })
            })
            .unwrap();
        assert_eq!(read(window, cx, |i| i.text().to_owned()), "نم");
        keys(window, "ctrl-z", cx);
        assert_eq!(read(window, cx, |i| i.text().to_owned()), "", "one undo takes the whole composition");
        keys(window, "ctrl-shift-z", cx);
        assert_eq!(read(window, cx, |i| i.text().to_owned()), "نم");
    });
}

/// The caret's x on screen, and the text area's left and right edges.
fn caret_on_screen(window: WindowHandle<Host>, cx: &mut AsyncApp) -> (gpui::Pixels, gpui::Pixels, gpui::Pixels) {
    read(window, cx, |i| {
        let laid = i.laid.as_ref().unwrap();
        let viewport = i.scroll.0.borrow().viewport;
        ((laid.origin + laid.lines.caret(i.cursor())).x, viewport.left(), viewport.right())
    })
}

#[test]
fn a_long_line_scrolls_sideways_to_keep_the_caret_in_view() {
    with_input(|i| i, async |window, cx| {
        let english = "the quick brown fox jumps over the lazy dog ".repeat(4);
        type_in(window, &english, cx);
        draw(window, cx);
        let (x, left, right) = caret_on_screen(window, cx);
        assert!(x >= left && x <= right, "at the end: {x:?} in {left:?}..{right:?}");
        assert!(read(window, cx, |i| i.scroll.0.borrow().shifted) < px(0.), "moved left");
        // A click at the right edge lands near the end, not where the text was before it moved.
        let at = update(window, cx, |i, _| i.index_at(point(right - px(1.), i.laid.as_ref().unwrap().origin.y + px(2.))));
        assert!(at.is_some_and(|at| at + 3 >= english.len()), "{at:?}");
        keys(window, "home", cx);
        draw(window, cx);
        let (x, left, _) = caret_on_screen(window, cx);
        assert_eq!(x, left, "back at the start, the text where it began");

        // A Persian line sits at the right and overflows to the left.
        let persian = "امروز صبح زود از خانه بیرون رفتم و در کوچه‌ها قدم زدم ".repeat(4);
        update(window, cx, |i, cx| i.set_text(&persian, cx));
        draw(window, cx);
        let (x, left, right) = caret_on_screen(window, cx);
        assert!(x - px(2.) >= left && x <= right, "at the end, on the left: {x:?} in {left:?}..{right:?}");
        assert!(read(window, cx, |i| i.scroll.0.borrow().shifted) > px(0.), "moved right");
        keys(window, "home", cx);
        draw(window, cx);
        let (x, _, right) = caret_on_screen(window, cx);
        assert_eq!(x, right, "back at its start, on the right");
        // A short line again: where its alignment puts it.
        update(window, cx, |i, cx| i.set_text("hi", cx));
        draw(window, cx);
        assert_eq!(read(window, cx, |i| i.scroll.0.borrow().shifted), px(0.));
    });
}

#[test]
fn the_scrollbar_keeps_its_strip_clear_of_text() {
    with_input(|i| i.auto_grow(1, 3), async |window, cx| {
        let persian = "امروز صبح زود از خانه بیرون رفتم و در کوچه‌ها قدم زدم ".repeat(3);
        update(window, cx, |i, cx| {
            i.set_text(&persian, cx);
            i.select(0..0, cx);
        });
        draw(window, cx);
        let (x, _, right) = caret_on_screen(window, cx);
        // The host is 300 wide, the input has a 1 px border and pads 8; the bar takes WIDTH.
        assert_eq!(right, px(300. - 1. - 8.) - crate::scrollbar::WIDTH, "the text stops at the bar");
        assert!(x <= right, "the Persian line's start is left of the bar: {x:?}");
    });
}

#[test]
fn a_double_click_on_a_dot_after_a_word_takes_the_dot() {
    with_input(|i| i, async |window, cx| {
        type_in(window, "see foo. bar", cx);
        draw(window, cx);
        let (origin, dot) = read(window, cx, |i| {
            let laid = i.laid.as_ref().unwrap();
            (laid.origin, (laid.lines.caret(7).x, laid.lines.caret(8).x))
        });
        let click = |x: gpui::Pixels| MouseDownEvent {
            button: MouseButton::Left,
            position: origin + point(x, px(2.)),
            modifiers: Modifiers::none(),
            click_count: 2,
            first_mouse: false,
        };
        let quarter = (dot.1 - dot.0) / 4.;
        // Either half of the "." takes the "."; the far half of the "o" before it, the word.
        for (x, want) in [(dot.0 + quarter, 7..8), (dot.1 - quarter, 7..8), (dot.0 - px(0.5), 4..7)] {
            cx.update_window(window.into(), |_, window, cx| {
                window.dispatch_event(PlatformInput::MouseDown(click(x)), cx);
            })
            .unwrap();
            assert_eq!(read(window, cx, |i| i.selection()), want, "at {x:?}");
        }
    });
}

#[test]
fn a_click_past_a_row_broken_inside_a_word_lands_after_its_last_letter() {
    with_input(|i| i.multi_line(true), async |window, cx| {
        type_in(window, "https://example.com/a/very/long/path/that/wraps/onto/the/next/row", cx);
        draw(window, cx);
        let lh = line_height(window, cx);
        let (origin, next) = read(window, cx, |i| {
            let laid = i.laid.as_ref().unwrap();
            let next = (1..i.text().len()).find(|&n| laid.lines.caret(n).y > px(0.)).expect("the URL wraps");
            (laid.origin, next)
        });
        let down = MouseDownEvent {
            button: MouseButton::Left,
            position: origin + point(px(290.), lh / 2.),
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        };
        cx.update_window(window.into(), |_, window, cx| {
            window.dispatch_event(PlatformInput::MouseDown(down), cx);
        })
        .unwrap();
        assert_eq!(read(window, cx, |i| i.cursor()), next, "after the first row's last letter");
        // Drawn at the first row's end.
        assert_eq!(read(window, cx, |i| i.row_end), Some(next));
    });
}

/// Presses `button` at `position` in the window.
fn press(window: WindowHandle<Host>, button: MouseButton, position: gpui::Point<gpui::Pixels>, cx: &mut AsyncApp) {
    let down = MouseDownEvent { button, position, modifiers: Modifiers::none(), click_count: 1, first_mouse: false };
    cx.update_window(window.into(), |_, window, cx| {
        window.dispatch_event(PlatformInput::MouseDown(down), cx);
    })
    .unwrap();
}

/// The menu's rows that can run now, by label; `None` while it is closed.
fn menu_on(window: WindowHandle<Host>, cx: &mut AsyncApp) -> Option<Vec<String>> {
    read(window, cx, |i| {
        i.menu.as_ref()?;
        Some(i.menu_rows().into_iter().filter(|(_, on)| *on).map(|(item, _)| item.label().to_owned()).collect())
    })
}

/// Runs the menu's row `label`, as a click on it does.
fn pick(window: WindowHandle<Host>, label: &str, cx: &mut AsyncApp) {
    window
        .update(cx, |host, window, cx| {
            host.input.update(cx, |i, cx| {
                let ix = i.menu_rows().iter().position(|(item, _)| item.label() == label).unwrap();
                i.menu_pick(ix, window, cx);
            })
        })
        .unwrap();
    draw(window, cx);
}

/// Opens the menu from the keyboard, the clipboard holding something to paste or not (the
/// headless platform has no clipboard: it is set as the menu read it).
fn open_menu(window: WindowHandle<Host>, can_paste: bool, cx: &mut AsyncApp) {
    keys(window, "shift-f10", cx);
    update(window, cx, |i, _| {
        i.menu.as_mut().expect("Shift+F10 opens it").can_paste = can_paste;
        i.menu_move_to_first();
    });
    draw(window, cx);
}

/// The clipboard commands that reached the input since last asked.
fn clipboard(window: WindowHandle<Host>, cx: &mut AsyncApp) -> Vec<&'static str> {
    window.read_with(cx, |host, _| host.clipboard.take()).unwrap()
}

#[test]
fn the_menu_greys_out_what_cannot_run() {
    with_input(|i| i, async |window, cx| {
        open_menu(window, true, cx);
        let labels = read(window, cx, |i| i.menu_rows().into_iter().map(|(item, _)| item.label().to_owned()).collect::<Vec<_>>());
        assert_eq!(labels, ["Undo", "Redo", "Cut", "Copy", "Paste", "Select All"]);
        assert_eq!(menu_on(window, cx).unwrap(), ["Paste"], "empty: nothing to undo, select, cut or copy");
        keys(window, "escape", cx);
        assert_eq!(menu_on(window, cx), None, "Esc closes it");

        type_in(window, "hello", cx);
        update(window, cx, |i, cx| i.select(0..2, cx));
        open_menu(window, true, cx);
        assert_eq!(menu_on(window, cx).unwrap(), ["Undo", "Cut", "Copy", "Paste", "Select All"]);
        keys(window, "escape", cx);

        // A new text (no history), nothing selected, an empty clipboard.
        update(window, cx, |i, cx| i.set_text("hi", cx));
        open_menu(window, false, cx);
        assert_eq!(menu_on(window, cx).unwrap(), ["Select All"]);
        keys(window, "escape", cx);
        // Something to redo.
        type_in(window, "!", cx);
        keys(window, "ctrl-z", cx);
        open_menu(window, false, cx);
        assert_eq!(menu_on(window, cx).unwrap(), ["Redo", "Select All"]);
    });
}

#[test]
fn an_empty_clipboard_greys_out_paste() {
    // The headless platform's clipboard is always empty.
    with_input(|i| i, async |window, cx| {
        keys(window, "shift-f10", cx);
        assert_eq!(read(window, cx, |i| i.menu.as_ref().map(|m| m.can_paste)), Some(false));
    });
}

#[test]
fn each_menu_row_runs_its_command() {
    with_input(|i| i, async |window, cx| {
        type_in(window, "hello world", cx);
        update(window, cx, |i, cx| i.select(0..5, cx));
        open_menu(window, true, cx);
        pick(window, "Copy", cx);
        assert_eq!(menu_on(window, cx), None, "a row closes the menu");
        assert_eq!(clipboard(window, cx), ["copy"]);
        update(window, cx, |i, cx| i.select(0..5, cx));
        open_menu(window, true, cx);
        pick(window, "Cut", cx);
        assert_eq!(read(window, cx, |i| i.text().to_owned()), " world");
        open_menu(window, true, cx);
        pick(window, "Paste", cx);
        assert_eq!(clipboard(window, cx), ["paste"]);
        open_menu(window, true, cx);
        pick(window, "Undo", cx);
        assert_eq!(read(window, cx, |i| i.text().to_owned()), "hello world");
        open_menu(window, true, cx);
        pick(window, "Redo", cx);
        assert_eq!(read(window, cx, |i| i.text().to_owned()), " world");
        open_menu(window, true, cx);
        pick(window, "Select All", cx);
        assert_eq!(read(window, cx, |i| i.selection()), 0..6);
        // A row that cannot run does nothing and leaves the menu open.
        open_menu(window, true, cx);
        pick(window, "Redo", cx);
        assert!(menu_on(window, cx).is_some());
        assert_eq!(read(window, cx, |i| i.text().to_owned()), " world");
    });
}

#[test]
fn the_keyboard_walks_the_rows_that_can_run() {
    with_input(|i| i, async |window, cx| {
        type_in(window, "hello", cx);
        update(window, cx, |i, cx| i.select(0..5, cx));
        open_menu(window, false, cx);
        // On Undo first; Redo and Paste cannot run: ↓ goes to Cut, then Copy, then Select All.
        assert_eq!(read(window, cx, |i| i.menu.as_ref().map(|m| m.chosen)), Some(0));
        keys(window, "down", cx);
        assert_eq!(read(window, cx, |i| i.menu.as_ref().map(|m| m.chosen)), Some(2));
        keys(window, "down down", cx);
        assert_eq!(read(window, cx, |i| i.menu.as_ref().map(|m| m.chosen)), Some(5));
        keys(window, "down", cx);
        assert_eq!(read(window, cx, |i| i.menu.as_ref().map(|m| m.chosen)), Some(0), "round to Undo");
        keys(window, "up up up enter", cx);
        draw(window, cx);
        assert_eq!(read(window, cx, |i| i.text().to_owned()), "", "Enter ran Cut");
        assert!(!read(window, cx, |i| i.history.can_redo()), "not Undo");
        assert_eq!(menu_on(window, cx), None);
        // Up and Down move the caret again once it is closed.
        events(window, cx);
        keys(window, "down", cx);
        assert_eq!(events(window, cx), [InputEvent::DownAtBottom]);
    });
}

#[test]
fn moving_the_caret_or_typing_closes_the_menu_and_keys_go_on() {
    with_input(|i| i, async |window, cx| {
        type_in(window, "hello", cx);
        open_menu(window, true, cx);
        keys(window, "left", cx);
        assert_eq!(menu_on(window, cx), None, "its Cut and Copy were for the old selection");
        open_menu(window, true, cx);
        type_in(window, "!", cx);
        assert_eq!(menu_on(window, cx), None);
        // Closed while the frame drawn still says open: Enter goes on as a submit.
        events(window, cx);
        keys(window, "enter", cx);
        assert_eq!(submits(&events(window, cx)), ["hell!o"]);
    });
}

gpui::actions!(input_menu_test, [HostCommand]);

#[test]
fn the_host_adds_its_own_rows() {
    let ran: Rc<RefCell<u32>> = Rc::default();
    let heard = ran.clone();
    with_input(
        |i| i.menu_items(vec![crate::MenuItem::new("Insert Date", "input_menu_test::HostCommand", 3)]),
        async move |window, cx| {
            cx.update(|cx| {
                cx.on_action(move |_: &HostCommand, _| *heard.borrow_mut() += 1);
            });
            open_menu(window, true, cx);
            let last = read(window, cx, |i| i.menu_rows().last().map(|(item, on)| (item.label().to_owned(), *on)));
            assert_eq!(last, Some(("Insert Date".to_owned(), true)));
            pick(window, "Insert Date", cx);
            assert_eq!(*ran.borrow(), 1);
        },
    );
}

#[test]
fn a_right_click_keeps_a_selection_it_lands_in_and_moves_the_caret_otherwise() {
    with_input(|i| i, async |window, cx| {
        type_in(window, "hello world", cx);
        update(window, cx, |i, cx| i.select(0..5, cx));
        draw(window, cx);
        let (origin, inside, outside) = read(window, cx, |i| {
            let laid = i.laid.as_ref().unwrap();
            (laid.origin, laid.lines.caret(2), laid.lines.caret(8))
        });
        press(window, MouseButton::Right, origin + inside + point(px(1.), px(2.)), cx);
        draw(window, cx);
        assert_eq!(read(window, cx, |i| i.selection()), 0..5);
        assert!(menu_on(window, cx).is_some());
        // A click outside closes it, and nothing under it opens again.
        press(window, MouseButton::Left, point(px(390.), px(390.)), cx);
        draw(window, cx);
        assert_eq!(menu_on(window, cx), None);
        press(window, MouseButton::Right, origin + outside + point(px(1.), px(2.)), cx);
        draw(window, cx);
        assert_eq!(read(window, cx, |i| i.selection()), 8..8);
        assert!(menu_on(window, cx).is_some());
    });
}

#[test]
fn the_menu_takes_the_pointer_for_itself() {
    with_input(|i| i.auto_grow(4, 4), async |window, cx| {
        type_in(window, "hello world", cx);
        update(window, cx, |i, cx| i.select(0..5, cx));
        draw(window, cx);
        let origin = read(window, cx, |i| i.laid.as_ref().unwrap().origin);
        // Opened over the text: a left click on a row lands in the menu, not the text below it.
        let at = origin + point(px(1.), px(2.));
        press(window, MouseButton::Right, at, cx);
        draw(window, cx);
        press(window, MouseButton::Left, at + point(px(20.), px(12.)), cx);
        draw(window, cx);
        assert_eq!(read(window, cx, |i| i.selection()), 0..5, "the text under the menu took no click");
    });
}

#[test]
fn a_persian_line_opens_its_menu_to_the_left() {
    with_input(|i| i, async |window, cx| {
        type_in(window, "سلام دنیا", cx);
        update(window, cx, |i, cx| i.select(0.."سلام".len(), cx));
        draw(window, cx);
        open_menu(window, true, cx);
        assert_eq!(read(window, cx, |i| i.menu.as_ref().map(|m| m.rtl)), Some(true));
        let (at, caret) = read(window, cx, |i| {
            let laid = i.laid.as_ref().unwrap();
            (i.menu.as_ref().unwrap().at, laid.origin + laid.lines.caret(i.cursor()))
        });
        assert_eq!(at.x, caret.x, "at the caret, on the right");
        pick(window, "Cut", cx);
        assert_eq!(read(window, cx, |i| i.text().to_owned()), " دنیا");
    });
}
