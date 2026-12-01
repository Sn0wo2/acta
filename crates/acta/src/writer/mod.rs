use std::sync::Arc;
use tracing::Metadata;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::fmt::writer::BoxMakeWriter;

pub(crate) mod buffered;
#[cfg(all(target_arch = "wasm32", feature = "wasm-console"))]
pub(crate) mod wasm;

#[derive(Debug)]
pub(crate) struct SharedWriter(pub(crate) Arc<BoxMakeWriter>);

impl<'a> MakeWriter<'a> for SharedWriter {
    type Writer = <BoxMakeWriter as MakeWriter<'a>>::Writer;

    fn make_writer(&'a self) -> Self::Writer {
        self.0.make_writer()
    }

    fn make_writer_for(&'a self, metadata: &Metadata<'_>) -> Self::Writer {
        self.0.make_writer_for(metadata)
    }
}

#[cfg(any(feature = "custom-async", feature = "native-async"))]
pub(crate) fn non_blocking(
    writer: impl std::io::Write + Send + 'static,
    mode: crate::config::AsyncMode,
) -> (
    tracing_appender::non_blocking::NonBlocking,
    tracing_appender::non_blocking::WorkerGuard,
) {
    match mode {
        #[cfg(feature = "custom-async")]
        crate::config::AsyncMode::Custom { buffer_size } => {
            tracing_appender::non_blocking::NonBlockingBuilder::default()
                .buffered_lines_limit(buffer_size.max(1))
                .finish(writer)
        }
        #[cfg(feature = "native-async")]
        crate::config::AsyncMode::Native => tracing_appender::non_blocking(writer),
    }
}
