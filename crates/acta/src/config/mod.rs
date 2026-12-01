#[cfg(feature = "nerd")]
use nerd_font_symbols::{fa, ple};
#[cfg(feature = "file")]
use std::path::PathBuf;
use std::sync::Arc;
use tracing_subscriber::Registry;
use tracing_subscriber::fmt::format::DefaultFields;
use tracing_subscriber::fmt::writer::BoxMakeWriter;
use tracing_subscriber::fmt::{FormatEvent, MakeWriter};

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ColorDepth {
    TrueColor,
    Ansi256,
    Ansi16,
    NoColor,
}

#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "lowercase")
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum LevelAlignment {
    Left,
    Right,
}

#[macro_export]
macro_rules! level_labels {
    ($labels:expr $(,)?) => {
        $crate::level_labels!($labels, $crate::LevelAlignment::Left)
    };
    ($labels:expr, $alignment:expr $(,)?) => {
        $crate::level_labels!(@align $labels, $alignment; error, warn, info, debug, trace)
    };
    (@align $labels:expr, $alignment:expr; $($field:ident),+) => {{
        #[allow(clippy::indexing_slicing, clippy::panic)]
        const {
            const __ACTA_LABELS: $crate::LevelLabels = $labels;
            const __ACTA_WIDTH: usize = {
                let mut width = 0;
                $(let len = __ACTA_LABELS.$field.trim_ascii().len(); if len > width { width = len; })+
                width
            };
            $crate::LevelLabels::custom($(match ::core::str::from_utf8(&const {
                let bytes = __ACTA_LABELS.$field.trim_ascii().as_bytes();
                assert!(bytes.is_ascii(), "compile-time label alignment requires ASCII labels");
                let mut padded = [b' '; __ACTA_WIDTH];
                let start = if let $crate::LevelAlignment::Right = $alignment { __ACTA_WIDTH - bytes.len() } else { 0 };
                let mut i = 0; while i < bytes.len() { padded[start + i] = bytes[i]; i += 1; }
                padded
            }) { Ok(label) => label, Err(_) => panic!("aligned labels must be ASCII") }),+)
        }
    }};
}

#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct LevelLabels {
    pub error: &'static str,
    pub warn: &'static str,
    pub info: &'static str,
    pub debug: &'static str,
    pub trace: &'static str,
}

impl LevelLabels {
    pub const fn custom(
        error: &'static str,
        warn: &'static str,
        info: &'static str,
        debug: &'static str,
        trace: &'static str,
    ) -> Self {
        Self {
            error,
            warn,
            info,
            debug,
            trace,
        }
    }

    pub const LONG: Self = crate::level_labels!(LevelLabels::custom(
        "ERROR", "WARN", "INFO", "DEBUG", "TRACE"
    ));

    pub const MEDIUM: Self = Self {
        error: "ERR",
        warn: "WRN",
        info: "INF",
        debug: "DBG",
        trace: "TRC",
    };

    pub const SHORT: Self = Self {
        error: "E",
        warn: "W",
        info: "I",
        debug: "D",
        trace: "T",
    };
}

impl Default for LevelLabels {
    fn default() -> Self {
        Self::SHORT
    }
}

#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Icons {
    pub name: &'static str,
    pub bracket_open: &'static str,
    pub bracket_close: &'static str,
    pub time_bracket_open: &'static str,
    pub time_bracket_close: &'static str,
    pub separator: &'static str,
    pub arrow: &'static str,
    pub span_join: &'static str,
}

impl Icons {
    #[allow(clippy::too_many_arguments)]
    pub const fn custom(
        name: &'static str,
        bracket_open: &'static str,
        bracket_close: &'static str,
        time_bracket_open: &'static str,
        time_bracket_close: &'static str,
        separator: &'static str,
        arrow: &'static str,
        span_join: &'static str,
    ) -> Self {
        Self {
            name,
            bracket_open,
            bracket_close,
            time_bracket_open,
            time_bracket_close,
            separator,
            arrow,
            span_join,
        }
    }

    pub const UNICODE: Self = Self {
        name: "unicode",
        bracket_open: "(",
        bracket_close: ")",
        time_bracket_open: "❬",
        time_bracket_close: "❭",
        separator: "┊",
        arrow: "⟶",
        span_join: "▸",
    };

