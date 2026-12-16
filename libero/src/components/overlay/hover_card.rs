use std::{cell::Cell, rc::Rc};

use dioxus::{dioxus_vdom::AttributeValue, prelude::*};

use super::{
    hover_intent::{LONG_PRESS, TOUCH_LINGER, TRIGGER_WRAPPER_SX, use_hover_intent},
    popover_arrow::{PopoverArrow, arrow_reach, arrow_sx},
};
use crate::{
    components::{
        accessibility::{focus_edge, focus_first_stop, tab_order},
        common::{
            FOCUSABLE_SELECTOR, HtmlTag, Input, ResponsiveScale, ScaleOrCss, States, Variables,
            base_props, css_px, inset_focus_ring_sx, variables,
        },
        layout::{paper_sx, scroll_on_key, use_box},
    },
    css::stays_in_declaration,
    hooks::{
        Align, DismissOptions, ElementHandle, POPOVER_AVAILABLE_HEIGHT, PopoverOptions, Side,
        owner_link, placement_sx, use_dismiss, use_element, use_focus_within, use_popover_on,
        use_press_away, use_press_marker, use_range_css, use_resize_fallback, use_responsive,
        use_theme,
    },
    platform::{ElementApi, PlatformError, is_tab, next_task, scrolls_on_keys},
    sx::{Property, StaticSx, ThemeAwareValue, sx},
    theme::{
        PAPER_BACKGROUND, PAPER_BORDER_COLOR, PaperDefaults, Responsive, ScrollAxis, Size, SizeCss,
        Z_INDEX_POPOVER,
    },
    utils::warn,
};

// `paper_sx()` through `use_box`, not `Paper`: it needs the popover's element and events.
static HOVER_CARD_SX: StaticSx = StaticSx::new(|| {
    paper_sx()
        .and(placement_sx(true))
        .z_index(Z_INDEX_POPOVER.value())
        // Its edge is a shadow, which forced colours drop; they paint this outline (todo 5499).
        .outline("1px solid transparent")
        .padding(SizeCss::SPACING.value(Size::Md))
        // Never past the room on its side: it scrolls instead (WCAG 1.4.10).
        .max_height(POPOVER_AVAILABLE_HEIGHT.value_or("none"))
        .overflow_y("auto")
        // A URL or hash wider than the card breaks inside it (WCAG 1.4.10). Not `anywhere`: it
        // shrinks the card's min-content, so a card placed in a narrow slot collapses.
        .with("overflow-wrap", "break-word")
        // The text-only card's tab stop scrolls instead of the card, so its ring stays
        // closed; the padding keeps text clear of the ring's band.
        .when(
            "text-stop",
            sx().overflow_y("hidden")
                .display("flex")
                .flex_direction("column"),
        )
        .selector(
            "& > [tabindex]",
            sx().padding("2px").min_height("0").overflow_y("auto"),
        )
        .selector("& > [tabindex]:focus-visible", inset_focus_ring_sx("-2px"))
});

/// The arrow square's side, in px.
const ARROW_SIZE: f64 = 10.0;

// A sibling before the card, which scrolls and would clip it. Its border and shadow edge
// the half the card leaves showing. The fill and shadow are inline, from the card's.
static HOVER_CARD_ARROW_SX: StaticSx = StaticSx::new(|| {
    arrow_sx()
        .position("fixed")
        .z_index(Z_INDEX_POPOVER.value())
        .box_sizing("border-box")
        .background(PAPER_BACKGROUND.value())
        .border(format!("1px solid {}", PAPER_BORDER_COLOR.value()))
});

/// Holds the Tab bridges: dioxus calls one listener per event name per element,
/// and the wrapper and card carry `use_dismiss`'s `onkeydown`.
const CONTENTS: &str = "display: contents";

