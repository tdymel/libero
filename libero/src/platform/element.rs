use std::{
    future::{Future, poll_fn},
    pin::Pin,
    rc::Rc,
    task::Poll,
};

use dioxus::{html::PointerId, prelude::MountedData};

use super::{PlatformError, backend};

/// Dropping it stops the callbacks: a content watch, a form's `reset`.
pub(crate) trait ContentSubscription {}

/// Calls `callback` after `mounted`'s subtree changed (nodes, text, focusability).
/// Blitz sees only scroll-size changes, within 0.5 s; a WebView finds the element by
/// `tag`, which it must carry ([`ElementHandle::attributes`](crate::hooks::ElementHandle::attributes)).
pub(crate) fn on_content_change(
    mounted: &Rc<MountedData>,
    tag: Option<u64>,
    callback: Box<dyn Fn()>,
) -> Option<Box<dyn ContentSubscription>> {
    backend::on_content_change(mounted, tag, callback)
}

/// Calls `on_reset` on each `reset` of the `<form>` owning `mounted`, and each `submit`
/// with `submits`. `None` when no form owns it, and off the web.
pub(crate) fn on_form_reset(
    mounted: &Rc<MountedData>,
    on_reset: Box<dyn Fn()>,
    submits: bool,
) -> Option<Box<dyn ContentSubscription>> {
    backend::on_form_reset(mounted, on_reset, submits)
}

/// Focuses the page's first match of `selector`, for a WebView, where no handle
/// can query (1191). `Unsupported` elsewhere: `query_selector` there can.
pub(crate) fn focus_selector(selector: &str) -> Result<(), PlatformError> {
    backend::focus_selector(selector)
}

/// Resets the page's first `<form>` matching `selector` as [`ElementApi::reset`] does, for a
/// WebView, whose handles cannot (4325). `Unsupported` elsewhere: an [`ElementApi`] there can.
pub(crate) fn reset_selector(selector: &str) -> Result<(), PlatformError> {
    backend::reset_selector(selector)
}

/// Focuses the `ancestor` closest to the focused element when that matches `focused`, for
/// a WebView, where no handle can query. `Unsupported` elsewhere.
pub(crate) fn focus_closest_of_focused(focused: &str, ancestor: &str) -> Result<(), PlatformError> {
    backend::focus_closest_of_focused(focused, ancestor)
}

/// Clicks the page's first match of `selector`, for a WebView, where no handle can
/// query or click (5). `Unsupported` elsewhere.
pub(crate) fn click_selector(selector: &str) -> Result<(), PlatformError> {
    backend::click_selector(selector)
}

/// Focuses the tab stop after (or before) the page's first match of `selector`, as Tab
/// from it would, for a WebView, where a handler's `focus()` lands after Tab's own move.
/// `Unsupported` elsewhere.
pub(crate) fn focus_tab_from(selector: &str, backwards: bool) -> Result<(), PlatformError> {
    backend::focus_tab_from(selector, backwards)
}

/// Moves Tab among the stops inside `root`'s match and out past its ends through `exit`'s,
/// for a WebView, where Tab's own move lands before a handler's `focus()`. `Unsupported` elsewhere.
pub(crate) fn focus_tab_within(
    root: &str,
    exit: &str,
    backwards: bool,
) -> Result<(), PlatformError> {
    backend::focus_tab_within(root, exit, backwards)
}

/// The document's first match of `selector`, backed as a mounted element is. A WebView's
/// looks the match up again on every call; `None` on a server.
pub(crate) fn mounted_by_selector(selector: &str) -> Option<Rc<MountedData>> {
    backend::mounted_by_selector(selector)
}

/// Focuses the first match of the first of `selectors` whose match takes focus, for a
/// WebView, where no handle can query (959). `Unsupported` elsewhere.
pub(crate) fn focus_first_of(selectors: &[String]) -> Result<(), PlatformError> {
    backend::focus_first_of(selectors)
}

/// Where [`focus_among`] moves focus.
#[derive(Clone, Copy)]
#[cfg_attr(any(target_arch = "wasm32", feature = "native"), allow(dead_code))]
pub(crate) enum FocusStep {
    /// `by` places from the focused one; `wrap` past the ends, else it stops there.
    By {
        by: isize,
        wrap: bool,
    },
    First,
    Last,
}

/// Moves focus among the page's `[attr]` elements valued in `values`, in DOM
/// order, for a WebView, where no handle can query (1191). `Unsupported` elsewhere.
pub(crate) fn focus_among(
    attr: &str,
    values: &[String],
    to: FocusStep,
) -> Result<(), PlatformError> {
    backend::focus_among(attr, values, to)
}

