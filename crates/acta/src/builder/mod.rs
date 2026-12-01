use std::io;
#[cfg(feature = "file")]
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tracing::metadata::Kind;
use tracing::{Dispatch, Level};
use tracing_subscriber::filter::filter_fn;
use tracing_subscriber::fmt::writer::BoxMakeWriter;
use tracing_subscriber::layer::Layered;
use tracing_subscriber::prelude::*;
use tracing_subscriber::{EnvFilter, Registry, reload};

#[cfg(feature = "file")]
use crate::config::Rotation;
use crate::config::{ColorDepth, Config, Format, Writer, WriterTarget};
use crate::event::{Event, schema_for, with_values};
use crate::fmt::CustomFormatter;
use crate::fmt::stacktrace::Stacktrace;
use crate::span::{Span, Spans};
use crate::writer::SharedWriter;

pub fn init(config: Config) -> crate::Result<TracingGuard> {
    let guard = build_dispatch(config)?;
    tracing_log::LogTracer::init()?;
    tracing::dispatcher::set_global_default(guard.dispatch.clone())?;
    Ok(guard)
}

fn build_dispatch(config: Config) -> crate::Result<TracingGuard> {
    let Config { filter, writers } = config;
    let mut layers = Vec::with_capacity(writers.len());
    #[cfg(feature = "file")]
    let mut worker_guards = Vec::new();

    for Writer {
        format,
        color_depth,
        stacktrace,
        levels,
        target,
    } in writers
    {
        let color_depth = match &target {
            #[cfg(feature = "file")]
            WriterTarget::File(_) => ColorDepth::NoColor,
            #[cfg(target_arch = "wasm32")]
            WriterTarget::Custom(_) => color_depth.unwrap_or(ColorDepth::NoColor),
            #[cfg(target_arch = "wasm32")]
            _ => color_depth.unwrap_or(ColorDepth::TrueColor),
            #[cfg(not(target_arch = "wasm32"))]
            target => color_depth.unwrap_or_else(|| {
                let stream = match target {
                    WriterTarget::Stdout => supports_color::Stream::Stdout,
                    WriterTarget::Stderr => supports_color::Stream::Stderr,
                    #[cfg(any(feature = "custom-async", feature = "native-async"))]
                    WriterTarget::AsyncStdout(_) => supports_color::Stream::Stdout,
                    #[cfg(any(feature = "custom-async", feature = "native-async"))]
                    WriterTarget::AsyncStderr(_) => supports_color::Stream::Stderr,
                    _ => return ColorDepth::NoColor,
                };
                match supports_color::on_cached(stream) {
                    Some(level) if level.has_16m => ColorDepth::TrueColor,
                    Some(level) if level.has_256 => ColorDepth::Ansi256,
                    Some(level) if level.has_basic => ColorDepth::Ansi16,
                    _ => ColorDepth::NoColor,
                }
            }),
        };

        #[cfg(feature = "file")]
        let mut non_blocking = |(writer, guard): (
            tracing_appender::non_blocking::NonBlocking,
            tracing_appender::non_blocking::WorkerGuard,
        )| {
            worker_guards.push(guard);
            Arc::new(BoxMakeWriter::new(writer))
        };
        let make_writer = match target {
            WriterTarget::Custom(writer) => writer,
            WriterTarget::Buffered => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "buffered writer target was not resolved",
                )
                .into());
            }
            #[cfg(not(all(target_arch = "wasm32", feature = "wasm-console")))]
            WriterTarget::Stdout => Arc::new(BoxMakeWriter::new(io::stdout)),
            #[cfg(not(all(target_arch = "wasm32", feature = "wasm-console")))]
            WriterTarget::Stderr => Arc::new(BoxMakeWriter::new(io::stderr)),
            #[cfg(all(target_arch = "wasm32", feature = "wasm-console"))]
            WriterTarget::Stdout => Arc::new(BoxMakeWriter::new(
                crate::writer::wasm::WasmWriter::new(crate::writer::wasm::console_log),
            )),
            #[cfg(all(target_arch = "wasm32", feature = "wasm-console"))]
            WriterTarget::Stderr => Arc::new(BoxMakeWriter::new(
                crate::writer::wasm::WasmWriter::new(crate::writer::wasm::console_error),
            )),
            #[cfg(feature = "file")]
            WriterTarget::File(config) => {
                if let Some(parent) = config.path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                if !matches!(config.rotation, Rotation::None) && config.path.exists() {
                    let timestamp = jiff::ZonedDateTime::now().strftime("%Y-%m-%d_%H-%M-%S%.3f");
                    match config.rotation {
                        Rotation::None => {}
                        Rotation::Rename => {
                            let archive =
                                reserve_archive(&config.path, &format!("{timestamp}.log"))?.0;
                            std::fs::rename(&config.path, archive)?;
                        }
                        #[cfg(feature = "compress")]
                        Rotation::Compress => {
                            let tmp_path = config
                                .path
                                .with_extension(format!("{timestamp}.log.compressing"));
                            std::fs::rename(&config.path, &tmp_path)?;
                            let gz_file =
                                reserve_archive(&config.path, &format!("{timestamp}.log.gz"))?.1;
                            std::thread::spawn(move || {
                                use std::io::Write as _;

                                if let Err(e) = std::fs::File::open(&tmp_path)
                                    .and_then(|log| {
                                        io::copy(
                                            &mut flate2::read::GzEncoder::new(
                                                log,
                                                flate2::Compression::default(),
                                            ),
                                            &mut &gz_file,
                                        )
                                    })
                                    .and_then(|_| std::fs::remove_file(&tmp_path))
                                {
                                    let _unused = writeln!(
                                        io::stderr(),
                                        "async log compression failed for {}: {e}",
                                        tmp_path.display()
                                    );
                                }
                            });
                        }
                    }
                }
                let open = |path: &Path| {
                    std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(path)
                };
                let file = open(&config.path).or_else(|_| {
                    open(&config.path.with_file_name(format!(
                        "{}-{}.{}",
                        config
                            .path
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("latest"),
                        std::process::id(),
                        config
                            .path
                            .extension()
                            .and_then(|s| s.to_str())
                            .unwrap_or("log")
                    )))
                })?;
                non_blocking(tracing_appender::non_blocking(file))
            }
            #[cfg(any(feature = "custom-async", feature = "native-async"))]
            WriterTarget::AsyncStdout(mode) => {
                non_blocking(crate::writer::non_blocking(io::stdout(), mode))
            }
            #[cfg(any(feature = "custom-async", feature = "native-async"))]
            WriterTarget::AsyncStderr(mode) => {
                non_blocking(crate::writer::non_blocking(io::stderr(), mode))
            }
        };

        let base = tracing_subscriber::fmt::Layer::default()
            .with_writer(SharedWriter(make_writer))
            .with_ansi(color_depth != ColorDepth::NoColor);
        let layer = match format {
            Format::Custom(formatter) => base
                .event_format(Stacktrace {
                    inner: CustomFormatter(formatter),
                    levels: stacktrace,
                    flatten_event: None,
                })
                .boxed(),
            Format::Pretty(cfg) => base
                .pretty()
                .with_target(cfg.target)
                .with_file(cfg.file)
                .with_line_number(cfg.line_number)
                .map_event_format(|inner| Stacktrace {
                    inner,
                    levels: stacktrace,
                    flatten_event: None,
                })
                .boxed(),
            Format::Compact(formatter) => base
                .event_format(Stacktrace {
                    inner: formatter.with_color_depth(color_depth),
                    levels: stacktrace,
                    flatten_event: None,
                })
                .boxed(),
            Format::Json(cfg) => base
                .json()
                .with_target(cfg.target)
                .with_file(cfg.file)
                .with_line_number(cfg.line_number)
                .with_current_span(cfg.current_span)
                .with_span_list(cfg.span_list)
                .flatten_event(cfg.flatten_event)
                .map_event_format(|inner| Stacktrace {
                    inner,
                    levels: stacktrace,
                    flatten_event: Some(cfg.flatten_event),
                })
                .boxed(),
        };
        layers.push(match levels {
            Some(levels) => layer
                .with_filter(filter_fn(move |metadata| {
                    !metadata.is_event() || levels.contains(metadata.level())
                }))
                .boxed(),
            None => layer,
        });
    }
    let (filter, reload) = reload::Layer::new(filter);

    Ok(TracingGuard {
        dispatch: Dispatch::new(Registry::default().with(layers).with(filter)),
        reload,
        #[cfg(feature = "file")]
        worker_guards,
    })
}

