//! `FocusReturn` behind a click whose press never bubbles. The rest is shared (`focus_return::`).

use dioxus::prelude::*;
use e2e::native::{Key, mount};
use libero::{
    components::{Button, Dialog},
    hooks::{ModalScope, use_modal},
};

const TRIGGER: &str = "#open-modal";
const DIALOG: &str = "[role=dialog]";

fn stopping_app() -> Element {
    let prompt = use_modal(|s: ModalScope<()>| {
        rsx! {
            Dialog {
                title: "Unsaved changes",
                Button { onclick: move |_| s.close(), "Keep editing" }
            }
        }
    });
    rsx! {
        button { id: "elsewhere", "Elsewhere" }
        button {
            id: "open-modal",
            onpointerdown: |event| event.stop_propagation(),
            onclick: move |_| {
                prompt.open();
            },
            "Close editor"
        }
    }
}

/// Blitz focuses the trigger on the press, before its click, though libero never hears the press.
#[test]
fn a_trigger_that_stops_its_pointerdown_gets_focus_back() {
    let mut page = mount(stopping_app);
    page.click("#elsewhere");

    page.click(TRIGGER);
    assert!(page.wait_for(|page| page.exists(DIALOG)), "{}", page.tree());
    // Escape goes to whatever holds focus: under load it is still on the trigger.
    assert!(
        page.wait_for(|page| page.exists("[role=dialog] :focus")),
        "focus is on {}",
        page.focus_owner()
    );
    page.press(Key::Named(NamedKey::Escape));
    assert!(
        page.wait_for(|page| !page.exists(DIALOG)),
        "{}",
        page.tree()
    );
    // The restore is a spawned task: under load it lands after the close.
    assert!(
        page.wait_for(|page| page.is_focused(TRIGGER)),
        "focus is on {}",
        page.focus_owner()
    );
}
