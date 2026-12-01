#[cfg(feature = "serde")]
use crate::config::LevelAlignment;
use crate::config::{ColorDepth, Icons, LevelLabels, Style, Theme};
use chrono::Local;
use chrono::format::Item;
use chrono::format::StrftimeItems;
use compact_str::CompactString;
use std::borrow::Cow;
use std::fmt;
use std::fmt::Write as _;
use std::sync::Arc;
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::Registry;
use tracing_subscriber::fmt::FormattedFields;
use tracing_subscriber::fmt::format::DefaultFields;
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::{FmtContext, FormatEvent};
use tracing_subscriber::registry::LookupSpan;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub(crate) mod stacktrace;
mod visitor;
use visitor::EventVisitor;

pub(crate) struct CustomFormatter(
    pub(crate) Arc<dyn FormatEvent<Registry, DefaultFields> + Send + Sync>,
);

impl FormatEvent<Registry, DefaultFields> for CustomFormatter {
    fn format_event(
        &self,
        ctx: &FmtContext<'_, Registry, DefaultFields>,
        writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        self.0.format_event(ctx, writer, event)
    }
}

const DEFAULT_PATH_WIDTH: usize = 28;

#[derive(Debug, Clone)]
#[non_exhaustive]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(from = "FormatterFields")
)]
pub struct Formatter {
    #[cfg(feature = "serde")]
    time_format: Option<String>,
    path_width: usize,
    show_path: bool,
    show_spans: bool,
    color_depth: ColorDepth,
    style: StyleConfig,
    #[cfg(feature = "serde")]
    #[serde(skip)]
    aligned_labels: Option<LabelConfig>,
    #[cfg_attr(feature = "serde", serde(skip))]
    colors: [owo_colors::DynColors; 14],
    #[cfg_attr(feature = "serde", serde(skip))]
    time_items: Vec<Item<'static>>,
}

impl Default for Formatter {
    fn default() -> Self {
        Self::new()
    }
}

impl Formatter {
    #[must_use]
    pub fn new() -> Self {
        let mut formatter = Self {
            #[cfg(feature = "serde")]
            time_format: None,
            path_width: DEFAULT_PATH_WIDTH,
            show_path: true,
            show_spans: true,
            color_depth: ColorDepth::TrueColor,
            style: StyleConfig::default(),
            #[cfg(feature = "serde")]
            aligned_labels: None,
            colors: [owo_colors::DynColors::Ansi(owo_colors::AnsiColors::Default); 14],
            time_items: StrftimeItems::new("%H:%M:%S").map(Item::to_owned).collect(),
        };
        formatter.update_colors();
        formatter
    }

    #[must_use]
    pub fn with_style(mut self, style: Style) -> Self {
        self.style = style.into();
        #[cfg(feature = "serde")]
        {
            self.aligned_labels = None;
        }
        self.update_colors();
        self
    }

    #[must_use]
    pub fn with_color_depth(mut self, depth: ColorDepth) -> Self {
        self.color_depth = depth;
        self.update_colors();
        self
    }

    #[must_use]
    pub const fn with_path_width(mut self, width: usize) -> Self {
        self.path_width = width;
        self
    }

    /// Timestamps use the local system timezone.
    #[must_use]
    pub fn with_time_format(mut self, fmt: impl AsRef<str>) -> Self {
        self.time_items = StrftimeItems::new(fmt.as_ref())
            .map(Item::to_owned)
            .collect();
        #[cfg(feature = "serde")]
        {
            self.time_format = Some(fmt.as_ref().to_owned());
        }
        self
    }

    #[must_use]
    pub const fn with_show_path(mut self, show: bool) -> Self {
        self.show_path = show;
        self
    }

    #[must_use]
    pub const fn with_show_spans(mut self, show: bool) -> Self {
        self.show_spans = show;
        self
    }