#[cfg(feature = "file")]
#[cfg_attr(not(feature = "compress"), allow(clippy::single_call_fn))]
fn reserve_archive(base: &Path, extension: &str) -> io::Result<(PathBuf, std::fs::File)> {
    let mut attempt = 0;
    let mut path = base.with_extension(extension);
    loop {
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                attempt += 1;
                path = base.with_extension(format!("{extension}-{attempt}"));
            }
            result => return result.map(|file| (path, file)),
        }
    }
}

type ReloadHandle = reload::Handle<
    EnvFilter,
    Layered<Vec<Box<dyn tracing_subscriber::Layer<Registry> + Send + Sync>>, Registry>,
>;

#[must_use = "dropping TracingGuard will release associated resources"]
pub struct TracingGuard {
    dispatch: Dispatch,
    reload: ReloadHandle,
    #[cfg(feature = "file")]
    worker_guards: Vec<tracing_appender::non_blocking::WorkerGuard>,
}

impl std::fmt::Debug for TracingGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut debug = f.debug_struct("TracingGuard");
        #[cfg(feature = "file")]
        debug.field("worker_guards", &self.worker_guards);
        debug.finish_non_exhaustive()
    }
}

impl TracingGuard {
    pub fn set_filter(&self, filter: EnvFilter) -> crate::Result<()> {
        self.reload.reload(filter)?;
        // Reloading rebuilds the interest cache against the global default dispatcher, which mutes
        // every callsite unless `init` installed this one; rebuild it against our own dispatch.
        tracing::dispatcher::with_default(
            &self.dispatch,
            tracing::callsite::rebuild_interest_cache,
        );
        Ok(())
    }
}