/// The focused element's own or nearest ancestor's `attr`, for a WebView, which
/// reads no attribute in a handler. `Unsupported` elsewhere.
pub(crate) fn focused_attribute(attr: &str) -> super::Read<Option<String>> {
    backend::focused_attribute(attr)
}

/// Keeps the focused element page-side, for a WebView, whose `DocumentApi` names
/// no active element. `None` elsewhere. [`focus_kept`] focuses it.
/// With focus on the page itself, keeps `selectors`, whose first element [`focus_kept`] focuses.
pub(crate) fn keep_focused(selectors: &[String]) -> Option<u64> {
    backend::keep_focused(selectors)
}

/// Focuses what [`keep_focused`] kept under `token`, once.
pub(crate) fn focus_kept(token: u64) {
    backend::focus_kept(token);
}

/// The live text of `mounted`, an `<input>` or `<textarea>`. Web only, else `None`.
pub(crate) fn input_value(mounted: &Rc<MountedData>) -> Option<String> {
    backend::input_value(mounted)
}

/// Whether `mounted`, an `<img>`, already finished with no picture: a server-rendered one
/// fails before hydration attaches `onerror`. Web only, else `false`.
pub(crate) fn load_failed(mounted: &Rc<MountedData>) -> bool {
    backend::load_failed(mounted)
}

/// Loads `src` into a fresh image and calls `on_error` if that fails, for an SVG whose own
/// `<img>` cannot be told empty from failed. Web only, else `None`; dropping it stops it.
pub(crate) fn on_image_error(
    src: &str,
    on_error: Box<dyn Fn()>,
) -> Option<Box<dyn ContentSubscription>> {
    backend::on_image_error(src, on_error)
}

/// Whether `mounted` lays out right to left: its computed `direction`, which
/// `dir="rtl"` on it or an ancestor sets. `false` where the renderer cannot say.
pub(crate) fn is_rtl(mounted: &Rc<MountedData>) -> bool {
    backend::is_rtl(mounted)
}

/// [`is_rtl`] for a WebView, by the tag a `use_element` handle puts on its element: the
/// page's last report, `false` before it. `false` elsewhere.
pub(crate) fn is_rtl_by_tag(tag: u64) -> bool {
    backend::is_rtl_by_tag(tag)
}

/// Reads the direction of the element tagged `tag` into [`is_rtl_by_tag`]'s mirror, on a WebView.
pub(crate) fn read_rtl_tag(tag: u64) {
    backend::read_rtl_tag(tag);
}

/// Drops `tag` from [`is_rtl_by_tag`]'s mirror, once its handle is gone.
pub(crate) fn forget_rtl_tag(tag: u64) {
    backend::forget_rtl_tag(tag);
}

/// Makes [`is_rtl_by_tag`] answer for `tag` as for `source`, for a handle following another.
pub(crate) fn alias_rtl_tag(tag: u64, source: u64) {
    backend::alias_rtl_tag(tag, source);
}

/// Whether [`ElementApi::set_indeterminate`] works: on the web and a WebView that runs scripts.
pub(crate) fn sets_indeterminate() -> bool {
    cfg!(target_arch = "wasm32") || backend::observes_by_tag()
}

/// Blitz's `scroll_into_view` reads this (one `px`/`rem` length) since stylo
/// does not parse `scroll-margin`. Set it beside `scroll-margin`.
pub(crate) const SCROLL_MARGIN_VAR: &str = "--lsx-scroll-margin";

/// [`SCROLL_MARGIN_VAR`] for the bottom only, beside `scroll-margin-bottom`;
/// set, it overrides the bottom side (todo 1659).
pub(crate) const SCROLL_MARGIN_BOTTOM_VAR: &str = "--lsx-scroll-margin-bottom";

/// A scroller's `scroll-padding` per side (top, right, bottom, left) for Blitz,
/// whose stylo lacks the property: set them beside it.
pub(crate) const SCROLL_PADDING_VARS: [&str; 4] = [
    SCROLL_PADDING_TOP_VAR,
    SCROLL_PADDING_RIGHT_VAR,
    SCROLL_PADDING_BOTTOM_VAR,
    SCROLL_PADDING_LEFT_VAR,
];

pub(crate) const SCROLL_PADDING_TOP_VAR: &str = "--lsx-scroll-padding-top";
pub(crate) const SCROLL_PADDING_RIGHT_VAR: &str = "--lsx-scroll-padding-right";
pub(crate) const SCROLL_PADDING_BOTTOM_VAR: &str = "--lsx-scroll-padding-bottom";
pub(crate) const SCROLL_PADDING_LEFT_VAR: &str = "--lsx-scroll-padding-left";

