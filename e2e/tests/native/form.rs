//! `Form` natively: Blitz sends a button's `submit` and `reset`; Enter, `FormHandle::submit`
//! and a `<select>`'s values are libero's.

use dioxus::prelude::*;
use e2e::native::{Key, Page, mount};
use libero::{
    chrono::NaiveDate,
    components::{
        Button, DateField, Fields, Form, Options, Rule, SegmentedControl, Switch, TextField,
        not_empty, use_form,
    },
};

#[derive(Clone, PartialEq, Default, Fields)]
struct Signup {
    email: String,
}

thread_local! {
    /// What the last submit carried. Each test runs on its own thread.
    static POSTED: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

fn app() -> Element {
    let value = use_store(Signup::default);
    let form = use_form();
    let mut submits = use_signal(|| 0u32);
    rsx! {
        Form { value, form,
            onsubmit: move |event: FormEvent| {
                submits += 1;
                let mut values: Vec<_> = event
                    .values()
                    .into_iter()
                    .map(|(name, value)| format!("{name}={value:?}"))
                    .collect();
                values.sort();
                POSTED.set(values.join(" "));
            },
            TextField { id: "email", label: "Email", name: Signup::FIELDS.email(),
                validate: not_empty.error("Email needed") }
            input { id: "loose", name: "loose" }
            input { id: "tick", r#type: "checkbox", name: "tick", checked: true }
            input { id: "blank", r#type: "checkbox", name: "blank" }
            select { name: "size",
                option { value: "s", "Small" }
                option { value: "m", selected: true, "Medium" }
            }
            select { name: "extras", multiple: true,
                option { value: "bag", selected: true, "Bag" }
                option { value: "box", "Box" }
                option { value: "tag", selected: true, "Tag" }
            }
            select { name: "first", option { "Plain" } option { "Other" } }
            span { id: "plain", "Not a control" }
            button { id: "other", r#type: "button", "Other" }
            button { id: "native-submit", r#type: "submit", "Send" }
            button { id: "cancels", onclick: |event: MouseEvent| event.prevent_default(), "Cancels" }
        }
        span { id: "submits", "{submits}" }
        span { id: "email-value", "{value.read().email}" }
        Button { id: "submit", onclick: move |_| { let _ = form.submit(); }, "Submit" }
        Button { id: "reset", onclick: move |_| form.reset(), "Reset" }
    }
}

/// Two text fields and no submit button: Enter submits nothing on the web.
fn two_fields() -> Element {
    let mut submits = use_signal(|| 0u32);
    rsx! {
        Form::<()> { onsubmit: move |_| submits += 1,
            input { id: "first", name: "first" }
            input { id: "second", name: "second" }
        }
        span { id: "submits", "{submits}" }
    }
}

#[derive(Clone, Copy, PartialEq, Options)]
enum Align {
    Left,
    Right,
}

/// A switch and a segmented control, with or without a submit button.
#[component]
fn Checkables(button: bool) -> Element {
    let mut submits = use_signal(|| 0u32);
    let mut on = use_signal(|| false);
    let mut align = use_signal(|| Align::Left);
    rsx! {
        Form::<()> { onsubmit: move |_| submits += 1,
            Switch { id: "switch", label: "Alerts", checked: on(), onchange: move |v| on.set(v) }
            SegmentedControl { label: "Align", value: align(), onchange: move |v| align.set(v) }
            if button {
                button { r#type: "submit", "Send" }
            }
        }
        span { id: "submits", "{submits}" }
    }
}

const DUE: &str = "input[data-controlled]";

/// A required date field: Enter commits the typed text and submits in one keydown (todo 2329).
fn dated() -> Element {
    let mut due = use_signal(|| None::<NaiveDate>);
    let mut submits = use_signal(|| 0u32);
    rsx! {
        Form::<()> { onsubmit: move |_| submits += 1,
            DateField {
                id: "due",
                label: "Due",
                today: NaiveDate::from_ymd_opt(2026, 9, 18),
                value: due(),
                onchange: move |next| due.set(next),
                validate: not_empty.error("Pick a date."),
            }
            button { id: "send", r#type: "submit", "Send" }
        }
        span { id: "submits", "{submits}" }
    }
}

fn submits(page: &Page) -> String {
    page.text("#submits")
}

fn type_text(page: &mut Page, selector: &str, text: &str) {
    page.focus(selector);
    for character in text.chars() {
        page.press(Key::Character(character.to_string()));
    }
}

fn filled() -> Page {
    let mut page = mount(app);
    type_text(&mut page, "#email", "a@b");
    assert_eq!(page.text("#email-value"), "a@b", "typing reached no store");
    page
}

#[test]
fn a_submit_button_click_submits_once() {
    let mut page = filled();
    page.click("#native-submit");
    assert_eq!(submits(&page), "1", "{}", page.tree());
}

#[test]
fn enter_on_a_submit_button_submits() {
    let mut page = filled();
    page.focus("#native-submit");
    page.press(Key::Named(NamedKey::Enter));
    assert_eq!(submits(&page), "1");
}

#[test]
fn enter_in_a_text_field_submits() {
    let mut page = filled();
    page.press(Key::Named(NamedKey::Enter));
    assert_eq!(submits(&page), "1");
}

/// Enter clicks the first submit button, as on the web: one that cancels its click submits nothing.
#[test]
fn enter_submits_nothing_when_the_first_submit_button_cancels() {
    let mut page = mount(|| {
        let mut submits = use_signal(|| 0u32);
        rsx! {
            Form::<()> { onsubmit: move |_| submits += 1,
                input { id: "field" }
                button { onclick: |event: MouseEvent| event.prevent_default(), "Cancels" }
                button { "Send" }
            }
            span { id: "submits", "{submits}" }
        }
    });
    page.focus("#field");
    page.press(Key::Named(NamedKey::Enter));
    assert_eq!(submits(&page), "0");
}

#[test]
fn a_reset_button_in_the_form_resets_it() {
    let mut page = mount(|| {
        let value = use_store(Signup::default);
        rsx! {
            Form { value,
                TextField { id: "email", label: "Email", name: Signup::FIELDS.email() }
                button { id: "resets", r#type: "reset", "Reset" }
            }
            span { id: "email-value", "{value.read().email}" }
        }
    });
    type_text(&mut page, "#email", "a@b");
    assert_eq!(page.text("#email-value"), "a@b");
    page.click("#resets");
    assert_eq!(page.text("#email-value"), "");
}

#[test]
fn enter_in_a_date_field_submits_the_committed_date() {
    let mut page = mount(dated);
    page.click(DUE);
    for character in "March 5, 2026".chars() {
        page.press(Key::Character(character.to_string()));
    }
    page.press(Key::Named(NamedKey::Enter));
    assert_eq!(submits(&page), "1", "{}", page.tree());
}

/// A finger's blur, click and submit come in one go: the submit sees what the blur committed.
#[test]
fn a_tap_on_submit_sees_the_date_its_blur_committed() {
    let mut page = mount(dated);
    page.click(DUE);
    for character in "March 5, 2026".chars() {
        page.press(Key::Character(character.to_string()));
    }
    let (x, y) = page.touch_down("#send");
    page.touch_up(x, y);
    assert_eq!(submits(&page), "1", "{}", page.tree());
}

/// A submit button outside its form names it by `form`.
#[test]
fn an_outside_submit_button_works_by_mouse_and_key() {
    let mut page = mount(|| {
        let mut submits = use_signal(|| 0u32);
        rsx! {
            Form::<()> { id: "far", onsubmit: move |_| submits += 1, input { id: "field" } }
            button { id: "outside", r#type: "submit", form: "far", "Send" }
            span { id: "submits", "{submits}" }
        }
    });
    page.click("#outside");
    assert_eq!(submits(&page), "1");
    page.press(Key::Named(NamedKey::Enter));
    assert_eq!(submits(&page), "2");
}

#[test]
fn enter_in_an_empty_date_field_is_blocked_by_its_rule() {
    let mut page = mount(dated);
    page.click(DUE);
    page.press(Key::Named(NamedKey::Enter));
    assert_eq!(submits(&page), "0");
    assert!(page.exists("[data-slot=summary]"), "{}", page.tree());
}

#[test]
fn enter_submits_nothing_with_two_fields_and_no_button() {
    let mut page = mount(two_fields);
    page.focus("#first");
    page.press(Key::Named(NamedKey::Enter));
    assert_eq!(submits(&page), "0");
}

/// Todo 508: Enter in a switch or a segment submits through the submit button,
/// as in Chromium, and toggles or picks nothing.
#[test]
fn enter_in_a_checkable_submits_through_the_button() {
    let with: fn() -> Element = || rsx! { Checkables { button: true } };
    let without: fn() -> Element = || rsx! { Checkables { button: false } };
    for (app, button, expected) in [(with, true, ["1", "2"]), (without, false, ["0", "0"])] {
        let mut page = mount(app);
        page.focus("#switch");
        page.press(Key::Named(NamedKey::Enter));
        assert_eq!(submits(&page), expected[0], "the switch, button {button}");
        assert!(page.attr("#switch", "checked").is_none_or(|v| v == "false"));
        page.focus("[role=radiogroup] input:checked");
        page.press(Key::Named(NamedKey::Enter));
        assert_eq!(submits(&page), expected[1], "the segment, button {button}");
    }
}

#[test]
fn other_clicks_in_the_form_submit_nothing() {
    let mut page = filled();
    page.click("#other");
    page.click("#cancels");
    // A focused submit button is not what a press elsewhere activates.
    page.focus("#native-submit");
    page.click("#plain");
    assert_eq!(submits(&page), "0");
}

#[test]
fn the_submit_carries_the_named_values() {
    let mut page = filled();
    type_text(&mut page, "#loose", "xy");
    page.click("#native-submit");
    assert_eq!(
        POSTED.with_borrow(Clone::clone),
        r#"email=Text("a@b") extras=Text("bag") extras=Text("tag") first=Text("Plain") loose=Text("xy") size=Text("m") tick=Text("on")"#
    );
}

/// Blitz keeps a click's tick off the `checked` attribute (todo 475).
#[test]
fn the_submit_carries_the_boxes_as_clicked() {
    let mut page = filled();
    page.click("#tick");
    page.click("#blank");
    page.click("#native-submit");
    let posted = POSTED.with_borrow(Clone::clone);
    assert!(
        posted.contains(r#"blank=Text("on")"#) && !posted.contains("tick="),
        "{posted}"
    );
}

fn ticked(page: &Page, selector: &str) -> Option<bool> {
    let doc = page.doc.inner.borrow();
    doc.get_node(page.node(selector))
        .and_then(|node| node.element_data())
        .and_then(|data| data.checkbox_input_checked())
}

#[test]
fn reset_restores_the_boxes() {
    let mut page = filled();
    page.click("#tick");
    page.click("#blank");
    assert_eq!(
        (ticked(&page, "#tick"), ticked(&page, "#blank")),
        (Some(false), Some(true))
    );
    page.click("#reset");
    assert_eq!(
        (ticked(&page, "#tick"), ticked(&page, "#blank")),
        (Some(true), Some(false))
    );
    // The reset emptied the required email too.
    type_text(&mut page, "#email", "a@b");
    page.click("#native-submit");
    let posted = POSTED.with_borrow(Clone::clone);
    assert!(
        posted.contains(r#"tick=Text("on")"#) && !posted.contains("blank="),
        "{posted}"
    );
}

#[test]
fn the_handle_submits_a_valid_form() {
    let mut page = filled();
    page.click("#submit");
    assert_eq!(submits(&page), "1");
}

#[test]
fn an_error_blocks_the_submit_and_shows_the_summary() {
    let mut page = mount(app);
    page.click("#native-submit");
    page.click("#submit");
    assert_eq!(submits(&page), "0");
    assert!(page.exists("[data-slot=summary]"), "{}", page.tree());
}

#[test]
fn reset_empties_bound_and_unbound_fields() {
    let mut page = filled();
    type_text(&mut page, "#loose", "xyz");
    page.click("#reset");
    assert_eq!(page.text("#email-value"), "");
    let doc = page.doc.inner.borrow();
    let typed = |selector: &str| {
        doc.get_node(page.node(selector))
            .and_then(|node| node.element_data())
            .and_then(|data| data.text_input_data())
            .map(|input| input.editor.raw_text().to_string())
    };
    assert_eq!(typed("#email").as_deref(), Some(""));
    assert_eq!(typed("#loose").as_deref(), Some(""));
}
