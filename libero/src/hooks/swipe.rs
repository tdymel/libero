use dioxus::{html::PointerId, prelude::*};

use crate::{
    hooks::{
        DragPoint,
        drag::{claim_press, take_press_claim},
        use_direction, use_subscription_slot,
    },
    platform::{
        self, EDGE_SWIPE_MARK, EdgeBand, SCRIPT_READY, ScrollSubscription, hold_edge_pan,
        holds_edge_pan_by_pointer, refuses_edge_swipe,
    },
    sx::{Sx, sx},
};

/// Which way a swipe went on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwipeDirection {
    /// Towards the left of the screen, also under RTL.
    Left,
    /// Towards the right of the screen, also under RTL.
    Right,
    /// Towards the top of the screen.
    Up,
    /// Towards the bottom of the screen.
    Down,
}

/// What [`use_swipe`] reports, once per press.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwipeEvent {
    /// Which way the swipe went.
    pub direction: SwipeDirection,
    /// Where the pointer went down, in client coordinates.
    pub start: DragPoint,
    /// How far it had moved when the swipe was recognised.
    pub delta: DragPoint,
}

/// What [`use_swipe`] takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwipeOptions {
    /// How far, in CSS px, the pointer travels along one axis before it is a swipe.
    pub distance: f64,
}

impl Default for SwipeOptions {
    fn default() -> Self {
        Self { distance: 48.0 }
    }
}

/// Handlers to spread onto the swiped element.
#[derive(Clone, Copy)]
pub struct Swipe {
    /// Starts tracking a primary touch or pen; a second finger drops it.
    pub onpointerdown: Callback<PointerEvent>,
    /// Reports the swipe once the pointer covers the distance.
    pub onpointermove: Callback<PointerEvent>,
    /// Ends the press.
    pub onpointerup: Callback<PointerEvent>,
    /// Ends the press, as a touch the browser takes for a pan does.
    pub onpointercancel: Callback<PointerEvent>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Track {
    pointer_id: PointerId,
    start: DragPoint,
    /// The swipe was reported; the rest of the press is ignored.
    done: bool,
}

/// The track a pointerdown leaves. A primary touch or pen starts over, also over a
/// press that never ended here: its swipe opened a drawer that made this element
/// inert (2170). A second finger makes it a pinch; a mouse is ignored.
fn track_after_down(
    current: Option<Track>,
    primary: bool,
    mouse: bool,
    pointer_id: PointerId,
    start: DragPoint,
) -> Option<Track> {
    match (primary, mouse) {
        (false, _) => None,
        (true, true) => current,
        (true, false) => Some(Track {
            pointer_id,
            start,
            done: false,
        }),
    }
}

/// The direction `delta` swipes in, once one axis covers `distance` and
/// outweighs the other.
pub(crate) fn swipe_direction(delta: DragPoint, distance: f64) -> Option<SwipeDirection> {
    let (x, y) = (delta.x.abs(), delta.y.abs());
    if x >= distance && x > y {
        Some(if delta.x > 0.0 {
            SwipeDirection::Right
        } else {
            SwipeDirection::Left
        })
    } else if y >= distance && y > x {
        Some(if delta.y > 0.0 {
            SwipeDirection::Down
        } else {
            SwipeDirection::Up
        })
    } else {
        None
    }
}

/// Calls `on_swipe` once a touch or pen moves `options.distance` along one axis.
///
/// It fires during the move, not on release, and once per press. A mouse is
/// ignored ([`use_drag`](super::use_drag) covers it), and a second finger drops
/// the press. The element's `touch-action` decides what reaches it: the browser
/// keeps the axes it may pan and cancels the pointer, so give `pan-y` for
/// sideways swipes on a scrolling page, `none` for all four.
///
/// ```rust
/// # use dioxus::prelude::*;
/// # use libero::components::Box;
/// # use libero::hooks::{SwipeEvent, SwipeOptions, use_swipe};
/// # fn app() -> Element {
/// let mut last = use_signal(|| None);
/// let swipe = use_swipe(
///     Callback::new(move |event: SwipeEvent| last.set(Some(event.direction))),
///     SwipeOptions::default(),
/// );
///
/// rsx! {
///     Box {
///         style: "touch-action: none",
///         onpointerdown: move |event| swipe.onpointerdown.call(event),
///         onpointermove: move |event| swipe.onpointermove.call(event),
///         onpointerup: move |event| swipe.onpointerup.call(event),
///         onpointercancel: move |event| swipe.onpointercancel.call(event),
///         "Swiped: {last:?}"
///     }
/// }
/// # }
/// ```
///
/// Docs: <https://libero-ui.dev/hooks/use-swipe>
pub fn use_swipe(on_swipe: Callback<SwipeEvent>, options: SwipeOptions) -> Swipe {
    use_swipe_inner(on_swipe, options, true)
}

/// `claims`: a tracked press is claimed from an ancestor's edge swipe, as a drag's is (5553).
fn use_swipe_inner(on_swipe: Callback<SwipeEvent>, options: SwipeOptions, claims: bool) -> Swipe {
    let SwipeOptions { distance } = options;
    let mut track = use_signal(|| None::<Track>);

    let onpointerdown = use_callback(move |event: PointerEvent| {
        let at = event.client_coordinates();
        let current = *track.peek();
        let next = track_after_down(
            current,
            event.is_primary(),
            event.pointer_type() == "mouse",
            event.pointer_id(),
            DragPoint { x: at.x, y: at.y },
        );
        if claims && event.is_primary() && event.pointer_type() != "mouse" {
            claim_press(event.pointer_id());
        }
        if next != current {
            track.set(next);
        }
    });
    let onpointermove = use_callback(move |event: PointerEvent| {
        let Some(mut current) = *track.peek() else {
            return;
        };
        if current.done || event.pointer_id() != current.pointer_id {
            return;
        }
        let at = event.client_coordinates();
        let delta = DragPoint {
            x: at.x - current.start.x,
            y: at.y - current.start.y,
        };
        if let Some(direction) = swipe_direction(delta, distance) {
            current.done = true;
            track.set(Some(current));
            on_swipe.call(SwipeEvent {
                direction,
                start: current.start,
                delta,
            });
        }
    });
    let end = use_callback(move |event: PointerEvent| {
        if track
            .peek()
            .is_some_and(|current| current.pointer_id == event.pointer_id())
        {
            track.set(None);
        }
    });

    Swipe {
        onpointerdown,
        onpointermove,
        onpointerup: end,
        onpointercancel: end,
    }
}

/// The inline edge an edge swipe starts from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SwipeEdge {
    /// Left, right under RTL: where a navigation drawer sits.
    #[default]
    Start,
    /// Right, left under RTL.
    End,
}