/// [`SCROLL_PADDING_VARS`] registered with `inherits: false`, as `scroll-padding` does not
/// inherit; Blitz's stylo honours `@property`. `None` off Blitz, where nothing reads them.
pub(crate) fn scroll_padding_properties() -> Option<&'static str> {
    backend::scroll_padding_properties()
}

/// An element's rendered pixel size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dimensions {
    pub width: f64,
    pub height: f64,
}

/// A read that has to reach the platform: resolved at once on the web and Blitz,
/// a round-trip through a WebView.
///
/// Start the read in the event handler, await it anywhere: under Blitz a read
/// made inside a `spawn` fails, the document is locked while tasks drain.
pub type Read<T> = Pin<Box<dyn Future<Output = Result<T, PlatformError>>>>;

/// Awaits every future at once: a WebView read starts only when polled, so
/// awaiting many one by one costs a round-trip each (todo 2018).
pub(crate) async fn join_all<F: Future>(futures: impl IntoIterator<Item = F>) -> Vec<F::Output> {
    let mut futures: Vec<_> = futures.into_iter().map(Box::pin).collect();
    let mut outs: Vec<Option<F::Output>> = futures.iter().map(|_| None).collect();
    poll_fn(|cx| {
        let mut done = true;
        let slots = futures.iter_mut().zip(outs.iter_mut());
        for (future, out) in slots.filter(|(_, out)| out.is_none()) {
            match future.as_mut().poll(cx) {
                Poll::Ready(value) => *out = Some(value),
                Poll::Pending => done = false,
            }
        }
        if done { Poll::Ready(()) } else { Poll::Pending }
    })
    .await;
    outs.into_iter().flatten().collect()
}

/// [`join_all`] for two futures of different outputs.
pub(crate) async fn join<A: Future, B: Future>(a: A, b: B) -> (A::Output, B::Output) {
    let (mut a, mut b) = (Box::pin(a), Box::pin(b));
    let (mut left, mut right) = (None, None);
    poll_fn(|cx| {
        if left.is_none()
            && let Poll::Ready(value) = a.as_mut().poll(cx)
        {
            left = Some(value);
        }
        if right.is_none()
            && let Poll::Ready(value) = b.as_mut().poll(cx)
        {
            right = Some(value);
        }
        if left.is_some()
            && right.is_some()
            && let Some(both) = left.take().zip(right.take())
        {
            return Poll::Ready(both);
        }
        Poll::Pending
    })
    .await
}

/// One element, reached through [`use_element`](crate::hooks::use_element) or a
/// scoped query, never stored. What a renderer can't serve is `Unsupported`.
///
/// ```
/// # use libero::platform::{ElementApi, PlatformError};
/// # async fn f(element: &dyn ElementApi) -> Result<(), PlatformError> {
/// let size = element.dimensions().await?;
/// element.focus()?;
/// # let _ = size;
/// # Ok(())
/// # }
/// ```
pub trait ElementApi {
    // Commands stay synchronous, so a renderer that only queues still honours them.
    fn focus(&self) -> Result<(), PlatformError>;

    /// Focus after a pointer press: no scroll and no focus ring where the renderer can;
    /// otherwise [`focus`](Self::focus).
    ///
    /// ```
    /// # use libero::platform::{ElementApi, PlatformError};
    /// # fn f(element: &dyn ElementApi) -> Result<(), PlatformError> {
    /// element.focus_after_press()?;
    /// # Ok(())
    /// # }
    /// ```
    fn focus_after_press(&self) -> Result<(), PlatformError> {
        self.focus()
    }

    fn blur(&self) -> Result<(), PlatformError>;
    fn click(&self) -> Result<(), PlatformError>;

    /// A `<form>`'s reset: every control back to its default, except one marked
    /// `data-controlled`, which keeps what it showed.
    fn reset(&self) -> Result<(), PlatformError>;

    /// Submits a `<form>` as its submit button would, so `onsubmit` fires with
    /// a real event. Web only.
    fn request_submit(&self) -> Result<(), PlatformError>;

    /// Whether this is the currently focused element.
    fn is_focused(&self) -> bool;

    /// Whether this node is still in the document (`isConnected`). Synchronous,
    /// for a closing handler; a renderer that cannot tell answers `true`.
    fn is_connected(&self) -> bool;

    /// This element's rendered pixel size.
    fn dimensions(&self) -> Read<Dimensions>;

    /// Top-left corner in client (viewport) coordinates.
    fn client_offset(&self) -> Read<(f64, f64)>;

