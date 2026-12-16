use dioxus::prelude::*;

use crate::{
    CssLayer,
    components::{
        common::{
            HtmlTag, Input, Part, ResponsiveScale, States, Variables, base_color, base_props,
            label_color, names_itself, parts_enum, print_exact_sx, use_name_warning, variables,
            warning_edge,
        },
        form::{SliderSegment, segment_filled, track_segments},
        layout::use_box,
    },
    hooks::{use_css, use_formats, use_localization, use_range_css, use_theme},
    localization::fill,
    sx::{FORCED_COLORS, REDUCED_MOTION, StaticSx, Sx, ThemeAwareValue, sx},
    theme::{
        Color, ColorShade, ColorValue, CssVar, INDETERMINATE_WIDTH, PROGRESS_BAR_ANIMATION,
        PROGRESS_BAR_ANIMATION_RTL, PROGRESS_BAR_COLOR, PROGRESS_BAR_FILL,
        PROGRESS_BAR_INDETERMINATE_STATE, PROGRESS_BAR_RADIUS, PROGRESS_BAR_SIZE,
        PROGRESS_BAR_TRACK, PROGRESS_BAR_TRANSITION, ProgressBarDefaults, Responsive, Size,
        SizeCss,
    },
    utils::warn,
};

use super::progress_value::{
    aria_number, fraction, percentage, percentage_text, value_max, value_now,
};

/// Its own state, as an `Sx` condition cannot say "not indeterminate".
const DETERMINATE_STATE: &str = "determinate";

const SWEEP_DURATION: &str = "1.4s";

/// The whole inset shadow, unset for most fills, so they paint none.
const PROGRESS_BAR_EDGE: CssVar = CssVar::new("--lsx-progress-bar-edge");

const SEGMENTED_STATE: &str = "segmented";
/// A segment's start and length as 0-1 fractions, and how much of it is filled.
const PROGRESS_BAR_SEGMENT_AT: CssVar = CssVar::new("--lsx-progress-bar-segment-at");
const PROGRESS_BAR_SEGMENT_SPAN: CssVar = CssVar::new("--lsx-progress-bar-segment-span");
const PROGRESS_BAR_SEGMENT_FILLED: CssVar = CssVar::new("--lsx-progress-bar-segment-filled");
/// The first and last segment reach the track's ends: no half gap outside them.
const PROGRESS_BAR_SEGMENT_REACH_START: CssVar =
    CssVar::new("--lsx-progress-bar-segment-reach-start");
const PROGRESS_BAR_SEGMENT_REACH_END: CssVar = CssVar::new("--lsx-progress-bar-segment-reach-end");
/// As Slider's; a literal, as a theme field breaks `ProgressBarDefaults` literals.
const SEGMENT_GAP: &str = "2px";

static PROGRESS_BAR_TRACK_SX: StaticSx = StaticSx::new(|| {
    ProgressBarDefaults::theme_vars()
        .and(print_exact_sx())
        .display("block")
        .width("100%")
        // Clips the fill's square corners to the track's radius.
        .overflow("hidden")
        .height(PROGRESS_BAR_SIZE.value())
        .border_radius(PROGRESS_BAR_RADIUS.value())
        .background(PROGRESS_BAR_TRACK.value())
        // Forced colours drop the background but paint a transparent outline
        // (todo 506).
        .outline("1px solid transparent")
        // The gaps show through, and each segment draws its own edge.
        .when(
            SEGMENTED_STATE,
            sx().position("relative")
                .overflow("visible")
                .background("transparent")
                .outline("none"),
        )
});

/// The fill's paint, shared by the plain fill and a segment's.
fn fill_paint_sx() -> Sx {
    sx().background(
        PROGRESS_BAR_COLOR.value_or(ColorValue::Text(Color::Primary, ColorShade::S6).value()),
    )
    .box_shadow(PROGRESS_BAR_EDGE.value_or("none"))
    .media(FORCED_COLORS, sx().background("Highlight"))
}

static PROGRESS_BAR_SEGMENTS_SX: StaticSx = StaticSx::new(|| {
    sx().position("absolute")
        .top("0")
        .right("0")
        .bottom("0")
        .left("0")
});