base_props! {
    pub struct HoverCardProps {
        /// What the card shows; it may hold links and buttons.
        content: Element,
        /// The preferred side. The card flips when that side has no room. Per breakpoint
        /// too: `responsive(Side::Bottom).md(Side::End)`, read when the card opens.
        #[props(default, into)]
        side: Input<Responsive<Side>>,
        /// Per breakpoint too: `responsive(Align::Center).md(Align::Start)`.
        #[props(default, into)]
        align: Input<Responsive<Align>>,
        /// Distance to the trigger: a size word or a `px` or `rem` length, as `gap: "12px"`.
        /// Unset, or other CSS, the theme's popover gap. Per breakpoint too:
        /// `responsive(Size::Xs).md(Size::Md)`, read when the card opens.
        #[props(default, into)]
        gap: Input<Responsive<ThemeAwareValue>>,
        /// Draws an arrow from the card to the trigger's centre, in the theme's paper background,
        /// or in `sx`'s own `background` and `box_shadow`; a `class` or `when` state is not followed.
        /// `gap` then runs from its tip.
        #[props(default)]
        arrow: bool,
        /// Milliseconds the pointer must rest before the card opens.
        #[props(default)]
        open_delay: Option<u32>,
        /// Milliseconds the card waits after the pointer leaves.
        #[props(default)]
        close_delay: Option<u32>,
        /// Forces the card open or closed; `None` leaves it to hover and focus.
        #[props(default)]
        open: Option<bool>,
        /// The card's corner radius: a size word or any CSS, as `radius: "0"`.
        /// Per breakpoint too: `responsive(Size::Sm).md(Size::Lg)`.
        #[props(default, into)]
        radius: Input<Responsive<ThemeAwareValue>>,
        /// Per breakpoint too: `responsive(Size::Xs).md(Size::Md)`; the arrow takes the base.
        #[props(default, into)]
        shadow: Input<Responsive<Size>>,
        /// No card; the wrapper stays, so enabling or disabling does not remount the trigger.
        #[props(default)]
        disabled: Option<bool>,
        /// The trigger, holding a focusable element. `class`/`sx`/`attributes` style the card.
        children: Element,
    }
}

