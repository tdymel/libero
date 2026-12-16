//! One module per renderer, plus [`mounted`], the element floor all share, and
//! [`thread`], the non-wasm timer.
//!
//! [`element`] downcasts `MountedData` to the renderer's own handle (a
//! `web_sys::Element`, a Blitz `NodeHandle`) and falls back to the floor.

use std::rc::Rc;

use dioxus::prelude::{
    Callback, Element, Event, FocusData, KeyboardData, MountedData, MouseData, PointerData,
    ResizeData, TransitionData,
};

use super::{
    A11yMediaApi, ColorSchemeApi, ContentSubscription, Dimensions, DocumentApi, ElementApi,
    KeyboardApi, MediaQueryApi, PressApi, Read, ScrollApi, ScrollSubscription, SilentFocusApi,
    TimerApi,
};

#[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
mod blitz;
#[cfg(all(not(target_arch = "wasm32"), feature = "held-clock"))]
pub mod held_clock;
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) mod manual_timer;
mod mounted;
#[cfg(not(target_arch = "wasm32"))]
mod origin;
#[cfg(all(any(target_os = "windows", target_os = "macos"), feature = "native"))]
mod os_a11y;
#[cfg(all(target_os = "linux", feature = "native"))]
mod portal;
#[cfg(not(target_arch = "wasm32"))]
mod thread;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
mod webview;
#[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
pub(crate) use webview::capture as webview_capture;
#[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
pub(crate) use webview::clipboard as webview_clipboard;
#[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
pub(crate) use webview::file_dialog as webview_file_dialog;
#[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
pub(crate) use webview::fonts_ready as webview_fonts_ready;
#[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
pub(crate) use webview::fullscreen as webview_fullscreen;
#[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
pub(crate) use webview::geolocation as webview_geolocation;
#[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
pub(crate) use webview::image_crop as webview_image_crop;
#[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
pub(crate) use webview::media as webview_media;
#[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
pub(crate) use webview::next_task as webview_next_task;
#[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
pub(crate) use webview::permission as webview_permission;
#[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
pub(crate) use webview::press_ended as webview_press_ended;
#[cfg(all(
    not(target_arch = "wasm32"),
    not(target_os = "android"),
    not(feature = "native"),
    not(feature = "desktop")
))]
pub(crate) use webview::save_file as webview_save_file;
#[cfg(all(
    not(target_arch = "wasm32"),
    not(target_os = "android"),
    not(feature = "native")
))]
pub(crate) use webview::share as webview_share;
#[cfg(all(target_os = "android", not(feature = "native")))]
pub(crate) use webview::square_png as webview_square_png;
#[cfg(all(
    not(target_arch = "wasm32"),
    not(feature = "native"),
    feature = "charts"
))]
pub(crate) use webview::svg_png as webview_svg_png;
#[cfg(all(
    not(target_arch = "wasm32"),
    not(target_os = "android"),
    not(feature = "native")
))]
pub(crate) use webview::system_notification as webview_system_notification;
#[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
pub(crate) use webview::watch_presses as webview_watch_presses;
#[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
pub(crate) use webview::waveform as webview_waveform;
#[cfg(all(target_os = "linux", feature = "desktop", not(feature = "native")))]
pub(crate) use webview::wry_page;

/// What HTML counts as interactive content, plus anything a caller made
/// focusable. A label does not forward a click on any of these.
#[cfg(any(target_arch = "wasm32", feature = "native"))]
const INTERACTIVE: &str = "a[href], button, input, select, textarea, summary, \
    [tabindex], [contenteditable]:not([contenteditable=\"false\"])";

/// The richest [`ElementApi`] this renderer can back `mounted` with.
pub(crate) fn element(mounted: &Rc<MountedData>) -> Box<dyn ElementApi> {
    #[cfg(target_arch = "wasm32")]
    if let Some(element) = web::element(mounted) {
        return element;
    }

    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    if let Some(element) = blitz::element(mounted) {
        return element;
    }

    Box::new(mounted::MountedElement(mounted.clone()))
}

/// `mounted`'s client offset and size, started at once: one round-trip under a
/// WebView, where [`ElementApi::client_offset`] and `dimensions` cost one each (todo 2018).
pub(crate) fn client_rect(mounted: &Rc<MountedData>) -> Read<((f64, f64), Dimensions)> {
    #[cfg(target_arch = "wasm32")]
    if let Some(element) = web::element(mounted) {
        return offset_and_size(element.as_ref());
    }

    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    if let Some(element) = blitz::element(mounted) {
        return offset_and_size(element.as_ref());
    }

    mounted::client_rect(mounted.clone())
}

#[cfg(any(target_arch = "wasm32", feature = "native"))]
fn offset_and_size(element: &dyn ElementApi) -> Read<((f64, f64), Dimensions)> {
    let (offset, size) = (element.client_offset(), element.dimensions());
    Box::pin(async move {
        let (offset, size) = super::join(offset, size).await;
        Ok((offset?, size?))
    })
}

/// The web and a WebView (by `tag`) have a `MutationObserver`; Blitz watches the
/// subtree's scroll size.
pub(crate) fn on_content_change(
    mounted: &Rc<MountedData>,
    tag: Option<u64>,
    callback: Box<dyn Fn()>,
) -> Option<Box<dyn ContentSubscription>> {
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    let _ = tag;
    #[cfg(target_arch = "wasm32")]
    return web::on_content_change(mounted, callback);
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::on_content_change(mounted, callback);
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    {
        let _ = mounted;
        webview::observe_content(tag?, callback)
    }
}

/// Only a WebView - see [`observes_by_tag`](crate::platform::observes_by_tag).
pub(crate) fn observes_by_tag() -> bool {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::runs_scripts();
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    return false;
}

/// Only a WebView finds an element by its tag; see [`observes_by_tag`].
pub(crate) fn computed_px_by_tag(tag: u64, property: &str) -> super::Read<Option<f64>> {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::computed_px(tag, property);
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    {
        let _ = (tag, property);
        Box::pin(std::future::ready(Err(super::PlatformError::Unsupported)))
    }
}

