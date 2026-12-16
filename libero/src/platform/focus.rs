use std::{borrow::Cow, rc::Rc};

use dioxus::prelude::{Event, FocusData, MountedData, PointerData};

use super::{ElementApi, backend};

/// Gives a pressed drag handle the focus its cancelled pointerdown took: the
/// outermost tab stop from the target up to `within`, unless focus is inside.
pub(crate) fn focus_pressed(event: &Event<PointerData>, within: &Rc<MountedData>) {
    backend::focus_pressed(event, within);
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

/// `css` as the renderer matches it. Blitz never matches `:focus-visible`, and its
/// `:focus-within` counts libero's wrapper, so it names attributes libero keeps instead.
pub(crate) fn focus_selectors(css: &str) -> Cow<'_, str> {
    backend::focus_selectors(css)
}

/// Whether this `focusin`'s element matches `:focus-visible`, the browser's call
/// on keyboard vs pointer. `None` off the web: the caller keeps its heuristic.
pub(crate) fn focus_visible(event: &Event<FocusData>) -> Option<bool> {
    backend::focus_visible(event)
}

/// For a `focusin` into `boundary`: the element focus left, `Some(None)` from
/// `<body>`, `None` for a move within it or off wasm32 (no `relatedTarget`).
///
/// Blitz answers for the moves libero arms: a press, Tab, `focus()`.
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