/// Placed by exact fractions, as Slider's segments, so the gaps sit on the starts.
static PROGRESS_BAR_SEGMENT_SX: StaticSx = StaticSx::new(|| {
    let start = PROGRESS_BAR_SEGMENT_REACH_START.value_or("0px");
    let end = PROGRESS_BAR_SEGMENT_REACH_END.value_or("0px");
    let at = format!(
        "calc({} * 100% + {SEGMENT_GAP} / 2 - {start})",
        PROGRESS_BAR_SEGMENT_AT.value_or("0")
    );
    let reach = format!("calc({SEGMENT_GAP} / 2)");
    sx().position("absolute")
        .top("0")
        .bottom("0")
        .left(at.clone())
        .width(format!(
            "calc({} * 100% - {SEGMENT_GAP} + {start} + {end})",
            PROGRESS_BAR_SEGMENT_SPAN.value_or("0")
        ))
        .overflow("hidden")
        .border_radius(PROGRESS_BAR_RADIUS.value())
        .background(PROGRESS_BAR_TRACK.value())
        .outline("1px solid transparent")
        .selector(
            "&:first-child",
            sx().var(PROGRESS_BAR_SEGMENT_REACH_START, reach.clone()),
        )
        .selector(
            "&:last-child",
            sx().var(PROGRESS_BAR_SEGMENT_REACH_END, reach),
        )
        .rtl(sx().left("auto").right(at))
});

static PROGRESS_BAR_SEGMENT_FILL_SX: StaticSx = StaticSx::new(|| {
    fill_paint_sx()
        .position("absolute")
        .top("0")
        .bottom("0")
        .left("0")
        .width(format!(
            "calc({} * 100%)",
            PROGRESS_BAR_SEGMENT_FILLED.value_or("0")
        ))
        .transition(format!(
            "width {} ease",
            PROGRESS_BAR_TRANSITION.value_or("100ms")
        ))
        .media(REDUCED_MOTION, sx().transition("none"))
        .rtl(sx().left("auto").right("0"))
});

static PROGRESS_BAR_FILL_SX: StaticSx = StaticSx::new(|| {
    fill_paint_sx()
        .height("100%")
        .border_radius("inherit")
        .when(
            DETERMINATE_STATE,
            sx().width(PROGRESS_BAR_FILL.value_or("0%"))
                .transition(format!(
                    "width {} ease",
                    PROGRESS_BAR_TRANSITION.value_or("100ms")
                ))
                .media(REDUCED_MOTION, sx().transition("none")),
        )
        .when(
            PROGRESS_BAR_INDETERMINATE_STATE,
            sweep_sx(PROGRESS_BAR_ANIMATION)
                .width(INDETERMINATE_WIDTH)
                .rtl(sweep_sx(PROGRESS_BAR_ANIMATION_RTL))
                // A frozen sweep would read as 25% done; a striped full bar says "busy,
                // amount unknown" in the full fill colour, so it keeps 3:1 (todo 2402).
                .media(
                    REDUCED_MOTION,
                    // Beats the sweep's last frame, which Blitz keeps after the animation ends.
                    sx().transform("none !important")
                        .width("100%")
                        .mask_image(INDETERMINATE_STRIPES),
                ),
        )
});

/// Masks, not paints, so forced colours keep them on the `Highlight` fill.
const INDETERMINATE_STRIPES: &str =
    "repeating-linear-gradient(45deg, #000 0 4px, transparent 4px 8px)";

fn sweep_sx(keyframes: &str) -> Sx {
    sx().animation(format!("{keyframes} {SWEEP_DURATION} ease-in-out infinite"))
        .media(REDUCED_MOTION, sx().animation("none"))
}

/// The text role: it reads at 4.5:1 on the page, so the bar clears 3:1 on its track (todo 1577).
/// `label_color`, as a `muted` fill needs the role too (todo 5303).
fn fill_paint(color: &ThemeAwareValue) -> Option<String> {
    label_color(color)
}