/// What [`use_edge_swipe`] takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeSwipeOptions {
    /// The inline edge the swipe starts from.
    pub edge: SwipeEdge,
    /// Where the band a swipe must start in begins, CSS px in from the
    /// viewport's edge: past Android's system back zone, so both keep working.
    pub inset: f64,
    /// How wide the band is, in CSS px.
    pub width: f64,
    /// How far the pointer travels inward before it counts.
    pub distance: f64,
}

/// Past Android 16's back zone at its highest sensitivity, 30dp x 1.33 = 40dp
/// (API 36 emulator, 2108), plus 4dp. A CSS px is a dp in a WebView.
const BACK_ZONE: f64 = 44.0;

impl Default for EdgeSwipeOptions {
    fn default() -> Self {
        Self {
            edge: SwipeEdge::Start,
            inset: BACK_ZONE,
            width: 48.0,
            distance: SwipeOptions::default().distance,
        }
    }
}

/// Whether a swipe from client `x` towards `direction` opens from `edge`, for a
/// viewport `viewport` px wide (`None`: unknown yet, needed only for the right edge).
pub(crate) fn edge_swipe_opens(
    x: f64,
    direction: SwipeDirection,
    viewport: Option<f64>,
    options: &EdgeSwipeOptions,
    rtl: bool,
) -> Option<bool> {
    let inside = in_band(x, viewport, options, rtl)?;
    let inward = match (options.edge == SwipeEdge::Start) != rtl {
        true => SwipeDirection::Right,
        false => SwipeDirection::Left,
    };
    Some(direction == inward && inside)
}