/// Only a WebView finds an element by its tag; see [`observes_by_tag`].
pub(crate) fn command_by_tag(
    tag: u64,
    command: crate::platform::TagCommand,
) -> Result<(), super::PlatformError> {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::command_by_tag(tag, command);
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    {
        let _ = (tag, command);
        Err(super::PlatformError::Unsupported)
    }
}

/// Only a WebView finds an element by its tag; see [`observes_by_tag`].
pub(crate) fn set_value_by_tag(tag: u64, value: &str) -> Result<(), super::PlatformError> {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::set_value_by_tag(tag, value);
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    {
        let _ = (tag, value);
        Err(super::PlatformError::Unsupported)
    }
}

/// Only a WebView finds an element by its tag; see [`observes_by_tag`].
pub(crate) fn has_match_by_tag(tag: u64, selector: &str) -> super::Read<bool> {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::has_match(tag, selector);
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    {
        let _ = (tag, selector);
        Box::pin(std::future::ready(Err(super::PlatformError::Unsupported)))
    }
}

/// The web holds the node, a WebView finds it by `tag`; Blitz draws no bars. See
/// [`unpinned_scroll`](crate::platform::unpinned_scroll).
pub(crate) fn unpinned_scroll(
    root: &Rc<MountedData>,
    tag: Option<u64>,
    layers: crate::platform::PinnedLayers<'_>,
    view: Dimensions,
) -> Read<Option<(Dimensions, (f64, f64))>> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = tag;
        web::unpinned_scroll(root, layers, view)
    }
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    {
        let _ = root;
        match tag {
            Some(tag) => webview::unpinned_scroll(tag, layers, view),
            None => Box::pin(std::future::ready(Err(super::PlatformError::Unsupported))),
        }
    }
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    {
        let _ = (root, tag, layers, view);
        Box::pin(std::future::ready(Err(super::PlatformError::Unsupported)))
    }
}

/// Only a WebView; see [`on_element_scroll`](crate::platform::scroll::on_element_scroll).
pub(crate) fn on_element_scroll(
    tag: u64,
    callback: Box<dyn Fn(dioxus::prelude::ScrollData, bool)>,
) -> Option<Box<dyn super::ScrollSubscription>> {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::on_element_scroll(tag, callback);
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    {
        let _ = (tag, callback);
        None
    }
}

/// The web and a WebView have an `IntersectionObserver`; Blitz polls rects.
pub(crate) fn on_intersection(
    target: &Rc<MountedData>,
    root: Option<&Rc<MountedData>>,
    tags: (u64, Option<u64>),
    root_margin: &str,
    thresholds: &[f64],
    callback: Box<dyn Fn(bool, f64)>,
) -> Option<Box<dyn ContentSubscription>> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = tags;
        web::on_intersection(target, root, root_margin, thresholds, callback)
    }
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    {
        let _ = (target, root);
        webview::on_intersection(tags, root_margin, thresholds, callback)
    }
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    {
        let _ = tags;
        blitz::on_intersection(target, root, root_margin, thresholds, callback)
    }
}

/// Only Blitz: every other renderer fires `onresize` itself.
pub(crate) fn on_resize(
    mounted: &Rc<MountedData>,
    callback: Box<dyn Fn(Event<ResizeData>)>,
) -> Option<Box<dyn ContentSubscription>> {
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::on_resize(mounted, callback);
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    {
        let _ = (mounted, callback);
        None
    }
}

/// The web and Blitz observe the node, a WebView the element carrying `tag`.
pub(crate) fn observe_resize(
    mounted: &Rc<MountedData>,
    tag: Option<u64>,
    callback: Box<dyn Fn()>,
) -> Option<Box<dyn ContentSubscription>> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = tag;
        web::observe_resize(mounted, callback)
    }
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    {
        let _ = mounted;
        webview::observe_resize(tag?, callback)
    }
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    {
        let _ = tag;
        blitz::on_resize(mounted, Box::new(move |_| callback()))
    }
}

/// See [`after_press`](crate::platform::after_press).
#[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
pub(crate) fn after_blitz_press(run: Box<dyn FnOnce()>) {
    blitz::after_press(run);
}

/// Only Blitz, whose scroll event can't tell it - see
/// [`scroll_range`](crate::platform::scroll_range).
pub(crate) fn scroll_range(mounted: &Rc<MountedData>) -> Option<(f64, f64)> {
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::scroll_range(mounted);
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    {
        let _ = mounted;
        None
    }
}

/// The web and a WebView use the browser's `scrollIntoView`, which moves every
/// scroller up the chain on both axes; Blitz walks the same chain itself.
pub(crate) fn scroll_chain_into_view(
    mounted: &Rc<MountedData>,
    smooth: bool,
) -> Result<(), super::PlatformError> {
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return match blitz::scroll_chain_into_view(mounted) {
        Some(()) => Ok(()),
        None => element(mounted).scroll_into_view(smooth),
    };
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    return mounted::MountedElement(mounted.clone()).scroll_into_view(smooth);
}

/// Only the web: Blitz fires no native `submit` or `reset` for a raw `<form>`,
/// so an owner found there would promise what nothing delivers.
pub(crate) fn on_form_reset(
    mounted: &Rc<MountedData>,
    on_reset: Box<dyn Fn()>,
    submits: bool,
) -> Option<Box<dyn ContentSubscription>> {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (mounted, on_reset, submits);
    #[cfg(target_arch = "wasm32")]
    return web::on_form_reset(mounted, on_reset, submits);
    #[cfg(not(target_arch = "wasm32"))]
    return None;
}

/// Only the web: a browser can fill a server-rendered input before hydration listens.
pub(crate) fn input_value(mounted: &Rc<MountedData>) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    return web::input_value(mounted);
    #[cfg(not(target_arch = "wasm32"))]
    return {
        let _ = mounted;
        None
    };
}

/// Only the web: a server-rendered picture can fail before hydration attaches `onerror`.
pub(crate) fn load_failed(mounted: &Rc<MountedData>) -> bool {
    #[cfg(target_arch = "wasm32")]
    return web::load_failed(mounted);
    #[cfg(not(target_arch = "wasm32"))]
    return {
        let _ = mounted;
        false
    };
}