/// Yellow stays under 3:1 on a light track even in the text role, so warning gets an
/// inset edge in ink: its contrast var turns white in some themes (todo 2033).
fn fill_edge(color: &ThemeAwareValue) -> Option<String> {
    warning_edge(color).map(|ink| format!("inset 0 0 0 1px {ink}"))
}

fn progress_bar_variables(color: &ThemeAwareValue, fill: Option<String>) -> Variables {
    variables()
        .with(PROGRESS_BAR_COLOR, fill_paint(color))
        .with(PROGRESS_BAR_EDGE, fill_edge(color))
        .with(PROGRESS_BAR_FILL, fill)
}

parts_enum! {
    /// [`ProgressBar`]'s inner parts, for its `parts` prop. The root is the track.
    pub enum ProgressBarPart {
        /// The drawn share, or the indeterminate sweep.
        Fill = "fill" => "& > [data-slot='fill']",
        /// The row of segments a `segments` bar draws instead of the fill.
        Segments = "segments" => "& > [data-slot='segments']",
        /// One stretch of a segmented bar.
        Segment = "segment" => "& > [data-slot='segments'] > [data-slot='segment']",
        /// The filled part of a segment.
        SegmentFill = "segment-fill" => "& > [data-slot='segments'] > [data-slot='segment'] > [data-slot='segment-fill']",
    }
}

/// A stretch of a segmented [`ProgressBar`], from `start` to the next
/// segment's start or `max`, as a [`SliderSegment`].
#[derive(Clone, Debug, PartialEq)]
pub struct ProgressBarSegment {
    pub start: f64,
    pub label: Option<String>,
}

impl ProgressBarSegment {
    pub fn new(start: f64) -> Self {
        Self { start, label: None }
    }

    pub fn labeled(start: f64, label: impl Into<String>) -> Self {
        Self {
            start,
            label: Some(label.into()),
        }
    }
}

impl From<f64> for ProgressBarSegment {
    fn from(start: f64) -> Self {
        Self::new(start)
    }
}

base_props! {
    parts(ProgressBarPart);
    pub struct ProgressBarProps {
        /// Current progress, clamped into `min..=max`. `None` is indeterminate.
        #[props(into)]
        value: Option<f64>,
        /// Range start.
        #[props(default = 0.0)]
        min: f64,
        /// Range end.
        #[props(default = 100.0)]
        max: f64,
        /// The fill. A theme color name paints its text shade, darker on a light page so
        /// the bar stands out from its track; a literal CSS color paints as given.
        #[props(default, into)]
        color: Input<ThemeAwareValue>,
        /// Track thickness. Per breakpoint too: `responsive(Size::Xs).md(Size::Md)`.
        #[props(default, into)]
        size: Input<Responsive<Size>>,
        /// Corner of the track and the fill: a size word or any CSS, as `radius: "0"`.
        /// Per breakpoint too: `responsive(Size::Xs).md(Size::Xl)`.
        #[props(default, into)]
        radius: Input<Responsive<ThemeAwareValue>>,
        /// Announced instead of the percentage, e.g. `"4.2 MB of 12 MB"`.
        #[props(default, into)]
        aria_valuetext: Option<String>,
        /// Splits the track into stretches with gaps, each from its `start` to the next,
        /// as a Slider's. The label of the stretch the value is in follows the default
        /// percentage in `aria-valuetext`. Indeterminate, the plain sweep runs.
        #[props(default)]
        segments: Vec<ProgressBarSegment>,
    }
}