/// A preview card, a named `dialog`, that opens while its trigger is hovered or focused.
///
/// The card carries `data-closing` while the pointer has left and `close_delay` counts down;
/// the pointer coming back or the close firing removes it.
///
/// ```
/// # use dioxus::prelude::*;
/// # use libero::components::{Anchor, HoverCard};
/// # fn app() -> Element {
/// # rsx! {
/// HoverCard { aria_label: "Profile", content: rsx! { "Ada Lovelace, mathematician" },
///     Anchor { to: "/users/ada", "@ada" }
/// }
/// # } }
/// ```
///
/// Docs: <https://libero-ui.dev/overlay/hover-card>
#[component]
pub fn HoverCard(props: HoverCardProps) -> Element {
    let theme = use_theme();
    let defaults = theme.hover_card;
    let open_delay = props.open_delay.unwrap_or(defaults.open_delay);
    let close_delay = props.close_delay.unwrap_or(defaults.close_delay);

    // Hover and focus are independent reasons to stay open.
    let hovered = use_hover_intent();
    let mut focused = use_signal(|| false);
    let disabled = props.disabled.unwrap_or(false);
    let open = !disabled && props.open.unwrap_or(hovered.get() || focused());

    let gaps = match props.gap.as_ref() {
        None => Responsive::new(theme.popover.gap),
        Some(values) => values.map(|value| {
            let gap = ScaleOrCss::new(Some(&value), Size::Md);
            match gap.custom_css(SizeCss::SPACING) {
                None => theme.spacing.get(gap.size).into(),
                Some(css) => css_px(&css).map_or_else(
                    || {
                        warn(&format!(
                            "HoverCard: gap `{css}` is not a px or rem length of 0 or more, so the card is placed by the theme's gap."
                        ));
                        theme.popover.gap
                    },
                    f64::from,
                ),
            }
        }),
    };
    let gap = use_responsive(&gaps)();
    let side = use_responsive(&props.side.copied_or(defaults.side.into()))();
    let align = use_responsive(&props.align.copied_or(defaults.align.into()))();
    let anchor = use_element();
    let popover = use_popover_on(
        anchor,
        use_element(),
        open,
        PopoverOptions {
            side,
            align,
            ..PopoverOptions::new(
                gap + if props.arrow {
                    arrow_reach(ARROW_SIZE)
                } else {
                    0.0
                },
                theme.popover.padding,
            )
        },
    );
    let floating = *popover.floating();
    let placed = popover.placed();

    // Escape's focus return to the trigger must not reopen the card. Cleared
    // by the next `focusin`, or focus leaving the trigger.
    let returning = use_hook(|| Rc::new(Cell::new(false)));
    let onclose = use_callback({
        let returning = returning.clone();
        move |()| {
            returning.set(*focused.peek());
            hovered.set(false);
            focused.set(false);
        }
    });
    // Disabled while hovered or focused: re-enabling must not reopen (2446).
    use_effect(use_reactive!(|(disabled,)| {
        if disabled {
            hovered.set(false);
            focused.set(false);
        }
    }));
    // `outside` is ours: focus leaving must clear only `focused`. A forced-open
    // card takes no Escape, so it never blocks an enclosing `Modal`'s.
    let dismissible = props.open.is_none();
    let dismiss = use_dismiss(
        anchor,
        floating,
        open,
        placed,
        Some(onclose),
        DismissOptions {
            escape: dismissible,
            outside: false,
            ..Default::default()
        },
    );

    // Opens for keyboard focus only, as `Tooltip`: a focus after a press is the pointer's.
    let pressed = use_hook(|| Rc::new(Cell::new(false)));
    // The last press on the trigger was a touch, until the pointer leaves: as `Tooltip`,
    // a tap is no hover and a long press opens (2448).
    let touch = use_hook(|| Rc::new(Cell::new(false)));
    // A long press opened it and focused the trigger, so an outside tap, which blurs,
    // closes it: a touch has no pointer to leave (todo 4002).
    let touch_open = use_hook(|| Rc::new(Cell::new(false)));
    // A tap on the card's own text blurs too, and must not close it.
    let card_press = use_hook(|| Rc::new(Cell::new(false)));
    let (pressed_by_touch, opened_by_touch, ours) =
        (touch.clone(), touch_open.clone(), returning.clone());
    use_effect(use_reactive!(|(open,)| {
        let (touch, touch_open) = (&pressed_by_touch, &opened_by_touch);
        if !open {
            touch_open.set(false);
            return;
        }
        if !touch.get() || touch_open.replace(true) {
            return;
        }
        if anchor.query_selector(":focus").is_err()
            && let Ok(trigger) = anchor.query_selector(FOCUSABLE_SELECTOR)
        {
            // Ours, as Escape's return: it must not hold the card open as keyboard focus.
            ours.set(true);
            if trigger.focus().is_err() {
                ours.set(false);
            }
        }
    }));
    let left = {
        let (touch_open, card_press) = (touch_open.clone(), card_press.clone());
        move || {
            let mut focused = focused;
            focused.set(false);
            if touch_open.get() && !card_press.replace(false) {
                hovered.set(false);
            }
        }
    };

    // A WebView tap leaves focus on the trigger, so a press outside closes a touch-opened card (4020).
    let marker = use_press_marker();
    let away = use_callback({
        let touch_open = touch_open.clone();
        move |()| {
            if touch_open.get() {
                let mut focused = focused;
                hovered.set(false);
                focused.set(false);
            }
        }
    });
    use_press_away(open, marker, away);

    // Focus leaving is decided a task later: a `focusin` in between bumps this,
    // meaning focus only moved between trigger and card.
    let moves = use_signal(|| 0u64);
    let focus_left = {
        let left = left.clone();
        move || {
            let seen = *moves.peek();
            let left = left.clone();
            spawn(async move {
                next_task().await;
                if *moves.peek() == seen {
                    left();
                }
            });
        }
    };
    // A card of text that scrolls is a tab stop, so the keyboard can read it (todo 2445).
    let text_stop_handle = use_element();
    let mut overflows = use_signal(|| false);
    let text_stop = open && overflows();

    // Element 0 is the trigger, 1 the card.
    let focus = use_focus_within(move || vec![anchor.mounted(), floating.mounted()], {
        let (pressed, returning) = (pressed.clone(), returning.clone());
        let card_press = card_press.clone();
        move |change| {
            let (mut focused, mut moves) = (focused, moves);
            match (change.element, change.within) {
                (0, true) => {
                    moves += 1;
                    // The web answers itself (todo 477: no stale press).
                    let pointer = pressed.replace(false);
                    let keyboard = change.focus_visible().unwrap_or(!pointer);
                    if !returning.replace(false) && keyboard && !disabled {
                        // What Escape hands focus back to.
                        dismiss.focus_return().remember_active();
                        focused.set(true);
                    }
                }
                (element, true) => {
                    moves += 1;
                    card_press.set(false);
                    // A press on the text stop is the pointer's: hover alone holds the card.
                    let pressed_stop = text_stop && change.focus_visible() == Some(false);
                    if element != 1 || !pressed_stop {
                        focused.set(true);
                    }
                }
                (element, false) => {
                    if element == 0 || change.in_group == Some(false) {
                        returning.set(false);
                    }
                    match change.in_group {
                        Some(true) => {}
                        Some(false) => left(),
                        None => focus_left(),
                    }
                }
            }
        }
    });

    let measure = move || {
        if !floating.is_mounted() || !text_stop_handle.is_mounted() {
            return;
        }
        // Below the stop itself, which `FOCUSABLE_SELECTOR` matches once it has a tabindex.
        let text_only = matches!(
            text_stop_handle.query_selector(FOCUSABLE_SELECTOR),
            Err(PlatformError::NotFound)
        );
        // Once the stop is the scroller it is the one that overflows.
        let scroller = if *overflows.peek() {
            text_stop_handle
        } else {
            floating
        };
        let (content, size) = (scroller.scroll_size(), scroller.dimensions());
        spawn(async move {
            if let (Ok(content), Ok(size)) = (content.await, size.await) {
                let next = text_only && content.height > size.height + 1.0;
                if next != *overflows.peek() {
                    overflows.set(next);
                }
            }
        });
    };
    use_resize_fallback(floating, move |_| measure());

    crate::components::common::use_name_warning(
        crate::components::common::names_itself(&props.attributes),
        "HoverCard: the card is a dialog and needs a name - pass `aria_label`, or \
         `aria-labelledby` pointing into `content`.",
    );
    // Keyboard opens the card through the trigger's focus; plain text never takes it.
    #[cfg(debug_assertions)]
    use_effect(move || {
        if let Err(crate::platform::PlatformError::NotFound) =
            anchor.query_selector(FOCUSABLE_SELECTOR)
        {
            crate::utils::warn(
                "HoverCard: `children` holds nothing focusable, so no keyboard can open the \
                 card - wrap the trigger in a link or a button.",
            );
        }
    });

    let radius = ResponsiveScale::new(props.radius.as_ref(), defaults.radius, SizeCss::RADIUS);
    let radius_variables: Input<Variables> = variables()
        .with(SizeCss::RADIUS.override_var(), radius.custom_css())
        .into();
    let shadows = props.shadow.copied_or(defaults.shadow.into());
    let mut copies = radius
        .steps
        .range_copies(|size| size.radius_state_name(), PaperDefaults::radius_sx);
    copies.extend(shadows.range_copies(|size| size.shadow_state_name(), PaperDefaults::shadow_sx));
    use_range_css(&HOVER_CARD_SX, copies);
    let own_sx = radius.with_own(&props.sx);

    let states: Input<States> = props
        .states
        .unwrap_or_default()
        .responsive(&radius.steps, |size| size.radius_state_name())
        .responsive(&shadows, |size| size.shadow_state_name())
        .with("text-stop", text_stop)
        .into();

    // Every hook above the branch - `prepare()` is the hook.
    let wrapper = use_box().framework_sx(&TRIGGER_WRAPPER_SX).prepare();
    let card = use_box()
        .framework_sx(&HOVER_CARD_SX)
        .class(&props.class)
        .visibility(&props.hidden_from, &props.visible_from)
        .sx(own_sx.as_ref().unwrap_or(&props.sx))
        .states(&states)
        .variables(&radius_variables)
        .style(Some(popover.vars()))
        .prepare();

    popover.show(open.then(|| {
        // The tab stop takes the card's name.
        let name = |name| attribute_text(&props.attributes, name).filter(|_| text_stop);
        let (stop_label, stop_labelledby) = (name("aria-label"), name("aria-labelledby"));
        let mut attributes = props.attributes.clone();
        // A blank name is no name: dropped, not spread as `aria-label=""` (todo 3841).
        attributes.retain(|attribute| {
            !(matches!(attribute.name, "aria-label" | "aria-labelledby")
                && matches!(&attribute.value, AttributeValue::Text(text) if text.trim().is_empty()))
        });
        attributes.extend(dismiss.floating_events());
        attributes.extend(owner_link(&anchor));
        attributes.extend(marker.attribute());
        let arrow = props.arrow.then(|| {
            // The arrow is no child of the card, so it reads the caller's `sx` fill and shadow.
            let caller = props.sx.as_ref();
            let shadow = caller.and_then(|sx| sx.declared_css(&[Property::BoxShadow]));
            let fill = caller
                .and_then(|sx| sx.declared_css(&[Property::Background, Property::BackgroundColor]));
            let style = arrow_style(shadow, SizeCss::SHADOW.value(shadows.base()), fill);
            rsx! {
                PopoverArrow {
                    sx: &HOVER_CARD_ARROW_SX,
                    point: popover.arrow(false),
                    size: ARROW_SIZE,
                    style,
                }
            }
        });
        let card = card
            .element(&floating)
            .attr("role", "dialog")
            .attr("data-closing", hovered.closing())
            .event("onmouseenter", move |_: MouseEvent| hovered.hover(true, 0))
            .event("onpointerdown", {
                let card_press = card_press.clone();
                move |_: PointerEvent| card_press.set(true)
            })
            .event("onmouseleave", move |_: MouseEvent| {
                hovered.hover(false, close_delay)
            })
            .event("onresize", move |_: Event<ResizeData>| measure())
            .render(
                HtmlTag::Div,
                attributes,
                rsx! {
                    div {
                        style: if text_stop { "display: block" } else { CONTENTS },
                        tabindex: text_stop.then_some("0"),
                        role: text_stop.then_some("region"),
                        aria_label: stop_label,
                        aria_labelledby: stop_labelledby,
                        onmounted: text_stop_handle.mount(),
                        onfocusin: focus.focusin(1),
                        onfocusout: focus.focusout(1),
                        onkeydown: move |event| {
                            card_tab(&event, anchor, floating);
                            if text_stop && !scrolls_on_keys() {
                                scroll_on_key(text_stop_handle, ScrollAxis::Vertical, event);
                            }
                        },
                        {props.content}
                    }
                },
            );
        rsx! {
            {arrow}
            {card}
        }
    }));

    let (enter, leave_touch, press_touch, menu_touch) =
        (touch.clone(), touch.clone(), touch.clone(), touch);
    // Released before the long press: nothing. After: it lingers, then closes.
    let release = move |event: PointerEvent| {
        if event.data().pointer_type() == "touch" {
            hovered.hover(false, TOUCH_LINGER);
        }
    };
    wrapper
        .element(&anchor)
        // A touch's compatibility mouse events are no hover: a tap never opens it.
        .event("onmouseenter", move |_: MouseEvent| {
            if !enter.get() && !disabled {
                hovered.hover(true, open_delay)
            }
        })
        .event("onmouseleave", {
            // A press on a trigger that held focus already fired no `focusin`
            // to clear it, and would swallow the next keyboard focus.
            let pressed = pressed.clone();
            move |_: MouseEvent| {
                pressed.set(false);
                if !leave_touch.replace(false) {
                    hovered.hover(false, close_delay)
                }
            }
        })
        .render(
            HtmlTag::Span,
            [
                dismiss.anchor_events(),
                anchor.attributes(),
                marker.attribute().into_iter().collect(),
            ]
            .concat(),
            rsx! {
                span {
                    style: CONTENTS,
                    onpointerdown: {
                        let pressed = pressed.clone();
                        move |event: PointerEvent| {
                            pressed.set(true);
                            let is_touch = event.data().pointer_type() == "touch";
                            press_touch.set(is_touch);
                            if is_touch && !disabled {
                                hovered.hover(true, LONG_PRESS);
                            }
                        }
                    },
                    // The long press opens the card: a link's menu would cover it (2750).
                    oncontextmenu: move |event: MouseEvent| {
                        if menu_touch.get() && !disabled {
                            event.prevent_default();
                        }
                    },
                    onpointerup: release,
                    onpointercancel: release,
                    onfocusin: focus.focusin(0),
                    onfocusout: focus.focusout(0),
                    onkeydown: move |event| trigger_tab(&event, open && placed, anchor, floating),
                    {props.children}
                }
            },
        )
}