/// Only the web: an SVG that failed before hydration reads as an empty one, so a fresh
/// image decides.
pub(crate) fn on_image_error(
    src: &str,
    on_error: Box<dyn Fn()>,
) -> Option<Box<dyn ContentSubscription>> {
    #[cfg(target_arch = "wasm32")]
    return web::on_image_error(src, on_error);
    #[cfg(not(target_arch = "wasm32"))]
    return {
        let _ = (src, on_error);
        None
    };
}

/// The web and Blitz compute `direction`; the WebView floor answers LTR.
pub(crate) fn is_rtl(mounted: &Rc<MountedData>) -> bool {
    #[cfg(not(any(target_arch = "wasm32", feature = "native")))]
    let _ = mounted;
    #[cfg(target_arch = "wasm32")]
    return web::is_rtl(mounted);
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::is_rtl(mounted);
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return false;
}

/// The WebView's mirrored direction of the element tagged `tag`; `false` elsewhere.
pub(crate) fn is_rtl_by_tag(tag: u64) -> bool {
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    let _ = tag;
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    return false;
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::is_rtl_by_tag(tag);
}

/// A WebView reads the direction of `tag`'s element now; a no-op elsewhere.
pub(crate) fn read_rtl_tag(tag: u64) {
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    let _ = tag;
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    webview::read_rtl_tag(tag);
}

/// A WebView drops the mirrored direction of `tag`; a no-op elsewhere.
pub(crate) fn forget_rtl_tag(tag: u64) {
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    let _ = tag;
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    webview::forget_rtl_tag(tag);
}

/// A WebView answers [`is_rtl_by_tag`] for `tag` as for `source`; a no-op elsewhere.
pub(crate) fn alias_rtl_tag(tag: u64, source: u64) {
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    let _ = (tag, source);
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    webview::alias_rtl_tag(tag, source);
}

/// A WebView answers `false`: it finds the focused element by its tags instead.
pub(crate) fn focus_is_in(mounted: &Rc<MountedData>) -> bool {
    #[cfg(not(any(target_arch = "wasm32", feature = "native")))]
    let _ = mounted;
    #[cfg(target_arch = "wasm32")]
    return web::focus_is_in(mounted);
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::focus_is_in(mounted);
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return false;
}

/// A WebView answers `false`: it has no synchronous DOM.
pub(crate) fn element_contains(outer: &Rc<MountedData>, inner: &Rc<MountedData>) -> bool {
    #[cfg(not(any(target_arch = "wasm32", feature = "native")))]
    let _ = (outer, inner);
    #[cfg(target_arch = "wasm32")]
    return web::element_contains(outer, inner);
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::element_contains(outer, inner);
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return false;
}

/// What the renderer needs mounted at the root, once, by `LiberoProvider`:
/// Blitz's `blitz::Outlet`; a WebView starts its focus mirror before any press
/// and its typed-value guard before any keystroke.
#[allow(non_snake_case)]
pub(crate) fn Outlet() -> Element {
    use dioxus::prelude::*;
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return rsx! { blitz::Outlet {} };
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    use_hook(|| {
        webview::watch_focus();
        webview::guard_typed_values();
        webview::guard_defaults();
        webview::watch_direction();
    });
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    return rsx! {};
}

/// Rendered next to the `<style>`s libero registers, `version` bumped with
/// each change. Only Blitz needs to know (see `blitz::SheetWatch`).
#[allow(non_snake_case)]
pub(crate) fn SheetWatch(version: u64) -> Element {
    use dioxus::prelude::*;
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return rsx! { blitz::SheetWatch { version } };
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    return {
        let _ = version;
        rsx! {}
    };
}

/// Only the web edits a mounted sheet's rules; elsewhere each sheet keeps its `<style>`.
pub(crate) fn style_rules(style: &Rc<MountedData>) -> Option<Box<dyn super::StyleRulesApi>> {
    #[cfg(target_arch = "wasm32")]
    return web::style_rules(style);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = style;
        None
    }
}

/// Wraps the app on a renderer that has to watch input from above it; only
/// Blitz does (see `blitz::Listener`). Everywhere else this is `children`.
#[allow(non_snake_case)]
pub(crate) fn Listener(children: Element) -> Element {
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    use dioxus::prelude::*;
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return rsx! { blitz::Listener { {children} } };
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    return children;
}

/// The portal outlet's box; only Blitz places it (see `blitz::PortalRoot`). A WebView's carries
/// [`webview::PORTAL_ATTR`].
#[allow(non_snake_case)]
pub(crate) fn PortalRoot(children: Element) -> Element {
    use dioxus::prelude::*;
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return rsx! { blitz::PortalRoot { {children} } };
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return {
        let marker = vec![Attribute::new(
            webview::PORTAL_ATTR,
            dioxus::core::AttributeValue::Text("1".to_string()),
            None,
            false,
        )];
        rsx! {
            div { ..marker, {children} }
        }
    };
    #[cfg(target_arch = "wasm32")]
    return rsx! { div { {children} } };
}

/// Wraps one portaled entry; only Blitz needs a box (see `blitz::PortalEntry`).
#[allow(non_snake_case)]
pub(crate) fn PortalEntry(children: Element) -> Element {
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    use dioxus::prelude::*;
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return rsx! { blitz::PortalEntry { {children} } };
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    children
}

/// Blitz opens no picker for a `<select>`; see [`opens_select_picker`](crate::platform::opens_select_picker).
pub(crate) const OPENS_SELECT_PICKER: bool =
    !cfg!(all(not(target_arch = "wasm32"), feature = "native"));

/// Blitz skips a `<caption>`; see [`lays_out_captions`](crate::platform::lays_out_captions).
pub(crate) const LAYS_OUT_CAPTIONS: bool =
    !cfg!(all(not(target_arch = "wasm32"), feature = "native"));

/// Blitz holds a sized table at its width; see [`widens_sized_tables`](crate::platform::widens_sized_tables).
pub(crate) const WIDENS_SIZED_TABLES: bool =
    !cfg!(all(not(target_arch = "wasm32"), feature = "native"));

/// Blitz's sticky emulation needs a box, which a `<thead>` lacks; see [`sticks_table_heads`](crate::platform::sticks_table_heads).
pub(crate) const STICKS_TABLE_HEADS: bool =
    !cfg!(all(not(target_arch = "wasm32"), feature = "native"));