/// A determinate or indeterminate progress bar. Give it an accessible name.
///
/// ```no_run
/// # use dioxus::prelude::*;
/// # use libero::components::ProgressBar;
/// # fn app() -> Element {
/// # let downloaded = use_signal(|| 0u64);
/// # let total = use_signal(|| 100u64);
/// # rsx! {
/// ProgressBar {
///     aria_label: "Downloading update",
///     value: downloaded() as f64,
///     max: total() as f64,
///     size: "lg",
///     color: "success",
/// }
/// # } }
/// ```
///
/// Docs: <https://libero-ui.dev/feedback/progress-bar>
#[component]
pub fn ProgressBar(props: ProgressBarProps) -> Element {
    let theme = use_theme();
    let mut attributes = props.attributes;
    let named = names_itself(&attributes);
    use_name_warning(
        named,
        "ProgressBar: no `aria_label` or `aria-labelledby`, so it is announced as just \
         \"progress bar\" and a percentage.",
    );
    if !named {
        attributes.retain(|attribute| !matches!(attribute.name, "aria-label" | "aria-labelledby"));
    }
    let color = props
        .color
        .as_ref()
        .cloned()
        .unwrap_or_else(|| ThemeAwareValue::from(theme.progress_bar.color));
    let color = base_color("ProgressBar", Some(&color));

    let sizes = props.size.copied_or(theme.progress_bar.size.into());
    let radius = ResponsiveScale::new(
        props.radius.as_ref(),
        theme.progress_bar.radius,
        SizeCss::RADIUS,
    );

    let fraction = props
        .value
        .map(|value| fraction("ProgressBar", value, props.min, props.max));
    let percentage = fraction.map(percentage);
    let (segments, stage) = match fraction {
        Some(filled) if !props.segments.is_empty() => {
            segment_pieces(&props.segments, props.min, props.max, filled)
        }
        _ => (Vec::new(), None),
    };
    // A labelled stretch names itself after the percentage, as on `Slider` (todo 2403).
    let segment_text = use_localization().slider.segment;
    let formats = use_formats();
    let text = fraction.map(|fraction| percentage_text(fraction, formats));
    let default_text = match (text, stage) {
        (Some(value), Some(stage)) => Some(fill(
            segment_text,
            &[("value", &value), ("segment", &stage)],
        )),
        (text, _) => text,
    };
    let segmented = !segments.is_empty();

    let states: Input<States> = props
        .states
        .unwrap_or_default()
        .responsive(&sizes, |size| size.state_name())
        .responsive(&radius.steps, |size| size.radius_state_name())
        .with(DETERMINATE_STATE, fraction.is_some())
        .with(PROGRESS_BAR_INDETERMINATE_STATE, fraction.is_none())
        .with(SEGMENTED_STATE, segmented)
        .into();

    // On the track, where the radius var and its `per_radius` reset live.
    let vars: Input<Variables> = progress_bar_variables(&color, percentage)
        .with(SizeCss::RADIUS.override_var(), radius.custom_css())
        .into();
    let mut copies = sizes.range_copies(|size| size.state_name(), ProgressBarDefaults::size_sx);
    copies.extend(radius.steps.range_copies(
        |size| size.radius_state_name(),
        ProgressBarDefaults::radius_sx,
    ));
    use_range_css(&PROGRESS_BAR_TRACK_SX, copies);
    let own_sx = radius.with_own(&props.sx);

    // Its own `data-state`: a child inherits vars but not state.
    let fill = use_box()
        .framework_sx(&PROGRESS_BAR_FILL_SX)
        .states(&states)
        .prepare()
        .attr("data-slot", ProgressBarPart::Fill.slot())
        .attr("aria-hidden", "true");
    let segments_class = use_css(Some(&PROGRESS_BAR_SEGMENTS_SX), CssLayer::Framework);
    let segment_class = use_css(Some(&PROGRESS_BAR_SEGMENT_SX), CssLayer::Framework);
    let segment_fill_class = use_css(Some(&PROGRESS_BAR_SEGMENT_FILL_SX), CssLayer::Framework);
    let inner = match segmented {
        false => fill.render(HtmlTag::Div, Vec::new(), ()),
        true => rsx! {
            div { class: segments_class, "data-slot": ProgressBarPart::Segments.slot(), "aria-hidden": "true",
                for piece in segments {
                    span { class: segment_class.clone(), "data-slot": ProgressBarPart::Segment.slot(), style: piece.at,
                        span {
                            class: segment_fill_class.clone(),
                            "data-slot": ProgressBarPart::SegmentFill.slot(),
                            style: piece.filled,
                        }
                    }
                }
            }
        },
    };

    let track = use_box()
        .framework_sx(&PROGRESS_BAR_TRACK_SX)
        .class(&props.class)
        .visibility(&props.hidden_from, &props.visible_from)
        .sx(own_sx.as_ref().unwrap_or(&props.sx))
        .parts(&props.parts)
        .states(&states)
        .variables(&vars)
        .prepare()
        .attr("role", "progressbar")
        .attr("aria-valuemin", aria_number(props.min))
        .attr(
            "aria-valuemax",
            aria_number(value_max(props.min, props.max)),
        )
        // Omitted while indeterminate, as ARIA requires.
        .attr(
            "aria-valuenow",
            props
                .value
                .and_then(|value| aria_number(value_now(value, props.min, props.max))),
        );

    // The percentage is only a default: a spread `aria-valuetext` beats it.
    let track = match props.aria_valuetext {
        Some(text) => track.attr("aria-valuetext", text),
        None => track.attr_default("aria-valuetext", default_text),
    };

    track.render(HtmlTag::Div, attributes, inner)
}

