use super::backend;

/// Whether the renderer blurs behind a `backdrop-filter`. Every anyrender
/// backend Blitz ships drops it, so a `glass` surface stays opaque there.
pub(crate) fn draws_backdrop_filter() -> bool {
    backend::DRAWS_BACKDROP_FILTER
}

/// Whether an SVG `<img>` is drawn as its `object-fit` says. Blitz draws every
/// one `contain`, its letterbox offset outside the element's transform (todo 920).
pub(crate) fn fits_svg_images() -> bool {
    backend::FITS_SVG_IMAGES
}

/// Whether an `<img>` that fails to fetch or decode fires `error`. Blitz's
/// fetch reports only bytes, and an undecodable picture stays silent (todo 884).
pub(crate) fn fires_image_errors() -> bool {
    backend::FIRES_IMAGE_ERRORS
}

/// Whether a raw `<input>`/`<textarea>`/`<select>` follows `color-scheme`.
/// Blitz's UA sheet paints them white whatever the scheme (todo 955).
pub(crate) fn colors_form_controls() -> bool {
    backend::COLORS_FORM_CONTROLS
}

/// Whether `-webkit-line-clamp` cuts a block at N lines with an ellipsis. Blitz
/// ignores it: cap the height instead, without the ellipsis.
pub(crate) fn clamps_lines() -> bool {
    backend::CLAMPS_LINES
}

/// Whether a `display: inline` box's horizontal margin and padding take room.
/// Blitz adds no width for them; an `inline-block` keeps both (todo 3698).
pub(crate) fn spaces_inline_boxes() -> bool {
    backend::SPACES_INLINE_BOXES
}