/// Blitz paints no `transform` on a `<tr>`; see [`moves_table_rows`](crate::platform::moves_table_rows).
pub(crate) const MOVES_TABLE_ROWS: bool =
    !cfg!(all(not(target_arch = "wasm32"), feature = "native"));

/// Blitz fires no `resize` on a cell; see [`fires_cell_resize`](crate::platform::fires_cell_resize).
pub(crate) const FIRES_CELL_RESIZE: bool =
    !cfg!(all(not(target_arch = "wasm32"), feature = "native"));

/// Blitz hit-tests an inline root's absolute children off by its padding; see [`hits_absolute_in_text`](crate::platform::hits_absolute_in_text).
pub(crate) const HITS_ABSOLUTE_IN_TEXT: bool =
    !cfg!(all(not(target_arch = "wasm32"), feature = "native"));

/// Blitz's AX tree reads every `<td>` as a cell; see [`infers_grid_cells`](crate::platform::infers_grid_cells).
pub(crate) const INFERS_GRID_CELLS: bool =
    !cfg!(all(not(target_arch = "wasm32"), feature = "native"));

/// No Blitz backend draws a `backdrop-filter`; see [`draws_backdrop_filter`](crate::platform::draws_backdrop_filter).
pub(crate) const DRAWS_BACKDROP_FILTER: bool =
    !cfg!(all(not(target_arch = "wasm32"), feature = "native"));

/// Blitz clips `background-clip: text` to the box; see [`clips_background_to_text`](crate::platform::clips_background_to_text).
pub(crate) const CLIPS_BACKGROUND_TO_TEXT: bool =
    !cfg!(all(not(target_arch = "wasm32"), feature = "native"));

/// Blitz draws every SVG `<img>` `contain`; see [`fits_svg_images`](crate::platform::fits_svg_images).
pub(crate) const FITS_SVG_IMAGES: bool =
    !cfg!(all(not(target_arch = "wasm32"), feature = "native"));

/// Blitz's `NetHandler` has no failure path; see [`fires_image_errors`](crate::platform::fires_image_errors).
pub(crate) const FIRES_IMAGE_ERRORS: bool =
    !cfg!(all(not(target_arch = "wasm32"), feature = "native"));

/// Blitz draws no `placeholder`; see [`draws_placeholders`](crate::platform::draws_placeholders).
pub(crate) const DRAWS_PLACEHOLDERS: bool =
    !cfg!(all(not(target_arch = "wasm32"), feature = "native"));

/// Blitz has no `contenteditable`; see [`edits_rich_text`](crate::platform::edits_rich_text).
pub(crate) const EDITS_RICH_TEXT: bool =
    !cfg!(all(not(target_arch = "wasm32"), feature = "native"));

/// Only Blitz marks libero's own placeholders - see
/// [`placeholder_drawn`](crate::platform::placeholder_drawn).
pub(crate) fn placeholder_drawn() {
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    blitz::placeholder_drawn();
}

/// Blitz paints only a text run's innermost element's background; see [`paints_outer_inline_backgrounds`](crate::platform::paints_outer_inline_backgrounds).
pub(crate) const PAINTS_OUTER_INLINE_BACKGROUNDS: bool =
    !cfg!(all(not(target_arch = "wasm32"), feature = "native"));

/// Blitz aligns `start` left under `rtl`; see [`aligns_logical_text`](crate::platform::aligns_logical_text).
pub(crate) const ALIGNS_LOGICAL_TEXT: bool =
    !cfg!(all(not(target_arch = "wasm32"), feature = "native"));

/// Blitz lays a legend out as a flex item; see [`lifts_legends`](crate::platform::lifts_legends).
pub(crate) const LIFTS_LEGENDS: bool = !cfg!(all(not(target_arch = "wasm32"), feature = "native"));

/// Blitz paints raw form controls white; see [`colors_form_controls`](crate::platform::colors_form_controls).
pub(crate) const COLORS_FORM_CONTROLS: bool =
    !cfg!(all(not(target_arch = "wasm32"), feature = "native"));

/// Blitz has no `-webkit-line-clamp`; see [`clamps_lines`](crate::platform::clamps_lines).
pub(crate) const CLAMPS_LINES: bool = !cfg!(all(not(target_arch = "wasm32"), feature = "native"));

/// Blitz drops an inline box's side spacing; see [`spaces_inline_boxes`](crate::platform::spaces_inline_boxes).
pub(crate) const SPACES_INLINE_BOXES: bool =
    !cfg!(all(not(target_arch = "wasm32"), feature = "native"));

pub(crate) fn document() -> Option<&'static dyn DocumentApi> {
    #[cfg(target_arch = "wasm32")]
    return web::document();
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::document();
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::document();
}

/// Only the web reads it - see [`root_padding_right`](crate::platform::root_padding_right).
pub(crate) fn root_padding_right() -> Option<f64> {
    #[cfg(target_arch = "wasm32")]
    return web::root_padding_right();
    #[cfg(not(target_arch = "wasm32"))]
    return None;
}

/// See [`visible_band`](crate::platform::visible_band).
pub(crate) fn visible_band() -> super::Read<super::VisibleBand> {
    #[cfg(target_arch = "wasm32")]
    return Box::pin(std::future::ready(Ok(web::visible_band())));
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return Box::pin(std::future::ready(Ok(super::VisibleBand::WHOLE)));
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::visible_band();
}

/// See [`color_scheme`](fn@crate::platform::color_scheme).
pub(crate) fn color_scheme() -> Option<&'static dyn ColorSchemeApi> {
    #[cfg(target_arch = "wasm32")]
    return web::color_scheme();
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::color_scheme();
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::color_scheme();
}

/// The web, a WebView and Blitz (through stylo) answer media queries; a server gets `None`.
pub(crate) fn media_query() -> Option<&'static dyn MediaQueryApi> {
    #[cfg(target_arch = "wasm32")]
    return web::media_query();
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::media_query();
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::media_query();
}

/// Only the web: the server's hydration data script ran before the app.
pub(crate) fn hydrating() -> bool {
    #[cfg(target_arch = "wasm32")]
    return web::hydrating();
    #[cfg(not(target_arch = "wasm32"))]
    return false;
}