#[derive(Debug)]
#[must_use = "dropping Logger will release associated resources"]
pub struct Logger {
    guard: TracingGuard,
    spans: Spans,
}

impl Logger {
    pub fn new(config: Config) -> crate::Result<Self> {
        Ok(Self {
            guard: build_dispatch(config)?,
            spans: Spans::default(),
        })
    }

    pub fn log(&self, level: Level, message: &str) {
        tracing::dispatcher::with_default(&self.guard.dispatch, || match level {
            Level::ERROR => tracing::error!(target: "acta", "{message}"),
            Level::WARN => tracing::warn!(target: "acta", "{message}"),
            Level::INFO => tracing::info!(target: "acta", "{message}"),
            Level::DEBUG => tracing::debug!(target: "acta", "{message}"),
            Level::TRACE => tracing::trace!(target: "acta", "{message}"),
        });
    }

    pub fn event(&self, event: &Event) -> crate::Result<()> {
        let parent = event.parent.map(|id| self.spans.get(id)).transpose()?;
        let metadata = schema_for(event, Kind::EVENT)?;
        let dispatch = &self.guard.dispatch;
        tracing::dispatcher::with_default(dispatch, || {
            if !dispatch.enabled(metadata) {
                return Ok(());
            }
            with_values(
                metadata.fields(),
                Some(event.message.as_str()),
                &event.fields,
                |values| {
                    dispatch.event(&parent.as_ref().map_or_else(
                        || tracing::Event::new(metadata, values),
                        |parent| tracing::Event::new_child_of(parent.0.id(), metadata, values),
                    ));
                },
            )
        })
    }

    pub fn create_span(&self, event: &Event) -> crate::Result<u32> {
        let parent = event.parent.map(|id| self.spans.get(id)).transpose()?;
        let metadata = schema_for(event, Kind::SPAN)?;
        let dispatch = &self.guard.dispatch;
        let span = tracing::dispatcher::with_default(dispatch, || {
            if !dispatch.enabled(metadata) {
                return Ok(tracing::Span::new_disabled(metadata));
            }
            with_values(
                metadata.fields(),
                Some(event.message.as_str()),
                &event.fields,
                |values| {
                    tracing::Span::child_of_with(
                        parent.and_then(|parent| parent.0.id()),
                        metadata,
                        values,
                        dispatch,
                    )
                },
            )
        })?;
        self.spans.insert(Span(span, metadata))
    }

    pub fn record_span(
        &self,
        id: u32,
        fields: &serde_json::Map<String, serde_json::Value>,
    ) -> crate::Result<()> {
        let Span(span, metadata) = self.spans.get(id)?;
        with_values(metadata.fields(), None, fields, |values| {
            span.record_all(values);
        })
    }

    pub fn close_span(&self, id: u32) -> crate::Result<()> {
        self.spans.close(id)
    }

    pub fn set_filter(&self, filter: EnvFilter) -> crate::Result<()> {
        self.guard.set_filter(filter)
    }
}

#[cfg(test)]
mod test;