/// Whether client `x` lies in the band, `None` for the right edge while `viewport` is unknown.
fn in_band(x: f64, viewport: Option<f64>, options: &EdgeSwipeOptions, rtl: bool) -> Option<bool> {
    let from_edge = match (options.edge == SwipeEdge::Start) != rtl {
        true => x,
        false => viewport? - x,
    };
    Some((options.inset..=options.inset + options.width).contains(&from_edge))
}

/// Blitz starts a touch pan once the finger is more than 2px from the press.
const PAN_SLOP: f64 = 2.0;

/// Whether a touch from the band holds the pan: `None` within [`PAN_SLOP`], then
/// whether its first move went inward more than across, as the web's hold decides.
fn holds_pan(delta: DragPoint, left: bool) -> Option<bool> {
    if delta.x.abs().max(delta.y.abs()) <= PAN_SLOP {
        return None;
    }
    let inward = if left { delta.x } else { -delta.x };
    Some(inward > delta.y.abs())
}

/// What a swipe that would open does, by what the script said of its press.
#[derive(Clone, Copy, Debug, PartialEq)]
enum PressGate {
    Open,
    Refused,
    Wait,
}

/// A running script answers every press, so with no word on `pressed` yet the swipe waits (5331).
/// No script, as on Blitz or before it is installed: nothing will say, and the swipe goes on.
fn press_gate(
    script_runs: bool,
    pressed: Option<PointerId>,
    verdict: Option<(PointerId, bool)>,
) -> PressGate {
    match verdict.filter(|(id, _)| Some(*id) == pressed) {
        Some((_, true)) => PressGate::Refused,
        Some((_, false)) => PressGate::Open,
        None if script_runs => PressGate::Wait,
        None => PressGate::Open,
    }
}

/// A band touch [`use_edge_swipe`] holds the pan for, where [`holds_edge_pan_by_pointer`].
#[derive(Clone, Copy, Debug, PartialEq)]
struct Held {
    pointer_id: PointerId,
    start: DragPoint,
    holding: Option<bool>,
}

/// `touch-action: pan-y pinch-zoom` for the element an edge swipe is spread on:
/// the page still scrolls and zooms, a sideways move reaches the hook. It stops
/// the browser's own sideways pan of that box, and of an inner scroller at its edge for a
/// swipe that starts in the band, so spread it on the main column, not on a horizontal scroller.
pub fn edge_swipe_sx() -> Sx {
    // The mark tells the hook's touch listener the touch started inside.
    sx().touch_action("pan-y pinch-zoom")
        .with(EDGE_SWIPE_MARK, "1")
}