/// Cmd on Apple platforms, read from the browser's platform on the web.
pub(crate) fn mod_is_meta() -> bool {
    #[cfg(target_arch = "wasm32")]
    return web::mod_is_meta();
    #[cfg(not(target_arch = "wasm32"))]
    return cfg!(any(target_os = "macos", target_os = "ios"));
}

/// The web, Blitz and a WebView report a scroll; a server gets `None`.
pub(crate) fn scroll() -> Option<&'static dyn ScrollApi> {
    #[cfg(target_arch = "wasm32")]
    return web::scroll();
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::scroll();
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::scroll();
}

/// See [`on_viewport_resize`](crate::platform::scroll::on_viewport_resize).
pub(crate) fn on_viewport_resize(callback: Box<dyn Fn()>) -> Option<Box<dyn ScrollSubscription>> {
    #[cfg(target_arch = "wasm32")]
    return web::on_viewport_resize(callback);
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::on_viewport_resize(callback);
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::on_viewport_resize(callback);
}

/// See [`hold_edge_pan`](crate::platform::scroll::hold_edge_pan).
pub(crate) fn hold_edge_pan(
    band: crate::platform::scroll::EdgeBand,
    swiped: crate::platform::scroll::LostSwipe,
    verdict: crate::platform::scroll::PressVerdict,
) -> Option<Box<dyn ScrollSubscription>> {
    #[cfg(target_arch = "wasm32")]
    return web::hold_edge_pan(band, swiped, verdict);
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return {
        let _ = (band, swiped, verdict);
        None
    };
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::hold_edge_pan(band, swiped, verdict);
}

/// See [`hold_sheet_pan`](crate::platform::scroll::hold_sheet_pan).
pub(crate) fn hold_sheet_pan(
    id: u64,
    report: Box<dyn Fn(crate::platform::scroll::SheetPan)>,
) -> Option<Box<dyn ScrollSubscription>> {
    #[cfg(target_arch = "wasm32")]
    return web::hold_sheet_pan(id, report);
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return {
        let _ = (id, report);
        None
    };
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::hold_sheet_pan(id, report);
}

/// See [`swipe_press`](crate::platform::scroll::swipe_press).
pub(crate) fn swipe_press(
    press: &dioxus::prelude::PointerEvent,
    id: u64,
) -> Option<crate::platform::scroll::SwipePress> {
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return Some(blitz::swipe_press(press, id));
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    return {
        let _ = (press, id);
        None
    };
}

/// See [`refuses_edge_swipe`](crate::platform::scroll::refuses_edge_swipe).
pub(crate) fn refuses_edge_swipe(press: &dioxus::prelude::PointerEvent, left: bool) -> bool {
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::refuses_edge_swipe(press, left);
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    return {
        let _ = (press, left);
        false
    };
}

/// `scrollIntoView`'s `nearest`, vertically: how far a view spanning
/// `view_top..view_bottom` has to scroll to show `top..bottom`, `None` if it
/// already shows it. A box taller than the view aligns its top.
#[cfg_attr(not(any(target_arch = "wasm32", feature = "native")), allow(dead_code))]
fn nearest_scroll(top: f64, bottom: f64, view_top: f64, view_bottom: f64) -> Option<f64> {
    if top < view_top || bottom - top > view_bottom - view_top {
        Some(top - view_top)
    } else if bottom > view_bottom {
        Some(bottom - view_bottom)
    } else {
        None
    }
}

/// `setTimeout` on the web, [`thread`]'s sleeping thread on every other renderer.
pub(crate) fn timer() -> Option<&'static dyn TimerApi> {
    #[cfg(target_arch = "wasm32")]
    return web::timer();
    #[cfg(not(target_arch = "wasm32"))]
    return thread::timer();
}

/// The web listens on the window; Blitz hears a press bubble out of the app to
/// `blitz::Listener`, a WebView at the window over eval. A server has none.
pub(crate) fn keyboard() -> Option<&'static dyn KeyboardApi> {
    #[cfg(target_arch = "wasm32")]
    return web::keyboard();
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::keyboard();
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::keyboard();
}

/// Only a WebView - see [`claim_escape`](crate::platform::claim_escape).
pub(crate) fn claim_escape(open: bool) {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    webview::claim_escape(open);
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    let _ = open;
}

/// Only Blitz moves focus without a focus event - see
/// [`silent_focus`](crate::platform::silent_focus).
pub(crate) fn silent_focus() -> Option<&'static dyn SilentFocusApi> {
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::silent_focus();
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    return None;
}

/// Only a WebView - see [`press`](fn@crate::platform::press).
pub(crate) fn press() -> Option<&'static dyn PressApi> {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::press();
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    return None;
}

/// Only Blitz blurs for a press that cancelled its `mousedown` - see
/// [`blur_counts`](crate::platform::blur_counts).
pub(crate) fn press_kept_focus() -> bool {
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::press_kept_focus();
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    return false;
}

/// Only Blitz moves focus after a press's click - see [`input_serial`](crate::platform::input_serial).
pub(crate) fn input_serial() -> Option<u64> {
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return Some(blitz::input_serial());
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    return None;
}

/// Only Blitz rewrites them - see [`focus_selectors`](crate::platform::focus_selectors).
pub(crate) fn focus_selectors(css: &str) -> std::borrow::Cow<'_, str> {
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::focus_selectors(css);
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    return std::borrow::Cow::Borrowed(css);
}

/// Only Blitz reads them - see [`scroll_padding_properties`](crate::platform::scroll_padding_properties).
pub(crate) fn scroll_padding_properties() -> Option<&'static str> {
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return Some(blitz::scroll_padding_properties());
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    return None;
}

/// The web reads the `web_sys` event, a WebView its IPC payload; Blitz and a
/// server answer `None`. See [`transition_property`](crate::platform::transition_property).
pub(crate) fn transition_property(event: &Event<TransitionData>) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    return web::transition_property(event);
    #[cfg(not(target_arch = "wasm32"))]
    return {
        use dioxus::html::{HasTransitionData, SerializedTransitionData};
        event
            .downcast::<SerializedTransitionData>()
            .map(HasTransitionData::property_name)
    };
}