    #[cfg(feature = "nerd")]
    pub const NERD: Self = Self {
        name: "nerd",
        bracket_open: "(",
        bracket_close: ")",
        time_bracket_open: ple::PLE_LEFT_HALF_CIRCLE_THICK,
        time_bracket_close: ple::PLE_RIGHT_HALF_CIRCLE_THICK,
        separator: ple::PL_LEFT_HARD_DIVIDER,
        arrow: fa::FA_ANGLES_RIGHT,
        span_join: fa::FA_ANGLE_RIGHT,
    };
}

impl Default for Icons {
    fn default() -> Self {
        Self::UNICODE
    }
}

type Rgb = (u8, u8, u8);

#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default)
)]
#[derive(Clone, Copy, Debug)]
#[allow(clippy::exhaustive_structs)]
pub struct Theme {
    pub accent: Rgb,
    pub secondary: Rgb,
    pub text: Rgb,
    pub error: Rgb,
    pub warn: Rgb,
    pub info: Rgb,
    pub debug: Rgb,
    pub trace: Rgb,
}

impl Theme {
    const fn preset(
        accent: u32,
        secondary: u32,
        text: u32,
        error: u32,
        warn: u32,
        trace: u32,
    ) -> Self {
        const fn rgb(hex: u32) -> Rgb {
            let [_, r, g, b] = hex.to_be_bytes();
            (r, g, b)
        }
        Self {
            accent: rgb(accent),
            secondary: rgb(secondary),
            text: rgb(text),
            error: rgb(error),
            warn: rgb(warn),
            info: rgb(accent),
            debug: rgb(secondary),
            trace: rgb(trace),
        }
    }

    pub const fn acta() -> Self {
        Self::preset(
            0x5B_CE_FA, 0xF5_A9_B8, 0xFF_FF_FF, 0xFF_55_55, 0xFF_C8_3C, 0xF0_F0_F0,
        )
    }

    pub const fn monokai() -> Self {
        Self::preset(
            0x66_D9_EF, 0xF9_26_72, 0xF8_F8_F2, 0xFF_55_55, 0xFF_C8_3C, 0xB4_B4_B4,
        )
    }

    pub const fn dracula() -> Self {
        Self::preset(
            0x8B_E9_FD, 0xFF_79_C6, 0xF8_F8_F2, 0xFF_55_55, 0xFF_C8_3C, 0xB4_B4_B4,
        )
    }

    pub const fn nord() -> Self {
        Self::preset(
            0x88_C0_D0, 0xA3_BE_8C, 0xD8_DE_E9, 0xBF_61_6A, 0xEB_CB_8B, 0xB4_B4_B4,
        )
    }

    pub const fn catppuccin_mocha() -> Self {
        Self::preset(
            0x89_B4_FA, 0xCB_A6_F7, 0xCD_D6_F4, 0xF3_8B_A8, 0xF9_E2_AF, 0xB4_B4_B4,
        )
    }

    pub const fn gruvbox() -> Self {
        Self::preset(
            0x83_A5_98, 0xFE_80_19, 0xEB_DB_B2, 0xFB_49_34, 0xFA_BD_2F, 0xB4_B4_B4,
        )
    }

    pub const fn one_dark() -> Self {
        Self::preset(
            0x61_AF_EF, 0xC6_78_DD, 0xAB_B2_BF, 0xE0_6C_75, 0xE5_C0_7B, 0xB4_B4_B4,
        )
    }

    pub const fn tokyo_night() -> Self {
        Self::preset(
            0x7A_A2_F7, 0xBB_9A_F7, 0xC0_CA_F5, 0xF7_76_8E, 0xE0_AF_68, 0xB4_B4_B4,
        )
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::acta()
    }
}

#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[derive(Clone, Copy, Debug)]
#[allow(clippy::exhaustive_structs)]
pub struct Style {
    pub theme: Theme,
    pub icons: Icons,
    pub labels: LevelLabels,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            theme: Theme::default(),
            icons: Icons::default(),
            labels: LevelLabels::LONG,
        }
    }
}

#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default)
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(clippy::exhaustive_structs)]
pub struct PrettyOptions {
    pub target: bool,
    pub file: bool,
    pub line_number: bool,
}

impl Default for PrettyOptions {
    fn default() -> Self {
        Self {
            target: true,
            file: true,
            line_number: true,
        }
    }
}