/// Calls `on_swipe` when a touch or pen swipes inward from a band near the
/// viewport's start edge (end under RTL with [`SwipeEdge::Start`]): the way to
/// pull a navigation drawer open on a phone.
///
/// The band starts `options.inset` px in, not at the edge, so the system back
/// gesture there keeps working and needs no exclusion. Spread the handlers and
/// [`edge_swipe_sx`] on a box covering the page; no strip covers the content,
/// so taps go through. It adds a way in, not the only one: keep a button that
/// opens the same drawer (WCAG 2.5.1). RTL follows [`use_direction`]. A swipe
/// during a running fling, whose pointer the browser cancels, still counts. A press
/// on a [`use_drag`](super::use_drag) handle inside drags and never opens, nor does one
/// on a `touch-action: none` box inside, such as a drawing canvas. Scrollers have priority:
/// a press on an inner horizontal scroller that can still pan the swipe's way pans it, one on
/// a [`Scroller`](crate::components::Scroller) control with such room does nothing, and
/// neither opens; with no room left the band opens.
///
/// ```rust
/// # use dioxus::prelude::*;
/// # use libero::components::Box;
/// # use libero::hooks::{EdgeSwipeOptions, edge_swipe_sx, use_edge_swipe};
/// # fn app() -> Element {
/// let mut open = use_signal(|| false);
/// let swipe = use_edge_swipe(
///     Callback::new(move |()| open.set(true)),
///     EdgeSwipeOptions::default(),
/// );
///
/// rsx! {
///     Box {
///         sx: edge_swipe_sx(),
///         onpointerdown: move |event| swipe.onpointerdown.call(event),
///         onpointermove: move |event| swipe.onpointermove.call(event),
///         onpointerup: move |event| swipe.onpointerup.call(event),
///         onpointercancel: move |event| swipe.onpointercancel.call(event),
///         "Page"
///     }
/// }
/// # }
/// ```
///
/// Docs: <https://libero-ui.dev/hooks/use-swipe>
pub fn use_edge_swipe(on_swipe: Callback, options: EdgeSwipeOptions) -> Swipe {
    let direction = use_direction();
    let mut viewport = use_signal(|| None::<f64>);
    // An inner scroller (code block, tab list) with no room would take the band's sideways pan (2170).
    let holding = use_subscription_slot::<dyn ScrollSubscription>();
    let rtl = direction.is_rtl();
    let decide = use_callback(move |event: SwipeEvent| {
        edge_swipe_opens(
            event.start.x,
            event.direction,
            *viewport.peek(),
            &options,
            direction.is_rtl(),
        )
    });
    // A swipe that beat the viewport measurement waits for it.
    let mut waiting = use_signal(|| None::<SwipeEvent>);
    // The press a drag handle inside took: it drags, it never opens (4741).
    let mut claimed = use_signal(|| None::<PointerId>);
    // Whether the press an app's `touch-action: none` box or a scroller with room keeps (4800, 5311),
    // the current press, and whether a script reports: in a WebView its word lands late (5331).
    let verdict = use_signal(|| None::<(PointerId, bool)>);
    let mut pressed = use_signal(|| None::<PointerId>);
    let script_runs = use_signal(|| false);
    // By the pointer, or after its cancel by the touch the browser took from it.
    let on_track = use_callback(move |event: SwipeEvent| {
        if claimed.peek().is_some() {
            return;
        }
        match press_gate(*script_runs.peek(), *pressed.peek(), *verdict.peek()) {
            PressGate::Open => {}
            PressGate::Refused => return,
            PressGate::Wait => {
                waiting.set(Some(event));
                return;
            }
        }
        match decide.call(event) {
            Some(true) => on_swipe.call(()),
            Some(false) => {}
            None => waiting.set(Some(event)),
        }
    });
    use_effect(use_reactive!(|(options, rtl)| {
        holding.clear();
        let mut script_runs = script_runs;
        script_runs.set(false);
        holding.set(hold_edge_pan(
            EdgeBand {
                inset: options.inset,
                width: options.width,
                left: (options.edge == SwipeEdge::Start) != rtl,
                distance: options.distance,
            },
            Box::new(move |[x, y, dx, dy]| {
                let delta = DragPoint { x: dx, y: dy };
                if let Some(direction) = swipe_direction(delta, options.distance) {
                    on_track.call(SwipeEvent {
                        direction,
                        start: DragPoint { x, y },
                        delta,
                    });
                }
            }),
            Box::new(move |pointer_id, refuses| {
                if pointer_id == SCRIPT_READY {
                    let mut script_runs = script_runs;
                    script_runs.set(true);
                    return;
                }
                let mut verdict = verdict;
                verdict.set(Some((PointerId::from_raw(pointer_id), refuses)));
                let parked = *waiting.peek();
                if let Some(event) = parked {
                    let mut waiting = waiting;
                    waiting.set(None);
                    on_track.call(event);
                }
            }),
        ));
    }));
    let swipe = use_swipe_inner(
        on_track,
        SwipeOptions {
            distance: options.distance,
        },
        false,
    );

    let mut held = use_signal(|| None::<Held>);
    let onpointermove = use_callback(move |event: PointerEvent| {
        if *claimed.peek() == Some(event.pointer_id()) {
            return;
        }
        let current = *held.peek();
        if let Some(mut current) = current
            && current.pointer_id == event.pointer_id()
        {
            if current.holding.is_none() {
                let at = event.client_coordinates();
                let delta = DragPoint {
                    x: at.x - current.start.x,
                    y: at.y - current.start.y,
                };
                current.holding = holds_pan(delta, (options.edge == SwipeEdge::Start) != rtl);
                if current.holding.is_some() {
                    held.set(Some(current));
                }
            }
            if current.holding == Some(true) {
                event.prevent_default();
            }
        }
        swipe.onpointermove.call(event);
    });
    let end = move |handler: Callback<PointerEvent>| {
        use_callback(move |event: PointerEvent| {
            if held.peek().is_some() {
                held.set(None);
            }
            // A verdict that never came opens nothing. A swipe waiting for the viewport still may.
            let gate = press_gate(*script_runs.peek(), *pressed.peek(), *verdict.peek());
            if gate == PressGate::Wait && waiting.peek().is_some() {
                waiting.set(None);
            }
            handler.call(event);
        })
    };
    let onpointerup = end(swipe.onpointerup);
    let onpointercancel = end(swipe.onpointercancel);

    let onpointerdown = use_callback(move |event: PointerEvent| {
        if waiting.peek().is_some() {
            waiting.set(None);
        }
        if *pressed.peek() != Some(event.pointer_id()) {
            pressed.set(Some(event.pointer_id()));
        }
        let claim = take_press_claim(event.pointer_id()).then_some(event.pointer_id());
        if claim != *claimed.peek() {
            claimed.set(claim);
        }
        if claim.is_some() {
            if held.peek().is_some() {
                held.set(None);
            }
            return;
        }
        if holds_edge_pan_by_pointer() {
            let at = event.client_coordinates();
            let touch = event.is_primary() && event.pointer_type() != "mouse";
            // No script on Blitz: its hit test finds the app's `touch-action: none` box (4814).
            // Blitz reuses a finger's pointer id, so each press sets or clears it.
            let left = (options.edge == SwipeEdge::Start) != rtl;
            let refuses = touch && refuses_edge_swipe(&event, left);
            let said = Some((event.pointer_id(), refuses));
            if *verdict.peek() != said {
                let mut verdict = verdict;
                verdict.set(said);
            }
            let next =
                (touch && !refuses && in_band(at.x, *viewport.peek(), &options, rtl) == Some(true))
                    .then_some(Held {
                        pointer_id: event.pointer_id(),
                        start: DragPoint { x: at.x, y: at.y },
                        holding: None,
                    });
            if next != *held.peek() {
                held.set(next);
            }
        }
        swipe.onpointerdown.call(event);
        let Some(document) = platform::document() else {
            return;
        };
        // Measured at each press: a rotation or a resize changes it.
        let size = document.viewport();
        spawn(async move {
            let Ok(size) = size.await else {
                return;
            };
            viewport.set(Some(size.width));
            let held = *waiting.peek();
            if let Some(event) = held {
                waiting.set(None);
                on_track.call(event);
            }
        });
    });

    Swipe {
        onpointerdown,
        onpointermove,
        onpointerup,
        onpointercancel,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64) -> DragPoint {
        DragPoint { x, y }
    }

    #[test]
    fn a_swipe_waits_for_the_running_scripts_word_on_its_press() {
        // The refusal lands after the 48 px (5331): the swipe must not open before it.
        assert_eq!(
            press_gate(true, Some(PointerId::from_raw(7)), None),
            PressGate::Wait
        );
        assert_eq!(
            press_gate(
                true,
                Some(PointerId::from_raw(7)),
                Some((PointerId::from_raw(6), true))
            ),
            PressGate::Wait
        );
        assert_eq!(
            press_gate(
                true,
                Some(PointerId::from_raw(7)),
                Some((PointerId::from_raw(6), false))
            ),
            PressGate::Wait
        );
        assert_eq!(
            press_gate(
                true,
                Some(PointerId::from_raw(7)),
                Some((PointerId::from_raw(7), true))
            ),
            PressGate::Refused
        );
        assert_eq!(
            press_gate(
                true,
                Some(PointerId::from_raw(7)),
                Some((PointerId::from_raw(7), false))
            ),
            PressGate::Open
        );
    }

    #[test]
    fn with_no_script_a_swipe_does_not_wait() {
        assert_eq!(
            press_gate(false, Some(PointerId::from_raw(7)), None),
            PressGate::Open
        );
        assert_eq!(
            press_gate(
                false,
                Some(PointerId::from_raw(7)),
                Some((PointerId::from_raw(6), true))
            ),
            PressGate::Open
        );
        // Blitz's own hit test says it at the press.
        assert_eq!(
            press_gate(
                false,
                Some(PointerId::from_raw(7)),
                Some((PointerId::from_raw(7), true))
            ),
            PressGate::Refused
        );
    }

    #[test]
    fn a_swipe_needs_the_distance_on_its_dominant_axis() {
        assert_eq!(swipe_direction(at(47.0, 0.0), 48.0), None);
        assert_eq!(
            swipe_direction(at(48.0, 10.0), 48.0),
            Some(SwipeDirection::Right)
        );
        assert_eq!(
            swipe_direction(at(-60.0, 59.0), 48.0),
            Some(SwipeDirection::Left)
        );
        assert_eq!(
            swipe_direction(at(20.0, -50.0), 48.0),
            Some(SwipeDirection::Up)
        );
        assert_eq!(
            swipe_direction(at(0.0, 90.0), 48.0),
            Some(SwipeDirection::Down)
        );
        // A diagonal is neither.
        assert_eq!(swipe_direction(at(60.0, 60.0), 48.0), None);
    }

    #[test]
    fn a_press_starts_over_a_track_that_never_ended() {
        let stale = Some(Track {
            pointer_id: PointerId::from_raw(3),
            start: at(70.0, 400.0),
            done: true,
        });
        let fresh = Track {
            pointer_id: PointerId::from_raw(4),
            start: at(60.0, 300.0),
            done: false,
        };
        assert_eq!(
            track_after_down(stale, true, false, PointerId::from_raw(4), at(60.0, 300.0)),
            Some(fresh)
        );
        // A second finger drops the press; a mouse leaves it.
        assert_eq!(
            track_after_down(
                Some(fresh),
                false,
                false,
                PointerId::from_raw(5),
                at(0.0, 0.0)
            ),
            None
        );
        assert_eq!(
            track_after_down(
                Some(fresh),
                true,
                true,
                PointerId::from_raw(1),
                at(0.0, 0.0)
            ),
            Some(fresh)
        );
        assert_eq!(
            track_after_down(None, true, true, PointerId::from_raw(1), at(0.0, 0.0)),
            None
        );
    }

    #[test]
    fn a_band_touch_holds_the_pan_only_on_an_inward_first_move() {
        assert_eq!(holds_pan(at(2.0, -1.0), true), None);
        assert_eq!(holds_pan(at(15.0, 1.0), true), Some(true));
        // Up the page, outward, or mirrored at the right edge.
        assert_eq!(holds_pan(at(0.0, -15.0), true), Some(false));
        assert_eq!(holds_pan(at(-15.0, 0.0), true), Some(false));
        assert_eq!(holds_pan(at(-15.0, 0.0), false), Some(true));
    }

    fn opens(x: f64, direction: SwipeDirection, edge: SwipeEdge, rtl: bool) -> Option<bool> {
        let options = EdgeSwipeOptions {
            edge,
            inset: 50.0,
            width: 48.0,
            ..EdgeSwipeOptions::default()
        };
        edge_swipe_opens(x, direction, Some(400.0), &options, rtl)
    }

    #[test]
    fn the_band_sits_past_the_back_zone_at_the_start_edge() {
        use SwipeDirection::{Left, Right};
        assert_eq!(opens(60.0, Right, SwipeEdge::Start, false), Some(true));
        assert_eq!(opens(98.0, Right, SwipeEdge::Start, false), Some(true));
        // Inside the system's back zone, past the band, the wrong way.
        assert_eq!(opens(40.0, Right, SwipeEdge::Start, false), Some(false));
        assert_eq!(opens(120.0, Right, SwipeEdge::Start, false), Some(false));
        assert_eq!(opens(60.0, Left, SwipeEdge::Start, false), Some(false));
    }

    #[test]
    fn rtl_and_the_end_edge_mirror_the_band() {
        use SwipeDirection::{Left, Right};
        assert_eq!(opens(340.0, Left, SwipeEdge::Start, true), Some(true));
        assert_eq!(opens(60.0, Right, SwipeEdge::Start, true), Some(false));
        assert_eq!(opens(340.0, Left, SwipeEdge::End, false), Some(true));
        assert_eq!(opens(60.0, Right, SwipeEdge::End, true), Some(true));
        assert_eq!(opens(380.0, Left, SwipeEdge::End, false), Some(false));
    }

    #[test]
    fn the_right_edge_waits_for_the_viewport() {
        let options = EdgeSwipeOptions::default();
        assert_eq!(
            edge_swipe_opens(340.0, SwipeDirection::Left, None, &options, true),
            None
        );
        assert_eq!(
            edge_swipe_opens(70.0, SwipeDirection::Right, None, &options, false),
            Some(true)
        );
    }
}