/// Only the web reads the target - see
/// [`transition_from_descendant`](crate::platform::transition_from_descendant).
pub(crate) fn transition_from_descendant(event: &Event<TransitionData>) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = event;
    #[cfg(target_arch = "wasm32")]
    return web::transition_from_descendant(event);
    #[cfg(not(target_arch = "wasm32"))]
    return false;
}

/// Only the web can say - see [`focus_visible`](crate::platform::focus_visible).
pub(crate) fn focus_visible(event: &Event<FocusData>) -> Option<bool> {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = event;
    #[cfg(target_arch = "wasm32")]
    return web::focus_visible(event);
    #[cfg(not(target_arch = "wasm32"))]
    return None;
}

/// Only the web has a document key listener that can take a press ahead of
/// the element handlers - see [`key_taken`](crate::platform::key_taken).
pub(crate) fn key_taken(event: &Event<KeyboardData>) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = event;
    #[cfg(target_arch = "wasm32")]
    return web::key_taken(event);
    #[cfg(not(target_arch = "wasm32"))]
    return false;
}

/// The web reads the event's target; Blitz the focused node, where it sends a
/// key press, and a WebView its mirror of it - see [`typing_target`](crate::platform::typing_target).
pub(crate) fn typing_target(event: &Event<KeyboardData>) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = event;
    #[cfg(target_arch = "wasm32")]
    return web::typing_target(event);
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::typing_target();
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::typing_target();
}

/// Only a WebView has a mirror to read - see [`focused_tag`](crate::platform::focused_tag).
pub(crate) fn focused_tag() -> Option<String> {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::focused_tag();
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    return None;
}

/// As [`typing_target`] - see [`arrow_target`](crate::platform::arrow_target).
pub(crate) fn arrow_target(event: &Event<KeyboardData>) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = event;
    #[cfg(target_arch = "wasm32")]
    return web::arrow_target(event);
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::arrow_target();
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::arrow_target();
}

/// As [`typing_target`] - see [`caret_edges`](crate::platform::caret_edges).
pub(crate) fn caret_edges(event: &Event<KeyboardData>) -> Option<(bool, bool)> {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = event;
    #[cfg(target_arch = "wasm32")]
    return web::caret_edges(event);
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::caret_edges();
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::caret_edges();
}

/// As [`typing_target`] - see [`rtl_target`](crate::platform::rtl_target).
pub(crate) fn rtl_target(event: &Event<KeyboardData>) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = event;
    #[cfg(target_arch = "wasm32")]
    return web::rtl_target(event);
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::rtl_target();
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::rtl_target();
}

/// Only a WebView - see [`focus_selector`](crate::platform::focus_selector).
pub(crate) fn focus_selector(selector: &str) -> Result<(), super::PlatformError> {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::focus_selector(selector);
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    return {
        let _ = selector;
        Err(super::PlatformError::Unsupported)
    };
}

/// Only a WebView - see [`reset_selector`](crate::platform::reset_selector).
pub(crate) fn reset_selector(selector: &str) -> Result<(), super::PlatformError> {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::reset_selector(selector);
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    return {
        let _ = selector;
        Err(super::PlatformError::Unsupported)
    };
}

/// Only a WebView - see [`focus_closest_of_focused`](crate::platform::focus_closest_of_focused).
pub(crate) fn focus_closest_of_focused(
    focused: &str,
    ancestor: &str,
) -> Result<(), super::PlatformError> {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::focus_closest_of_focused(focused, ancestor);
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    return {
        let _ = (focused, ancestor);
        Err(super::PlatformError::Unsupported)
    };
}

/// Only a WebView - see [`click_selector`](crate::platform::click_selector).
pub(crate) fn click_selector(selector: &str) -> Result<(), super::PlatformError> {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::click_selector(selector);
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    return {
        let _ = selector;
        Err(super::PlatformError::Unsupported)
    };
}

/// Only a WebView - see [`focus_tab_from`](crate::platform::focus_tab_from).
pub(crate) fn focus_tab_from(selector: &str, backwards: bool) -> Result<(), super::PlatformError> {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::focus_tab_from(selector, backwards);
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    return {
        let _ = (selector, backwards);
        Err(super::PlatformError::Unsupported)
    };
}

/// Only a WebView - see [`focus_tab_within`](crate::platform::focus_tab_within).
pub(crate) fn focus_tab_within(
    root: &str,
    exit: &str,
    backwards: bool,
) -> Result<(), super::PlatformError> {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::focus_tab_within(root, exit, backwards);
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    return {
        let _ = (root, exit, backwards);
        Err(super::PlatformError::Unsupported)
    };
}

/// See [`mounted_by_selector`](crate::platform::mounted_by_selector).
pub(crate) fn mounted_by_selector(selector: &str) -> Option<Rc<MountedData>> {
    #[cfg(target_arch = "wasm32")]
    return web::mounted_by_selector(selector);
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::mounted_by_selector(selector);
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::mounted_by_selector(selector);
}

/// Only a WebView - see [`focus_first_of`](crate::platform::focus_first_of).
pub(crate) fn focus_first_of(selectors: &[String]) -> Result<(), super::PlatformError> {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::focus_first_of(selectors);
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    return {
        let _ = selectors;
        Err(super::PlatformError::Unsupported)
    };
}

/// Only a WebView - see [`focus_among`](crate::platform::focus_among).
pub(crate) fn focus_among(
    attr: &str,
    values: &[String],
    to: super::FocusStep,
) -> Result<(), super::PlatformError> {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::focus_among(attr, values, to);
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    return {
        let _ = (attr, values, to);
        Err(super::PlatformError::Unsupported)
    };
}

/// Only a WebView - see [`focused_attribute`](crate::platform::focused_attribute).
pub(crate) fn focused_attribute(attr: &str) -> super::Read<Option<String>> {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::focused_attribute(attr);
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    return {
        let _ = attr;
        Box::pin(std::future::ready(Err(super::PlatformError::Unsupported)))
    };
}

/// Only a WebView - see [`keep_focused`](crate::platform::keep_focused).
pub(crate) fn keep_focused(selectors: &[String]) -> Option<u64> {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::keep_focused(selectors);
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    {
        let _ = selectors;
        None
    }
}