    fn update_colors(&mut self) {
        use owo_colors::{AnsiColors, DynColors, XtermColors};

        let Theme {
            accent,
            text,
            secondary,
            error,
            warn,
            info,
            debug,
            trace,
        } = self.style.theme;
        let [time, error_bg, warn_bg, info_bg, debug_bg, trace_bg] =
            [accent, error, warn, info, debug, trace].map(|color| {
                <(u8, u8, u8)>::from(
                    <[u8; 3]>::from(color).map(|channel| (u16::from(channel) * 4 / 5) as u8),
                )
            });
        let time = <(u8, u8, u8)>::from(<[u8; 3]>::from(time).map(|channel| channel - channel / 4));
        self.colors = [
            accent, text, secondary, error, warn, info, debug, trace, time, error_bg, warn_bg,
            info_bg, debug_bg, trace_bg,
        ]
        .map(|(r, g, b)| match self.color_depth {
            ColorDepth::TrueColor => DynColors::Rgb(r, g, b),
            ColorDepth::Ansi256 => {
                DynColors::Xterm(XtermColors::from(ansi_colours::ansi256_from_rgb((r, g, b))))
            }
            ColorDepth::Ansi16 => DynColors::Ansi(
                [
                    AnsiColors::Black,
                    AnsiColors::Red,
                    AnsiColors::Green,
                    AnsiColors::Yellow,
                    AnsiColors::Blue,
                    AnsiColors::Magenta,
                    AnsiColors::Cyan,
                    AnsiColors::White,
                    AnsiColors::BrightBlack,
                    AnsiColors::BrightRed,
                    AnsiColors::BrightGreen,
                    AnsiColors::BrightYellow,
                    AnsiColors::BrightBlue,
                    AnsiColors::BrightMagenta,
                    AnsiColors::BrightCyan,
                    AnsiColors::BrightWhite,
                ]
                .get(anstyle_lossy::rgb_to_ansi(
                    (r, g, b).into(),
                    anstyle_lossy::palette::Palette::default(),
                ) as usize)
                .copied()
                .unwrap_or(AnsiColors::White),
            ),
            ColorDepth::NoColor => DynColors::Ansi(AnsiColors::Default),
        });
    }
}

#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default)
)]
struct StyleConfig {
    theme: Theme,
    icons: IconConfig,
    labels: LabelConfig,
}

impl Default for StyleConfig {
    fn default() -> Self {
        Style::default().into()
    }
}

impl From<Style> for StyleConfig {
    fn from(style: Style) -> Self {
        Self {
            theme: style.theme,
            icons: style.icons.into(),
            labels: style.labels.into(),
        }
    }
}

#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default)
)]
struct IconConfig {
    name: Cow<'static, str>,
    bracket_open: Cow<'static, str>,
    bracket_close: Cow<'static, str>,
    time_bracket_open: Cow<'static, str>,
    time_bracket_close: Cow<'static, str>,
    separator: Cow<'static, str>,
    arrow: Cow<'static, str>,
    span_join: Cow<'static, str>,
}

impl Default for IconConfig {
    fn default() -> Self {
        Icons::default().into()
    }
}

impl From<Icons> for IconConfig {
    fn from(icons: Icons) -> Self {
        Self {
            name: icons.name.into(),
            bracket_open: icons.bracket_open.into(),
            bracket_close: icons.bracket_close.into(),
            time_bracket_open: icons.time_bracket_open.into(),
            time_bracket_close: icons.time_bracket_close.into(),
            separator: icons.separator.into(),
            arrow: icons.arrow.into(),
            span_join: icons.span_join.into(),
        }
    }
}

#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default)
)]
struct LabelConfig {
    error: Cow<'static, str>,
    warn: Cow<'static, str>,
    info: Cow<'static, str>,
    debug: Cow<'static, str>,
    trace: Cow<'static, str>,
    #[cfg(feature = "serde")]
    #[serde(skip_serializing_if = "Option::is_none")]
    alignment: Option<LevelAlignment>,
}

impl Default for LabelConfig {
    fn default() -> Self {
        LevelLabels::LONG.into()
    }
}

impl From<LevelLabels> for LabelConfig {
    fn from(labels: LevelLabels) -> Self {
        Self {
            error: labels.error.into(),
            warn: labels.warn.into(),
            info: labels.info.into(),
            debug: labels.debug.into(),
            trace: labels.trace.into(),
            #[cfg(feature = "serde")]
            alignment: None,
        }
    }
}

#[cfg(feature = "serde")]
impl LabelConfig {
    fn aligned(&self) -> Option<Self> {
        let alignment = self.alignment?;
        let labels = [
            &self.error,
            &self.warn,
            &self.info,
            &self.debug,
            &self.trace,
        ]
        .map(|label| label.trim_ascii());
        let width = labels.iter().map(|label| label.width()).max().unwrap_or(0);
        let [error, warn, info, debug, trace] = labels.map(|label| {
            let padding = " ".repeat(width.saturating_sub(label.width()));
            match alignment {
                LevelAlignment::Left => format!("{label}{padding}"),
                LevelAlignment::Right => format!("{padding}{label}"),
            }
            .into()
        });
        Some(Self {
            error,
            warn,
            info,
            debug,
            trace,
            alignment: None,
        })
    }
}