#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default)
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(clippy::exhaustive_structs)]
pub struct JsonOptions {
    pub target: bool,
    pub file: bool,
    pub line_number: bool,
    pub current_span: bool,
    pub span_list: bool,
    pub flatten_event: bool,
}

impl Default for JsonOptions {
    fn default() -> Self {
        Self {
            target: false,
            file: false,
            line_number: false,
            current_span: false,
            span_list: false,
            flatten_event: true,
        }
    }
}

#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "lowercase")
)]
#[derive(Clone)]
#[non_exhaustive]
#[allow(clippy::large_enum_variant)]
pub enum Format {
    Pretty(PrettyOptions),
    Compact(crate::Formatter),
    Json(JsonOptions),
    #[cfg_attr(feature = "serde", serde(skip))]
    Custom(Arc<dyn FormatEvent<Registry, DefaultFields> + Send + Sync>),
}

impl Format {
    #[must_use]
    pub fn custom(
        formatter: impl FormatEvent<Registry, DefaultFields> + Send + Sync + 'static,
    ) -> Self {
        Self::Custom(Arc::new(formatter))
    }
}

impl std::fmt::Debug for Format {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Pretty(options) => f.debug_tuple("Pretty").field(options).finish(),
            Self::Compact(formatter) => f.debug_tuple("Compact").field(formatter).finish(),
            Self::Json(options) => f.debug_tuple("Json").field(options).finish(),
            Self::Custom(_) => f.debug_tuple("Custom").finish_non_exhaustive(),
        }
    }
}

impl Default for Format {
    fn default() -> Self {
        Self::Compact(crate::Formatter::new())
    }
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
#[derive(Clone, Copy, Debug, Default)]
#[non_exhaustive]
pub enum Rotation {
    #[default]
    None,
    Rename,
    #[cfg(feature = "compress")]
    Compress,
}
#[cfg(feature = "file")]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[allow(clippy::module_name_repetitions)]
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct FileConfig {
    pub(crate) path: PathBuf,
    #[cfg_attr(feature = "serde", serde(default))]
    pub(crate) rotation: Rotation,
}

#[cfg(feature = "file")]
impl FileConfig {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            rotation: Rotation::default(),
        }
    }

    pub const fn with_rotation(mut self, rotation: Rotation) -> Self {
        self.rotation = rotation;
        self
    }
}

#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "lowercase")
)]
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum WriterTarget {
    Stdout,
    Stderr,
    Buffered,
    #[cfg_attr(feature = "serde", serde(skip))]
    Custom(Arc<BoxMakeWriter>),
    #[cfg(feature = "file")]
    File(FileConfig),
    #[cfg(any(feature = "custom-async", feature = "native-async"))]
    AsyncStdout(AsyncMode),
    #[cfg(any(feature = "custom-async", feature = "native-async"))]
    AsyncStderr(AsyncMode),
}

impl WriterTarget {
    #[must_use]
    pub fn custom(writer: impl for<'a> MakeWriter<'a> + Send + Sync + 'static) -> Self {
        Self::Custom(Arc::new(BoxMakeWriter::new(writer)))
    }
}

#[cfg(all(feature = "custom-async", feature = "serde"))]
const fn default_async_buffer_size() -> usize {
    4096
}

#[cfg(any(feature = "custom-async", feature = "native-async"))]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "lowercase")
)]
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum AsyncMode {
    #[cfg(feature = "custom-async")]
    Custom {
        #[cfg_attr(feature = "serde", serde(default = "default_async_buffer_size"))]
        buffer_size: usize,
    },
    #[cfg(feature = "native-async")]
    Native,
}

#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default)
)]
#[derive(Clone, Debug)]
pub struct Writer {
    pub(crate) format: Format,
    pub(crate) color_depth: Option<ColorDepth>,
    #[cfg_attr(feature = "serde", serde(with = "serde_adapters::levels"))]
    pub(crate) stacktrace: Vec<tracing::Level>,
    #[cfg_attr(
        feature = "serde",
        serde(default, with = "serde_adapters::optional_levels")
    )]
    pub(crate) levels: Option<Vec<tracing::Level>>,
    pub(crate) target: WriterTarget,
}