/// Only a WebView - see [`focus_kept`](crate::platform::focus_kept).
pub(crate) fn focus_kept(token: u64) {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    webview::focus_kept(token);
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    let _ = token;
}

/// Only the WebView - see [`watch_back`](crate::platform::watch_back).
#[cfg(target_os = "android")]
pub(crate) fn watch_back(onback: impl Fn(bool) + 'static) -> bool {
    #[cfg(not(feature = "native"))]
    return webview::watch_back(onback);
    #[cfg(feature = "native")]
    return {
        let _ = onback;
        false
    };
}

/// Only the WebView - see [`back_entries`](crate::platform::back_entries).
#[cfg(target_os = "android")]
pub(crate) fn back_entries(count: usize) {
    #[cfg(not(feature = "native"))]
    webview::back_entries(count);
    #[cfg(feature = "native")]
    let _ = count;
}

/// Only a WebView on a phone - see [`soft_keyboard_app`](crate::platform::soft_keyboard_app).
pub(crate) fn soft_keyboard_app() -> bool {
    #[cfg(all(
        not(target_arch = "wasm32"),
        not(feature = "native"),
        any(target_os = "android", target_os = "ios")
    ))]
    return webview::runs_scripts();
    #[cfg(not(all(
        not(target_arch = "wasm32"),
        not(feature = "native"),
        any(target_os = "android", target_os = "ios")
    )))]
    return false;
}

/// The web reads the click's target, Blitz the press `blitz::Listener` hit -
/// see [`nested_interactive`](crate::platform::nested_interactive).
pub(crate) fn nested_interactive(event: &Event<MouseData>, boundary: &str) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = event;
    #[cfg(target_arch = "wasm32")]
    return web::nested_interactive(event, boundary);
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::nested_interactive(boundary);
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return {
        let _ = boundary;
        false
    };
}

/// [`nested_interactive`] for a pointer press - see
/// [`nested_interactive_pointer`](crate::platform::nested_interactive_pointer).
pub(crate) fn nested_interactive_pointer(event: &Event<PointerData>, boundary: &str) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = event;
    #[cfg(target_arch = "wasm32")]
    return web::nested_interactive_pointer(event, boundary);
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::nested_interactive(boundary);
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return {
        let _ = boundary;
        false
    };
}

/// Only Blitz needs it: its editor ignores `maxlength` - see
/// [`fit_max_length`](crate::platform::fit_max_length).
#[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
pub(crate) fn fit_pasted(value: String) -> String {
    blitz::fit_pasted(value)
}

/// Blitz, which has no pointer capture, and a WebView, whose handles reach no
/// element - see [`follow_pointer`](crate::platform::follow_pointer).
pub(crate) fn follow_pointer(
    event: &Event<PointerData>,
    capture: &Rc<MountedData>,
    onmove: Callback<Event<PointerData>>,
    onup: Callback<Event<PointerData>>,
    oncancel: Callback<Event<PointerData>>,
) {
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    blitz::follow_pointer(event, capture, onmove, onup, oncancel);
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    {
        let _ = (capture, onmove, onup, oncancel);
        webview::follow_pointer(event);
    }
    #[cfg(target_arch = "wasm32")]
    let _ = (event, capture, onmove, onup, oncancel);
}

/// Only a WebView watches the page for it - see
/// [`on_pointer_release`](crate::platform::on_pointer_release).
pub(crate) fn on_pointer_release(pointer_id: i32, onrelease: Callback<()>) {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    webview::on_pointer_release(pointer_id, onrelease);
    #[cfg(any(target_arch = "wasm32", feature = "native"))]
    let _ = (pointer_id, onrelease);
}

/// See [`swallow_outside_clicks`](crate::platform::swallow_outside_clicks).
pub(crate) fn swallow_outside_clicks(
    media: &str,
    outside: crate::platform::OutsidePress,
    onswallow: std::rc::Rc<dyn Fn()>,
    kept: Option<u64>,
) -> Option<Box<dyn crate::platform::PressSubscription>> {
    #[cfg(target_arch = "wasm32")]
    return {
        let _ = kept;
        web::swallow_outside_clicks(media, outside, onswallow)
    };
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return {
        let _ = kept;
        blitz::swallow_outside_clicks(media, outside, onswallow)
    };
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return {
        let _ = outside;
        webview::swallow_outside_clicks(media, onswallow, kept)
    };
}

/// Only the web can see a click's target today - see
/// [`padding_press`](crate::platform::padding_press).
pub(crate) fn padding_press(
    event: &Event<MouseData>,
    boundary: &str,
) -> Option<Box<dyn ElementApi>> {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (event, boundary);
    #[cfg(target_arch = "wasm32")]
    return web::padding_press(event, boundary);
    #[cfg(not(target_arch = "wasm32"))]
    return None;
}

/// The web reads the event's `relatedTarget`, Blitz the move libero armed - see
/// [`focus_entered_from`](crate::platform::focus_entered_from).
pub(crate) fn focus_entered_from(
    event: &Event<FocusData>,
    boundary: &str,
) -> Option<Option<Box<dyn ElementApi>>> {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (event, boundary);
    #[cfg(target_arch = "wasm32")]
    return web::focus_entered_from(event, boundary);
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::focus_entered_from(boundary);
    #[cfg(not(any(target_arch = "wasm32", feature = "native")))]
    return None;
}

/// Only the web can see a focus event's `relatedTarget` - see
/// [`focus_left`](crate::platform::focus_left).
pub(crate) fn focus_left(event: &Event<FocusData>, element: &Rc<MountedData>) -> Option<bool> {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (event, element);
    #[cfg(target_arch = "wasm32")]
    return web::focus_left(event, element);
    #[cfg(not(target_arch = "wasm32"))]
    return None;
}

/// Off the web - see [`focus_lands_in`](crate::platform::focus_lands_in).
pub(crate) fn focus_lands_in(boundary: &str) -> super::Read<bool> {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::focus_lands_in(boundary);
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return Box::pin(std::future::ready(Ok(blitz::focus_lands_in(boundary))));
    #[cfg(target_arch = "wasm32")]
    return {
        let _ = boundary;
        Box::pin(std::future::ready(Err(super::PlatformError::Unsupported)))
    };
}

