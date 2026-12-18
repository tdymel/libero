//! `ImageCropper` under Blitz's pointer: a drag and the wheel begun on the image beside the box
//! (2113). The browser's twin is `all/image_cropper.rs`.

use dioxus::prelude::*;
use e2e::native::{Modifiers, Page, mount};
use libero::components::{CropRect, ImageCropper};

const PICTURE: &str = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='400' height='200'%3E%3Crect width='400' height='200' fill='%23339af0'/%3E%3C/svg%3E";

fn app() -> Element {
    let mut crop = use_signal(|| CropRect {
        x: 0.25,
        y: 0.25,
        width: 0.5,
        height: 0.5,
    });
    let percent = |fraction: f64| (fraction * 100.0).round();
    let rect = crop();
    rsx! {
        div { style: "padding: 16px; width: 400px",
            ImageCropper {
                src: PICTURE,
                alt: "A blue picture",
                value: rect,
                onchange: move |next| crop.set(next),
            }
            p { id: "crop",
                "{percent(rect.x)},{percent(rect.y)},{percent(rect.width)},{percent(rect.height)}"
            }
        }
    }
}

fn reads(page: &mut Page, expected: &str) {
    let found = page.wait_for(|page| page.text("#crop") == expected);
    assert!(found, "#crop reads {}, not {expected}", page.text("#crop"));
}

#[test]
fn a_drag_and_the_wheel_beside_the_box_move_and_scale_it() {
    let mut page = mount(app);
    // A `data:` picture decodes after mount.
    let laid_out = page.wait_for(|page| page.rect("[data-slot=image]").3 > 0.0);
    assert!(laid_out, "the picture never laid out");
    let (left, top, width, height) = page.rect("[data-slot=image]");
    // Near the left edge, clear of the box and its corners' hit areas.
    let (x, y) = ((left + width * 0.04) as f32, (top + height * 0.1) as f32);
    let (dx, dy) = ((width / 10.0) as f32, (height / 10.0) as f32);
    page.press_at(x, y);
    for step in 1..=8u8 {
        let t = f32::from(step) / 8.0;
        page.move_to(x + dx * t, y + dy * t);
    }
    page.release_at(x + dx, y + dy);
    reads(&mut page, "35,35,50,50");
    // A plain wheel is the page's; ctrl+wheel scales, and the plain one before it proves no scale.
    page.wheel_at(x, y, 100.0);
    page.wheel_at_with(x, y, 100.0, Modifiers::CONTROL);
    reads(&mut page, "37,37,45,45");
}

/// The overlay is hidden only until the picture is measured (5604): under Blitz it comes back.
#[test]
fn the_overlay_shows_once_the_picture_is_measured() {
    let mut page = mount(app);
    let shown = page.wait_for(|page| {
        page.rect("[data-slot=image]").3 > 0.0 && !page.exists("[data-state~=loading]")
    });
    assert!(
        shown,
        "the cropper is still loading after the picture laid out"
    );
    assert!(page.exists("[data-slot=box]"));
}

/// A cached picture fires `load` before its layout: the second cropper measures it all the same.
#[test]
fn a_cropper_on_a_cached_picture_shows_its_overlay() {
    let mut page = mount(|| {
        let mut again = use_signal(|| false);
        rsx! {
            div { style: "padding: 16px; width: 400px",
                button { id: "again", onclick: move |_| again.set(true), "Again" }
                img { id: "first", src: PICTURE }
                if again() {
                    ImageCropper { src: PICTURE, alt: "A blue picture" }
                }
            }
        }
    });
    assert!(page.wait_for(|page| page.rect("#first").3 > 0.0));
    page.click("#again");
    let shown = page
        .wait_for(|page| page.exists("[data-slot=image]") && !page.exists("[data-state~=loading]"));
    assert!(shown, "the overlay stayed hidden:\n{}", page.tree());
}
