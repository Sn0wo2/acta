use serde::de::DeserializeOwned;
use serde_json::Value;
use tracing::Level;

/// Bumped on any change to exported signatures or status semantics.
pub const ABI_VERSION: u32 = 2;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const STATUS_OK: i32 = 0;
pub const STATUS_INVALID_ARGUMENT: i32 = 1;
pub const STATUS_INVALID_HANDLE: i32 = 2;
pub const STATUS_LOGGER_ERROR: i32 = 3;
pub const STATUS_INTERNAL_ERROR: i32 = 4;

#[derive(Debug)]
#[non_exhaustive]
pub struct Error {
    pub status: i32,
    pub message: String,
}

impl Error {
    #[must_use]
    pub fn new(status: i32, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (status {})", self.message, self.status)
    }
}

impl std::error::Error for Error {}

impl From<crate::ActaError> for Error {
    fn from(error: crate::ActaError) -> Self {
        Self::new(STATUS_LOGGER_ERROR, error.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub struct Logger {
    logger: crate::Logger,
    output: crate::BufferedWriter,
}

impl Logger {
    pub fn from_config_json(config_json: &str, capacity: usize) -> Result<Self> {
        let output = crate::BufferedWriter::new(capacity);
        let config =
            crate::Config::from_json_with_writer(config_json, output.clone()).map_err(|error| {
                if error.is_data() {
                    Error::new(STATUS_LOGGER_ERROR, format!("invalid config: {error}"))
                } else {
                    Error::new(
                        STATUS_INVALID_ARGUMENT,
                        format!("invalid config JSON: {error}"),
                    )
                }
            })?;
        Ok(Self {
            logger: crate::Logger::new(config)?,
            output,
        })
    }

    pub fn from_config_value(config: Value, capacity: usize) -> Result<Self> {
        Self::from_config_json(&config.to_string(), capacity)
    }

    pub fn log(&self, level: u32, message: &str) -> Result<()> {
        let level = match level {
            0 => Level::ERROR,
            1 => Level::WARN,
            2 => Level::INFO,
            3 => Level::DEBUG,
            4 => Level::TRACE,
            other => {
                return Err(Error::new(
                    STATUS_INVALID_ARGUMENT,
                    format!("invalid log level: {other}"),
                ));
            }
        };
        self.logger.log(level, message);
        Ok(())
    }

    pub fn event_json(&self, event_json: &str) -> Result<()> {
        self.event(&parse(event_json, "event")?)
    }

    pub fn event_value(&self, event: Value) -> Result<()> {
        self.event(&parse_value(event, "event")?)
    }

    pub fn event(&self, event: &crate::Event) -> Result<()> {
        Ok(self.logger.event(event)?)
    }

    pub fn create_span_json(&self, event_json: &str) -> Result<u32> {
        self.create_span(&parse(event_json, "span event")?)
    }

    pub fn create_span_value(&self, event: Value) -> Result<u32> {
        self.create_span(&parse_value(event, "span event")?)
    }

    pub fn create_span(&self, event: &crate::Event) -> Result<u32> {
        Ok(self.logger.create_span(event)?)
    }

    pub fn record_span_json(&self, id: u32, fields_json: &str) -> Result<()> {
        let fields: serde_json::Map<String, Value> = parse(fields_json, "span fields")?;
        self.record_span(id, &fields)
    }

    pub fn record_span_value(&self, id: u32, fields: Value) -> Result<()> {
        let fields = fields
            .as_object()
            .ok_or_else(|| Error::new(STATUS_INVALID_ARGUMENT, "span fields must be an object"))?;
        self.record_span(id, fields)
    }

    pub fn record_span(&self, id: u32, fields: &serde_json::Map<String, Value>) -> Result<()> {
        Ok(self.logger.record_span(id, fields)?)
    }

    pub fn close_span(&self, id: u32) -> Result<()> {
        Ok(self.logger.close_span(id)?)
    }

    pub fn drain(&self, max_bytes: usize) -> Vec<u8> {
        self.output.drain(max_bytes)
    }

    pub fn dropped(&self) -> u64 {
        self.output.dropped()
    }

    pub fn set_filter(&self, filter: &str) -> Result<()> {
        let filter = filter
            .parse::<tracing_subscriber::EnvFilter>()
            .map_err(|error| {
                Error::new(STATUS_INVALID_ARGUMENT, format!("invalid filter: {error}"))
            })?;
        Ok(self.logger.set_filter(filter)?)
    }
}

fn parse<T: DeserializeOwned>(json: &str, what: &str) -> Result<T> {
    serde_json::from_str(json)
        .map_err(|error| Error::new(STATUS_INVALID_ARGUMENT, format!("invalid {what}: {error}")))
}

fn parse_value<T: DeserializeOwned>(value: Value, what: &str) -> Result<T> {
    serde_json::from_value(value)
        .map_err(|error| Error::new(STATUS_INVALID_ARGUMENT, format!("invalid {what}: {error}")))
}