/// One segment's place and fill, as inline vars.
#[derive(Clone, Debug, PartialEq)]
struct SegmentPiece {
    at: String,
    filled: String,
}

/// Normalised as Slider's (sorted, out-of-range and repeated starts dropped); `filled` is
/// the drawn share of the whole track. Also the label of the stretch the value is in.
fn segment_pieces(
    segments: &[ProgressBarSegment],
    min: f64,
    max: f64,
    filled: f64,
) -> (Vec<SegmentPiece>, Option<String>) {
    let given: Vec<SliderSegment> = segments
        .iter()
        .map(|segment| SliderSegment {
            start: segment.start,
            label: segment.label.clone(),
        })
        .collect();
    let (stretches, dropped) = track_segments(&given, min, max);
    if dropped {
        warn(
            "ProgressBar: a segment starting outside `min..max`, or at another's start, is dropped.",
        );
    }
    let value = min + filled * (max - min);
    let stage = stretches
        .iter()
        .rev()
        .find(|stretch| stretch.start <= value)
        .and_then(|stretch| stretch.label.clone());
    let pieces = stretches
        .iter()
        .map(|stretch| {
            let (start, end) = (
                (stretch.start - min) / (max - min),
                (stretch.end - min) / (max - min),
            );
            SegmentPiece {
                at: variables()
                    .with(PROGRESS_BAR_SEGMENT_AT, Some(start.to_string()))
                    .with(PROGRESS_BAR_SEGMENT_SPAN, Some((end - start).to_string()))
                    .render(),
                filled: variables()
                    .with(
                        PROGRESS_BAR_SEGMENT_FILLED,
                        Some(segment_filled(start, end, filled).to_string()),
                    )
                    .render(),
            }
        })
        .collect();
    (pieces, stage)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The slot names are public: a rename here is a breaking change.
    #[test]
    fn the_part_table_is_stable() {
        let table: Vec<_> = ProgressBarPart::ALL
            .iter()
            .map(|part| (part.slot(), part.selector()))
            .collect();

        assert_eq!(
            table,
            [
                ("fill", "& > [data-slot='fill']"),
                ("segments", "& > [data-slot='segments']"),
                (
                    "segment",
                    "& > [data-slot='segments'] > [data-slot='segment']"
                ),
                (
                    "segment-fill",
                    "& > [data-slot='segments'] > [data-slot='segment'] > [data-slot='segment-fill']"
                ),
            ]
        );
    }

    /// Todo 2167: led from `min`, out-of-range starts dropped, filled up to the value.
    #[test]
    fn the_segments_split_the_range_and_fill_up_to_the_value() {
        let (pieces, stage) = segment_pieces(
            &[
                ProgressBarSegment::labeled(50.0, "Upload"),
                ProgressBarSegment::new(150.0),
            ],
            0.0,
            100.0,
            0.75,
        );
        // Todo 2403: the value at 75 sits in the labelled stretch.
        assert_eq!(stage.as_deref(), Some("Upload"));
        let var = |name: CssVar, value: &str| format!("{}:{value};", name.name());
        assert_eq!(pieces.len(), 2, "{pieces:?}");
        assert!(
            pieces[0]
                .at
                .contains(&var(PROGRESS_BAR_SEGMENT_SPAN, "0.5"))
        );
        assert!(
            pieces[0]
                .filled
                .contains(&var(PROGRESS_BAR_SEGMENT_FILLED, "1"))
        );
        assert!(pieces[1].at.contains(&var(PROGRESS_BAR_SEGMENT_AT, "0.5")));
        assert!(
            pieces[1]
                .filled
                .contains(&var(PROGRESS_BAR_SEGMENT_FILLED, "0.5"))
        );
    }

    #[test]
    fn an_unlabelled_stretch_names_no_stage() {
        let (_, stage) = segment_pieces(
            &[
                ProgressBarSegment::new(0.0),
                ProgressBarSegment::labeled(50.0, "Upload"),
            ],
            0.0,
            100.0,
            0.25,
        );
        assert_eq!(stage, None);
    }

    /// Todo 1577: the bar has no text, so its fill needs 3:1 on the track and the page (1.4.11).
    #[test]
    fn every_shipped_fill_reaches_3_to_1_on_its_track_and_page() {
        use crate::{
            components::feedback::progress_value::sheet_hex,
            css::Stylesheet,
            theme::{ColorCss, HexColor, ThemeSet},
        };

        let mut short = Vec::new();
        for set in ThemeSet::CATALOGUE {
            for theme in [Some(set.light_theme()), set.dark_theme()]
                .into_iter()
                .flatten()
            {
                let css = Stylesheet::from(theme).as_str().to_string();
                let hex = |value: String| sheet_hex(&css, value);
                let track = hex(ColorCss::MUTED.value(ProgressBarDefaults::DEFAULT.track_shade));
                for name in [
                    "primary",
                    "secondary",
                    "error",
                    "info",
                    "success",
                    "warning",
                    "neutral",
                    "muted",
                ] {
                    let color = base_color("ProgressBar", Some(&ThemeAwareValue::from(name)));
                    let reach = |paint: HexColor| {
                        paint
                            .contrast_ratio(track)
                            .min(paint.contrast_ratio(theme.surface))
                    };
                    let fill = reach(hex(fill_paint(&color).expect("a palette colour")));
                    // An edged fill counts when either its body or its edge clears.
                    let edge = fill_edge(&color).map(|edge| {
                        reach(hex(edge.trim_start_matches("inset 0 0 0 1px ").to_string()))
                    });
                    let ratio = fill.max(edge.unwrap_or(0.0));
                    if ratio < 3.0 {
                        let scheme = theme.surface.color_scheme();
                        short.push(format!("{} {scheme} {name}: {ratio:.2}:1", set.name()));
                    }
                }
            }
        }
        // Warning clears by its edge (todo 2033).
        assert!(
            short.is_empty(),
            "the shipped fills' contrast moved: {short:?}"
        );
    }

    /// Todo 2402: the reduced-motion bar is the fill in stripes, not a blend, so the 1577
    /// ratios above hold for it. Todo 2401: right to left runs the mirrored sweep.
    #[test]
    fn the_indeterminate_fill_keeps_its_paint_and_mirrors_under_rtl() {
        use crate::{css::Stylesheet, theme::PROGRESS_BAR_KEYFRAMES};

        let css = Stylesheet::from(&PROGRESS_BAR_FILL_SX).as_str().to_string();
        assert!(!css.contains("opacity"), "{css}");
        assert!(
            css.contains(&format!("mask-image:{INDETERMINATE_STRIPES}")),
            "{css}"
        );
        assert!(
            css.contains(&format!("animation:{PROGRESS_BAR_ANIMATION_RTL} ")),
            "{css}"
        );
        assert!(
            PROGRESS_BAR_KEYFRAMES.contains(&format!("@keyframes {PROGRESS_BAR_ANIMATION_RTL}{{"))
        );
    }

    #[test]
    fn the_fill_percentage_is_only_written_when_there_is_one() {
        let color = ThemeAwareValue::from("primary");

        let determinate = progress_bar_variables(&color, Some("42%".to_string()));
        assert!(
            determinate
                .to_string()
                .contains(&format!("{}:42%;", PROGRESS_BAR_FILL.name()))
        );

        let indeterminate = progress_bar_variables(&color, None);
        assert!(!indeterminate.to_string().contains(PROGRESS_BAR_FILL.name()));
    }
}