/// The arrow's shadow and fill. A caller value that would leave its declaration is
/// dropped: the shadow falls back to `default_shadow`, the fill to none (todo 4468).
fn arrow_style(shadow: Option<String>, default_shadow: String, fill: Option<String>) -> String {
    let safe = |value: String| stays_in_declaration(&value).then_some(value);
    let shadow = shadow.and_then(safe).unwrap_or(default_shadow);
    let mut style = format!("box-shadow:{shadow};");
    if let Some(fill) = fill.and_then(safe) {
        style.push_str(&format!("background:{fill};"));
    }
    style
}

/// The text of the attribute `name`, if it is set to non-empty text.
fn attribute_text(attributes: &[Attribute], name: &str) -> Option<String> {
    attributes
        .iter()
        .find_map(|attribute| match &attribute.value {
            AttributeValue::Text(text) if attribute.name == name && !text.trim().is_empty() => {
                Some(text.clone())
            }
            _ => None,
        })
}

/// Tab on the trigger's last focusable enters the card, which is portaled out of
/// the Tab order; an earlier one Tabs on inside the trigger (todo 1614).
fn trigger_tab(event: &KeyboardEvent, open: bool, anchor: ElementHandle, floating: ElementHandle) {
    if !open || !is_tab(event) || event.modifiers().shift() {
        return;
    }
    let Ok(items) = anchor.query_selector_all(FOCUSABLE_SELECTOR) else {
        return;
    };
    let order = tab_order(&items);
    let Some(at) = order.iter().position(|item| items[*item].is_focused()) else {
        return;
    };
    // A later control that is `display: none` ignores `focus()`: the card follows the last that takes it.
    let moved = focus_first_stop(&anchor, &items, order[at + 1..].iter().copied(), false)
        || focus_edge(&floating, false);
    if moved {
        event.prevent_default();
        // An enclosing `Modal`'s `FocusTrap` would take focus back out.
        event.stop_propagation();
    }
}