/// The web reads a press's target, Blitz hit-tests it - see
/// [`focus_pressed`](crate::platform::focus_pressed).
pub(crate) fn focus_pressed(event: &Event<PointerData>, within: &Rc<MountedData>) {
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    let _ = (event, within);
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    blitz::focus_pressed(event, within);
    #[cfg(target_arch = "wasm32")]
    web::focus_pressed(event, within);
}

/// Only Blitz moves focus from the click - see [`click_stopped`](crate::platform::click_stopped).
pub(crate) fn click_stopped() {
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    blitz::click_stopped();
}

/// Only the web has `:focus-visible` - see [`focus_ring_shown`](crate::platform::focus_ring_shown).
pub(crate) fn focus_ring_shown() -> Option<bool> {
    #[cfg(target_arch = "wasm32")]
    return web::focus_ring_shown();
    #[cfg(not(target_arch = "wasm32"))]
    return None;
}

/// Only the web takes `focusVisible` - see [`focus_without_ring`](crate::platform::focus_without_ring).
pub(crate) fn focus_without_ring(mounted: &Rc<MountedData>) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = mounted;
    #[cfg(target_arch = "wasm32")]
    return web::focus_without_ring(mounted);
    #[cfg(not(target_arch = "wasm32"))]
    return false;
}

/// Only the web takes `focusVisible` - see
/// [`focus_press_without_ring`](crate::platform::focus_press_without_ring).
pub(crate) fn focus_press_without_ring(mounted: &Rc<MountedData>) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = mounted;
    #[cfg(target_arch = "wasm32")]
    return web::focus_press_without_ring(mounted);
    #[cfg(not(target_arch = "wasm32"))]
    return false;
}

/// Only the web takes `focusVisible` - see
/// [`focus_selector_without_ring`](crate::platform::focus_selector_without_ring).
pub(crate) fn focus_selector_without_ring(selector: &str) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = selector;
    #[cfg(target_arch = "wasm32")]
    return web::focus_selector_without_ring(selector);
    #[cfg(not(target_arch = "wasm32"))]
    return false;
}

/// Only Blitz fires no `submit` - see
/// `emulates_submit` in `platform`.
pub(crate) fn emulates_submit() -> bool {
    cfg!(all(not(target_arch = "wasm32"), feature = "native"))
}

pub(crate) fn activated_submitter(form: &Rc<MountedData>) -> bool {
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    let _ = form;
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::activated_submitter(form);
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    return false;
}

pub(crate) fn activated_resetter(form: &Rc<MountedData>) -> bool {
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    let _ = form;
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::activated_resetter(form);
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    return false;
}

pub(crate) fn implicit_submission(form: &Rc<MountedData>) -> bool {
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    let _ = form;
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::implicit_submission(form);
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    return false;
}

pub(crate) fn form_values(form: &Rc<MountedData>) -> Vec<(String, dioxus::html::FormValue)> {
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    let _ = form;
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::form_values(form);
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    return Vec::new();
}

/// Only Blitz renders with its document borrowed - see
/// [`when_free`](crate::platform::when_free).
pub(crate) fn when_free(run: Box<dyn FnOnce()>) {
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    blitz::when_free(run);
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    run();
}

/// Only Blitz lays out after effects run - see
/// [`when_laid_out`](crate::platform::when_laid_out).
pub(crate) fn when_laid_out(run: Box<dyn FnOnce()>) {
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    blitz::when_laid_out(run);
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    run();
}

/// Only Blitz waits longer for each retry - see
/// [`when_laid_out_retry`](crate::platform::when_laid_out_retry).
pub(crate) fn when_laid_out_retry(failed: u8, run: Box<dyn FnOnce()>) {
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    blitz::when_laid_out_retry(failed, run);
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    {
        let _ = failed;
        run();
    }
}

/// Only Blitz waits - see [`awaits_layout`](crate::platform::awaits_layout).
pub(crate) fn awaits_layout() -> bool {
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return blitz::awaits_layout();
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "native")))]
    false
}

#[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
pub(crate) fn reveal(doc: &mut blitz_dom::BaseDocument, node_id: dioxus_native_dom::NodeId) {
    blitz::reveal(doc, node_id);
}

#[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
pub(crate) fn watch_focus(doc: &blitz_dom::BaseDocument) {
    blitz::watch_focus(doc);
}

/// Only Blitz's stylo lacks the accessibility media features - see
/// [`answers_a11y_media`](crate::platform::answers_a11y_media).
pub(crate) const ANSWERS_A11Y_MEDIA: bool =
    cfg!(all(not(target_arch = "wasm32"), feature = "native"));

/// The web's and a WebView's `matchMedia`; for Blitz the desktop portal on Linux
/// and the system settings on Windows and macOS.
pub(crate) fn a11y_media() -> Option<&'static dyn A11yMediaApi> {
    #[cfg(target_arch = "wasm32")]
    return web::a11y_media();
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::a11y_media();
    #[cfg(all(target_os = "linux", feature = "native"))]
    return portal::a11y_media();
    #[cfg(all(any(target_os = "windows", target_os = "macos"), feature = "native"))]
    return os_a11y::a11y_media();
    #[cfg(all(
        not(any(target_os = "linux", target_os = "windows", target_os = "macos")),
        feature = "native"
    ))]
    return None;
}

/// The web and a WebView read the media query - see
/// [`prefers_reduced_motion`](crate::platform::prefers_reduced_motion).
pub(crate) fn prefers_reduced_motion() -> bool {
    #[cfg(target_arch = "wasm32")]
    return web::prefers_reduced_motion();
    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native")))]
    return webview::prefers_reduced_motion();
    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    return false;
}

#[cfg(test)]
mod tests {
    use super::nearest_scroll;

    #[test]
    fn nearest_scroll_moves_the_out_of_view_edge_only() {
        assert_eq!(nearest_scroll(20.0, 40.0, 0.0, 100.0), None);
        assert_eq!(nearest_scroll(120.0, 140.0, 0.0, 100.0), Some(40.0));
        assert_eq!(nearest_scroll(-30.0, -10.0, 0.0, 100.0), Some(-30.0));
        // Taller than the view: its top.
        assert_eq!(nearest_scroll(50.0, 250.0, 0.0, 100.0), Some(50.0));
    }
}