#[cfg(feature = "serde")]
#[derive(serde::Deserialize)]
struct FormatterFields {
    time_format: Option<String>,
    path_width: Option<usize>,
    show_path: Option<bool>,
    show_spans: Option<bool>,
    color_depth: Option<ColorDepth>,
    style: Option<StyleConfig>,
}

#[cfg(feature = "serde")]
impl From<FormatterFields> for Formatter {
    fn from(fields: FormatterFields) -> Self {
        let mut formatter = Self::new();
        if let Some(time_format) = fields.time_format {
            formatter = formatter.with_time_format(time_format);
        }
        if let Some(style) = fields.style {
            formatter.aligned_labels = style.labels.aligned();
            formatter.style = style;
        }
        formatter.path_width = fields.path_width.unwrap_or(formatter.path_width);
        formatter.show_path = fields.show_path.unwrap_or(formatter.show_path);
        formatter.show_spans = fields.show_spans.unwrap_or(formatter.show_spans);
        let color_depth = fields.color_depth.unwrap_or(formatter.color_depth);
        formatter.with_color_depth(color_depth)
    }
}

impl<S, N> FormatEvent<S, N> for Formatter
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> tracing_subscriber::fmt::FormatFields<'a> + 'static,
{
    fn format_event(
        &self,
        ctx: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        let icons = &self.style.icons;
        #[cfg(feature = "serde")]
        let labels = self.aligned_labels.as_ref().unwrap_or(&self.style.labels);
        #[cfg(not(feature = "serde"))]
        let labels = &self.style.labels;
        let [
            accent,
            text,
            secondary,
            error,
            warn,
            info,
            debug,
            trace,
            time_bg,
            error_bg,
            warn_bg,
            info_bg,
            debug_bg,
            trace_bg,
        ] = self.colors;
        let ansi = writer.has_ansi_escapes() && self.color_depth != ColorDepth::NoColor;
        let nerd = cfg!(feature = "nerd") && icons.name == "nerd";
        let decorated = icons.name == "unicode" || nerd;
        let frame_space = if decorated { " " } else { "" };
        let icon_space = if nerd { " " } else { "" };

        let (level_color, bg, level_label) = match *event.metadata().level() {
            Level::ERROR => (error, error_bg, &*labels.error),
            Level::WARN => (warn, warn_bg, &*labels.warn),
            Level::INFO => (info, info_bg, &*labels.info),
            Level::DEBUG => (debug, debug_bg, &*labels.debug),
            Level::TRACE => (trace, trace_bg, &*labels.trace),
        };
        let [accent, text, secondary] = [accent, text, secondary].map(|color| {
            if ansi {
                owo_colors::Style::new().color(color)
            } else {
                owo_colors::Style::new()
            }
        });
        let accent_dimmed = if ansi { accent.dimmed() } else { accent };
        let background = if ansi {
            owo_colors::Style::new()
                .on_color(bg)
                .color(owo_colors::AnsiColors::BrightWhite)
        } else {
            owo_colors::Style::new()
        };
        let level_outline = if ansi {
            owo_colors::Style::new().color(level_color)
        } else {
            owo_colors::Style::new()
        };
        #[cfg(feature = "nerd")]
        let (clock_icon, level_icon, file_icon) = if nerd {
            use nerd_font_symbols::fa;
            (
                fa::FA_CLOCK,
                match *event.metadata().level() {
                    Level::ERROR => fa::FA_CIRCLE_XMARK,
                    Level::WARN => fa::FA_TRIANGLE_EXCLAMATION,
                    Level::INFO => fa::FA_CIRCLE_INFO,
                    Level::DEBUG => fa::FA_BUG,
                    Level::TRACE => fa::FA_BINOCULARS,
                },
                fa::FA_FILE,
            )
        } else {
            ("", "", "")
        };
        #[cfg(not(feature = "nerd"))]
        let (clock_icon, level_icon, file_icon) = ("", "", "");
        let now = Local::now();
        let timestamp = now.format_with_items(self.time_items.iter());
        if nerd && ansi {
            write!(
                writer,
                "{}{}{}{}{}  ",
                owo_colors::Style::new()
                    .color(time_bg)
                    .style(&icons.time_bracket_open),
                owo_colors::Style::new()
                    .on_color(time_bg)
                    .color(owo_colors::AnsiColors::BrightWhite)
                    .style(format_args!(" {clock_icon} {timestamp} ")),
                owo_colors::Style::new()
                    .color(time_bg)
                    .on_color(bg)
                    .style(&icons.separator),
                background.style(format_args!(" {level_icon} {level_label} ")),
                owo_colors::Style::new()
                    .color(bg)
                    .style(&icons.time_bracket_close),
            )?;
        } else {
            let (time_open, time_close, separator) = if nerd {
                ("❬", "❭", "┊")
            } else {
                (
                    &*icons.time_bracket_open,
                    &*icons.time_bracket_close,
                    &*icons.separator,
                )
            };
            write!(
                writer,
                "{}{frame_space}{clock_icon}{icon_space}{} {} {}{}{} {}{frame_space} ",
                accent.style(time_open),
                text.style(timestamp),
                accent_dimmed.style(separator),
                level_outline.style(&icons.bracket_open),
                background.style(format_args!("{level_icon}{icon_space}{level_label}")),
                level_outline.style(&icons.bracket_close),
                accent.style(time_close),
            )?;
        }

        if self.show_path {
            if nerd {
                write!(writer, "{} ", accent_dimmed.style(file_icon))?;
            }
            let max_width = self.path_width;
            let source = event.metadata().file().unwrap_or("?");

            let mut rest = source;
            let tail = loop {
                match rest.split_once(['/', '\\']) {
                    Some(("src", tail)) if !tail.is_empty() => break tail,
                    Some((_, remainder)) => rest = remainder,
                    None => break source,
                }
            };

            let mut full = CompactString::with_capacity(tail.len() + 5);
            full.extend(tail.chars().map(|c| if c == '\\' { '/' } else { c }));
            write!(full, ":{}", event.metadata().line().unwrap_or(0))?;
            let mut start = 0;
            let mut ellipsis = false;
            if UnicodeWidthStr::width(full.as_str()) > max_width {
                start = full.rfind('/').map_or(0, |index| index + 1);
                let filename_start = start;
                let mut width = UnicodeWidthStr::width(&full[start..]);
                for component in full[..start.saturating_sub(1)].rsplit('/') {
                    let candidate_width = width + UnicodeWidthStr::width(component) + 1;
                    if candidate_width > max_width {
                        break;
                    }
                    start = start.saturating_sub(component.len() + 1);
                    width = candidate_width;
                }
                if start == filename_start {
                    ellipsis = max_width > 0;
                    start = full.len();
                    width = usize::from(ellipsis);
                    for (index, ch) in full.char_indices().rev() {
                        let char_width = ch.width().unwrap_or(0);
                        if width + char_width > max_width {
                            break;
                        }
                        width += char_width;
                        start = index;
                    }
                }
            }
            let path_text = &full[start..];
            write!(
                writer,
                "{}",
                (if ansi { text.dimmed() } else { text }).style(format_args!(
                    "{:padding$}{}{path_text}",
                    "",
                    if ellipsis { "…" } else { "" },
                    padding = max_width
                        .saturating_sub(UnicodeWidthStr::width(path_text) + usize::from(ellipsis))
                ))
            )?;
            write!(writer, " {} ", secondary.style(&icons.arrow))?;
        }

        let mut visitor = EventVisitor::default();
        event.record(&mut visitor);

        let mut sep = if let Some(msg) = visitor.message {
            write!(writer, "{}", text.style(msg))?;
            " "
        } else {
            ""
        };

        for (k, v) in &visitor.fields {
            write!(
                writer,
                "{sep}{}{}{}",
                secondary.style(k),
                accent.style("="),
                text.style(v)
            )?;
            sep = " ";
        }

        if self.show_spans
            && let Some(scope) = ctx
                .event_scope()
                .or_else(|| ctx.lookup_current().map(|s| s.scope()))
        {
            let mut iter = scope.from_root().peekable();

            if iter.peek().is_some() {
                let (span_open, span_close) = if decorated {
                    ("⟨", "⟩")
                } else {
                    ("[", "]")
                };
                write!(writer, " {}{frame_space}", secondary.style(span_open))?;

                while let Some(span) = iter.next() {
                    let is_last = iter.peek().is_none();
                    let span_style = if is_last || !ansi {
                        secondary
                    } else {
                        secondary.dimmed()
                    };

                    write!(writer, "{}", span_style.style(span.name()))?;

                    if let Some(fields) = span.extensions().get::<FormattedFields<N>>() {
                        let fields_str = fields.fields.as_str();
                        if !fields_str.is_empty() {
                            write!(writer, " {}", span_style.style(fields_str))?;
                        }
                    }

                    if !is_last {
                        write!(
                            writer,
                            "{frame_space}{} ",
                            accent_dimmed.style(&icons.span_join)
                        )?;
                    }
                }

                write!(writer, "{frame_space}{}", secondary.style(span_close))?;
            }
        }

        writeln!(writer)
    }
}

#[cfg(test)]
mod test;