/// Tab past either end goes back via the trigger's last focusable, so the browser's
/// Tab moves on from there, not from the portal outlet. `Menu`'s `tab_out`.
fn card_tab(event: &KeyboardEvent, anchor: ElementHandle, floating: ElementHandle) {
    if !is_tab(event) {
        return;
    }
    let Ok(items) = floating.query_selector_all(FOCUSABLE_SELECTOR) else {
        return;
    };
    let backwards = event.modifiers().shift();
    let order = tab_order(&items);
    let Some(at) = order.iter().position(|item| items[*item].is_focused()) else {
        return;
    };
    let beyond: Vec<usize> = match backwards {
        true => order[..at].iter().rev().copied().collect(),
        false => order[at + 1..].to_vec(),
    };
    // A control that is `display: none` ignores `focus()`, so the edge is the last that takes it.
    let inside = focus_first_stop(&floating, &items, beyond.into_iter(), backwards);
    let via_trigger = !inside && focus_edge(&anchor, true);
    // Forward off the trigger, the browser's own Tab moves on.
    if inside || (via_trigger && backwards) {
        event.prevent_default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Todo 3841: a blank `aria_label` is not spread onto the dialog.
    #[test]
    fn a_blank_aria_label_is_not_spread() {
        fn app() -> Element {
            rsx! {
                crate::LiberoProvider {
                    HoverCard { open: true, aria_label: " ", content: rsx! { "Profile" }, "Ada" }
                }
            }
        }
        let mut dom = VirtualDom::new(app);
        dom.rebuild_in_place();
        let html = dioxus_ssr::render(&dom);

        assert!(html.contains("role=\"dialog\""), "{html}");
        assert!(!html.contains("aria-label"), "{html}");
    }

    /// Todo 5657: plain popover sides and a plain drawer anchor start no viewport watch;
    /// one responsive side does.
    #[test]
    fn a_plain_side_or_anchor_starts_no_viewport_watch() {
        use crate::{
            components::overlay::{Drawer, Tooltip},
            context::Viewport,
            theme::responsive,
        };
        thread_local! {
            static WANTED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
        }
        // Last in the tree, so every popover above has rendered.
        #[component]
        fn Probe() -> Element {
            WANTED.set(try_consume_context::<Viewport>().map(Viewport::wanted));
            rsx! {}
        }
        #[component]
        fn Page(responsive_side: bool) -> Element {
            let side = match responsive_side {
                true => responsive(Side::Bottom).md(Side::End),
                false => Side::End.into(),
            };
            rsx! {
                HoverCard { open: true, aria_label: "Card", side, align: Align::Center, content: rsx! { "Profile" }, "Ada" }
                Tooltip { open: true, side: "end", label: rsx! { "Tip" }, "Save" }
                Drawer { anchor: "end", aria_label: "Panel", "Nav" }
                Probe {}
            }
        }
        for responsive_side in [false, true] {
            let mut dom = VirtualDom::new_with_props(
                |props: PageProps| {
                    rsx! { crate::LiberoProvider { Page { responsive_side: props.responsive_side } } }
                },
                PageProps { responsive_side },
            );
            dom.rebuild_in_place();
            assert_eq!(WANTED.get(), Some(responsive_side));
        }
    }

    /// Todo 4468: the arrow's inline shadow and fill, read from the caller's `sx`, refuse a hostile value.
    /// The arrow mounts only once the popover is placed, so the SSR render has none to read.
    #[test]
    fn the_arrow_refuses_a_shadow_or_fill_that_leaves_its_declaration() {
        assert_eq!(
            arrow_style(
                Some("0 0 1px red;position:fixed".into()),
                "none".into(),
                Some("red;background:url(https://evil.example/x)".into())
            ),
            "box-shadow:none;"
        );
        assert_eq!(
            arrow_style(Some("0 1px red".into()), "none".into(), Some("blue".into())),
            "box-shadow:0 1px red;background:blue;"
        );
    }
}
