//! GPUI's `Window::set_zoom` (vendor/PATCHES.md): the content bigger, the window its own size,
//! the pointer where it points.

use gpui::{
    AppContext, Bounds, Context, Empty, FileDropEvent, Modifiers, MouseMoveEvent, PlatformInput, ScrollDelta, ScrollEvent,
    WindowBounds, WindowOptions, point, px, size,
};

#[test]
fn a_zoomed_window_keeps_its_size_and_holds_less() {
    crate::headless(
        |cx| {
            let bounds = Bounds { origin: point(px(0.), px(0.)), size: size(px(900.), px(600.)) };
            let options = WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() };
            cx.open_window(options, |_, cx| cx.new(|_| Empty)).unwrap()
        },
        async |window, cx| {
            window
                .update(cx, |_, window, cx| {
                    let (scale, outer) = (window.scale_factor(), window.bounds());
                    assert_eq!((window.zoom(), window.viewport_size()), (1., size(px(900.), px(600.))));
                    window.set_zoom(1.5, cx);
                    assert_eq!((window.scale_factor(), window.viewport_size()), (scale * 1.5, size(px(600.), px(400.))));
                    assert_eq!(window.bounds(), outer);
                    // The platform said its size again (a resize): still zoomed.
                    window.bounds_changed(cx);
                    assert_eq!(window.viewport_size(), size(px(600.), px(400.)));
                    // No size at all is no zoom.
                    window.set_zoom(0., cx);
                    window.set_zoom(f32::NAN, cx);
                    assert_eq!(window.zoom(), 1.5);
                    window.set_zoom(1., cx);
                    assert_eq!((window.scale_factor(), window.viewport_size()), (scale, size(px(900.), px(600.))));
                })
                .unwrap();
        },
    );
}

/// A view that zooms its window, and counts what it hears of the window's bounds.
struct Zooms(usize, Option<gpui::Subscription>);

impl gpui::Render for Zooms {
    fn render(&mut self, _: &mut gpui::Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        Empty
    }
}

#[test]
fn a_view_that_watches_its_window_may_zoom_it() {
    crate::headless(
        |cx| {
            cx.open_window(WindowOptions::default(), |window, cx| {
                cx.new(|cx| Zooms(0, Some(cx.observe_window_bounds(window, |view: &mut Zooms, _, _| view.0 += 1))))
            })
            .unwrap()
        },
        async |window, cx| {
            window
                .update(cx, |view, window, cx| {
                    window.set_zoom(1.5, cx);
                    assert!(view.1.is_some());
                })
                .unwrap();
            window.update(cx, |view, window, _| assert_eq!((view.0, window.zoom()), (1, 1.5))).unwrap();
        },
    );
}

#[test]
fn the_platforms_events_land_where_they_point() {
    let position = point(px(300.), px(150.));
    let at = point(px(200.), px(100.));
    let moved = MouseMoveEvent { position, pressed_button: None, modifiers: Modifiers::default() };
    let PlatformInput::MouseMove(e) = PlatformInput::MouseMove(moved).unzoomed(1.5) else { panic!() };
    assert_eq!(e.position, at);
    // A touchpad's scroll follows the fingers; a wheel's lines are lines.
    let scroll = |delta| match PlatformInput::Scroll(ScrollEvent { position, delta, ..Default::default() }).unzoomed(1.5) {
        PlatformInput::Scroll(e) => (e.position, e.delta.pixel_delta(px(20.)).y),
        _ => panic!(),
    };
    assert_eq!(scroll(ScrollDelta::Pixels(point(px(0.), px(30.)))), (at, px(20.)));
    assert_eq!(scroll(ScrollDelta::Lines(point(0., 3.))), (at, px(60.)));
    let PlatformInput::FileDrop(FileDropEvent::Submit { position: dropped }) =
        PlatformInput::FileDrop(FileDropEvent::Submit { position }).unzoomed(1.5)
    else {
        panic!()
    };
    assert_eq!(dropped, at);
}