impl Default for Writer {
    fn default() -> Self {
        Self {
            format: Format::default(),
            color_depth: None,
            stacktrace: vec![tracing::Level::ERROR],
            levels: None,
            target: WriterTarget::Stdout,
        }
    }
}

impl Writer {
    #[must_use]
    pub fn custom(writer: impl for<'a> MakeWriter<'a> + Send + Sync + 'static) -> Self {
        Self::default().with_target(WriterTarget::custom(writer))
    }

    #[must_use]
    pub fn stdout() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn stderr() -> Self {
        Self::default().with_target(WriterTarget::Stderr)
    }

    #[cfg(feature = "file")]
    #[must_use]
    pub fn file(path: impl Into<PathBuf>) -> Self {
        Self::default().with_target(WriterTarget::File(FileConfig::new(path)))
    }

    #[must_use]
    pub fn with_target(mut self, target: WriterTarget) -> Self {
        self.target = target;
        self
    }

    #[must_use]
    pub fn with_format(mut self, format: Format) -> Self {
        self.format = format;
        self
    }

    #[must_use]
    pub const fn with_color_depth(mut self, depth: ColorDepth) -> Self {
        self.color_depth = Some(depth);
        self
    }

    #[must_use]
    pub fn with_stacktrace(
        mut self,
        level: impl Into<tracing::level_filters::LevelFilter>,
    ) -> Self {
        if let Some(level) = level.into().into_level() {
            if !self.stacktrace.contains(&level) {
                self.stacktrace.push(level);
            }
        } else {
            self.stacktrace.clear();
        }
        self
    }

    #[must_use]
    pub fn with_levels(mut self, levels: impl IntoIterator<Item = tracing::Level>) -> Self {
        let mut unique = Vec::new();
        for level in levels {
            if !unique.contains(&level) {
                unique.push(level);
            }
        }
        self.levels = Some(unique);
        self
    }
}

#[allow(clippy::single_call_fn)]
fn default_filter() -> tracing_subscriber::EnvFilter {
    tracing_subscriber::EnvFilter::new("info")
}

#[allow(clippy::single_call_fn)]
fn default_writers() -> Vec<Writer> {
    vec![Writer::default()]
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Config {
    #[cfg_attr(
        feature = "serde",
        serde(default = "default_filter", with = "serde_adapters::filter")
    )]
    pub(crate) filter: tracing_subscriber::EnvFilter,
    #[cfg_attr(feature = "serde", serde(default = "default_writers"))]
    pub(crate) writers: Vec<Writer>,
}

impl Config {
    #[must_use]
    pub fn map_writers(mut self, map: impl FnMut(Writer) -> Writer) -> Self {
        self.writers = self.writers.into_iter().map(map).collect();
        self
    }

    #[cfg(feature = "serde")]
    pub fn from_json_with_writer(
        json: &str,
        output: crate::BufferedWriter,
    ) -> Result<Self, serde_json::Error> {
        let json: serde_json::Value = serde_json::from_str(json)?;
        let has_writers = json.get("writers").is_some();
        Ok(serde_json::from_value::<Self>(json)?.map_writers(|writer| {
            if !has_writers || matches!(writer.target, WriterTarget::Buffered) {
                writer.with_target(WriterTarget::custom(output.clone()))
            } else {
                writer
            }
        }))
    }

    pub const fn builder() -> ConfigBuilder {
        ConfigBuilder {
            filter: None,
            writers: None,
        }
    }
}

#[derive(Debug)]
#[must_use]
#[allow(clippy::module_name_repetitions)]
pub struct ConfigBuilder {
    filter: Option<tracing_subscriber::EnvFilter>,
    writers: Option<Vec<Writer>>,
}

impl ConfigBuilder {
    pub fn with_filter(mut self, filter: tracing_subscriber::EnvFilter) -> Self {
        self.filter = Some(filter);
        self
    }

    pub fn with_writers(mut self, writers: impl IntoIterator<Item = Writer>) -> Self {
        self.writers = Some(writers.into_iter().collect());
        self
    }

    pub fn build(self) -> Config {
        Config {
            filter: self.filter.unwrap_or_else(default_filter),
            writers: self.writers.unwrap_or_else(default_writers),
        }
    }
}

#[cfg(feature = "serde")]
#[allow(clippy::single_call_fn)]
mod serde_adapters;

#[cfg(test)]
mod test;