    /// The padding box less its scrollbars (`clientWidth`/`clientHeight`), what a
    /// scroll offset moves over. `Unsupported` on a WebView.
    fn client_size(&self) -> Read<Dimensions> {
        Box::pin(std::future::ready(Err(PlatformError::Unsupported)))
    }

    /// Total scrollable content size (`scrollWidth`/`scrollHeight`).
    fn scroll_size(&self) -> Read<Dimensions>;

    /// Current scroll offset in pixels (`scrollLeft`, `scrollTop`).
    fn scroll_offset(&self) -> Read<(f64, f64)>;

    /// An `<img>`'s intrinsic pixel size. [`PlatformError::NotFound`] until it
    /// decoded, and for a non-image.
    fn natural_size(&self) -> Read<Dimensions>;

    /// A CSS property's computed value in pixels, `None` when it is not a
    /// length (`auto`, `none`, a percentage the browser keeps as one).
    fn computed_px(&self, property: &str) -> Read<Option<f64>> {
        let _ = property;
        Box::pin(std::future::ready(Err(PlatformError::Unsupported)))
    }

    /// Sets this element's scroll offset, in pixels.
    fn scroll_to(&self, x: f64, y: f64) -> Result<(), PlatformError>;

    /// Scrolls the nearest scroller vertically just enough to show this element,
    /// like `scrollIntoView` `nearest`: that call moves Chromium's Tab start.
    fn scroll_into_view(&self, smooth: bool) -> Result<(), PlatformError>;

    /// Replaces this `<input type="file">`'s file list, so a form posts what the
    /// caller holds. Web only, through a `DataTransfer`.
    fn set_files(&self, files: &[dioxus::html::FileData]) -> Result<(), PlatformError>;

    /// Sets a checkbox `<input>`'s `indeterminate` property, the only mixed
    /// state a browser exposes for it: HTML-AAM ignores `aria-checked` there.
    fn set_indeterminate(&self, indeterminate: bool) -> Result<(), PlatformError> {
        let _ = indeterminate;
        Err(PlatformError::Unsupported)
    }

    /// Writes a text control's current value, as typing would leave it. For a
    /// control whose value prop did not change, which dioxus never writes again.
    fn set_value(&self, value: &str) -> Result<(), PlatformError> {
        let _ = value;
        Err(PlatformError::Unsupported)
    }

    /// Selects all of a text control's text, so typing replaces it. Where the
    /// renderer cannot, `Unsupported`.
    fn select(&self) -> Result<(), PlatformError> {
        Err(PlatformError::Unsupported)
    }

    /// An attribute as the markup has it (not live state), `None` when absent.
    /// Synchronous: a key handler decides before it returns.
    fn attribute(&self, name: &str) -> Result<Option<String>, PlatformError> {
        let _ = name;
        Err(PlatformError::Unsupported)
    }

    /// Whether this element matches `selector` (`Element.matches`), so a live
    /// state like `:checked` can be read. `Unsupported` on a WebView.
    fn matches(&self, selector: &str) -> Result<bool, PlatformError> {
        let _ = selector;
        Err(PlatformError::Unsupported)
    }

    /// Where a text control's selection starts (the caret), in UTF-16 units.
    /// `None` without a text selection or where the renderer cannot tell.
    fn selection_start(&self) -> Option<u32> {
        None
    }

    /// Where a text control's selection ends, in UTF-16 units; the caret's place when it selects nothing.
    fn selection_end(&self) -> Option<u32> {
        None
    }

    /// Puts a text control's caret at `at` UTF-16 units, selecting nothing. A WebView
    /// cannot: `Unsupported`.
    fn set_caret(&self, at: u32) -> Result<(), PlatformError> {
        let _ = at;
        Err(PlatformError::Unsupported)
    }

    /// The last match of `selector` before this one in document order, subtree
    /// excluded: where Shift+Tab would land without it. `Ok(None)` for none.
    fn previous_focusable(
        &self,
        selector: &str,
    ) -> Result<Option<Box<dyn ElementApi>>, PlatformError> {
        let _ = selector;
        Err(PlatformError::Unsupported)
    }

    /// Routes further events from `pointer_id` here, so a drag keeps its
    /// `pointerup`. Released automatically.
    fn set_pointer_capture(&self, pointer_id: PointerId) -> Result<(), PlatformError>;

    /// First descendant matching `selector`.
    fn query_selector(&self, selector: &str) -> Result<Box<dyn ElementApi>, PlatformError>;

    /// Every descendant matching `selector`, in DOM order.
    fn query_selector_all(&self, selector: &str)
    -> Result<Vec<Box<dyn ElementApi>>, PlatformError>;
}
