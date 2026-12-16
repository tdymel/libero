use std::{borrow::Cow, rc::Rc};

use dioxus::prelude::{Event, FocusData, MountedData, PointerData};

use super::{ElementApi, backend};

/// Gives a pressed drag handle the focus its cancelled pointerdown took: the
/// outermost tab stop from the target up to `within`, unless focus is inside.
pub(crate) fn focus_pressed(event: &Event<PointerData>, within: &Rc<MountedData>) {
    backend::focus_pressed(event, within);
}

/// A handler prevents and stops a click: the press still moves focus, as on the web,
/// where Blitz's wrapper would have done it from the bubbled click.
pub(crate) fn click_stopped() {
    backend::click_stopped();
}

/// Whether the focused element shows its ring (`:focus-visible`); `None` off the web.
/// Read before a move that remounts it, to refocus it the same way (4813).
pub(crate) fn focus_ring_shown() -> Option<bool> {
    backend::focus_ring_shown()
}

/// Focuses `mounted` without a focus ring; `false` where the renderer can't (off the web).
pub(crate) fn focus_without_ring(mounted: &Rc<MountedData>) -> bool {
    backend::focus_without_ring(mounted)
}

/// Focuses the page's first match of `selector` without a focus ring; `false` where the renderer
/// can't (off the web) or nothing matches.
pub(crate) fn focus_selector_without_ring(selector: &str) -> bool {
    backend::focus_selector_without_ring(selector)
}

/// [`focus_without_ring`] for a press the caller cancelled: the page stays where it is, as under
/// the press's own focus. A browser without `focusVisible` keeps its own ring heuristic.
pub(crate) fn focus_press_without_ring(mounted: &Rc<MountedData>) -> bool {
    backend::focus_press_without_ring(mounted)
}

/// Whether focus is on `mounted` or inside it; a WebView answers `false`.
pub(crate) fn focus_is_in(mounted: &Rc<MountedData>) -> bool {
    backend::focus_is_in(mounted)
}

/// Whether `inner` is `outer` or inside it; a WebView answers `false`.
pub(crate) fn element_contains(outer: &Rc<MountedData>, inner: &Rc<MountedData>) -> bool {
    backend::element_contains(outer, inner)
}

/// Whether [`element_contains`] and [`focus_is_in`] answer: not on a WebView.
pub(crate) const fn reads_dom_synchronously() -> bool {
    cfg!(any(target_arch = "wasm32", feature = "native"))
}

/// Focus moves a renderer makes without firing any focus event.
pub(crate) trait SilentFocusApi {
    /// Calls `callback` after such a move has landed, until the returned
    /// subscription is dropped.
    fn on_move(&self, callback: OnMove) -> Box<dyn SilentFocusSubscription>;
}

pub(crate) type OnMove = Box<dyn Fn(&dyn FocusMove)>;

/// One silent move, the `focusout`/`focusin` pair it stands in for.
pub(crate) trait FocusMove {
    /// Whether focus was on `element` or inside it before the move.
    fn was_in(&self, element: &Rc<MountedData>) -> bool;
    /// Whether it is now.
    fn is_in(&self, element: &Rc<MountedData>) -> bool;
    /// [`focus_entered_from`], for the element focus moved into.
    fn entered_from(&self, boundary: &str) -> Option<Option<Box<dyn ElementApi>>>;
}

/// Dropping it stops the callbacks.
pub(crate) trait SilentFocusSubscription {}

/// `None` where every focus move fires its events (the web). Blitz queues
/// those of Tab and libero's own `focus()`/`blur()`, and reports such moves once revealed.
pub(crate) fn silent_focus() -> Option<&'static dyn SilentFocusApi> {
    backend::silent_focus()
}

/// `css` as the renderer matches it. Blitz's `:focus-visible` and
/// `:focus-within` never match, so it names attributes libero keeps instead.
pub(crate) fn focus_selectors(css: &str) -> Cow<'_, str> {
    backend::focus_selectors(css)
}

/// Whether a field closing on blur should act on `event`. Not Blitz's blur for a
/// press that cancelled its `mousedown`: libero moves focus back there.
pub(crate) fn blur_counts(event: &Event<FocusData>) -> bool {
    let _ = event;
    !backend::press_kept_focus()
}

/// Which press or key the app is at. `None` where focus moves before a press's click handlers:
/// Blitz alone moves it after them, so a handler's work can precede the leave it caused.
pub(crate) fn input_serial() -> Option<u64> {
    backend::input_serial()
}

/// Whether this `focusin`'s element matches `:focus-visible`, the browser's call
/// on keyboard vs pointer. `None` off the web: the caller keeps its heuristic.
pub(crate) fn focus_visible(event: &Event<FocusData>) -> Option<bool> {
    backend::focus_visible(event)
}

/// For a `focusin` into `boundary`: the element focus left, `Some(None)` from
/// `<body>`, `None` for a move within it or off wasm32 (no `relatedTarget`).
///
/// Blitz answers for its silent moves through [`FocusMove::entered_from`].
pub(crate) fn focus_entered_from(
    event: &Event<FocusData>,
    boundary: &str,
) -> Option<Option<Box<dyn ElementApi>>> {
    backend::focus_entered_from(event, boundary)
}

/// For a `focusout` inside `element`: whether focus went out of it, by `relatedTarget`.
/// `None` off wasm32, where the event carries none.
pub(crate) fn focus_left(event: &Event<FocusData>, element: &Rc<MountedData>) -> Option<bool> {
    backend::focus_left(event, element)
}

/// After a `focusout`, whether focus landed inside an element matching `boundary`:
/// the stand-in for `relatedTarget` off the web. `Unsupported` on the web.
pub(crate) fn focus_lands_in(boundary: &str) -> super::Read<bool> {
    backend::focus_lands_in(boundary)
}
