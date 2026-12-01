use std::mem::size_of;
use std::sync::{Mutex, Once, OnceLock, PoisonError};

use smallvec::SmallVec;
use tracing::callsite::{Callsite, Identifier};
use tracing::field::{FieldSet, Value, ValueSet};
use tracing::metadata::Kind;
use tracing::{Level, Metadata};

const MAX_SCHEMA_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug)]
#[allow(clippy::exhaustive_structs)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Event {
    #[cfg_attr(feature = "serde", serde(with = "level"))]
    pub level: Level,
    pub message: String,
    pub target: Option<String>,
    pub name: Option<String>,
    pub module_path: Option<String>,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub parent: Option<u32>,
    pub fields: serde_json::Map<String, serde_json::Value>,
}

impl Event {
    pub fn new(level: Level, message: impl Into<String>) -> Self {
        Self {
            level,
            message: message.into(),
            target: None,
            name: None,
            module_path: None,
            file: None,
            line: None,
            parent: None,
            fields: serde_json::Map::new(),
        }
    }
}

impl Default for Event {
    fn default() -> Self {
        Self::new(Level::INFO, String::new())
    }
}

struct DynamicCallsite {
    metadata: OnceLock<Metadata<'static>>,
    registered: Once,
}

impl DynamicCallsite {
    fn register(&'static self) {
        self.registered
            .call_once(|| tracing::callsite::register(self));
    }
}

impl Callsite for DynamicCallsite {
    fn set_interest(&self, _interest: tracing::subscriber::Interest) {}

    fn metadata(&self) -> &Metadata<'_> {
        self.metadata.get().unwrap_or_else(|| std::process::abort())
    }
}

struct SchemaRegistry {
    schemas: Vec<&'static DynamicCallsite>,
    bytes: usize,
}

static SCHEMAS: Mutex<SchemaRegistry> = Mutex::new(SchemaRegistry {
    schemas: Vec::new(),
    bytes: 0,
});

pub(crate) fn schema_for(event: &Event, kind: Kind) -> crate::Result<&'static Metadata<'static>> {
    if let Some(field) = ["message", "msg"]
        .into_iter()
        .find(|field| event.fields.contains_key(*field))
    {
        return Err(crate::ActaError::EventReservedField(field.to_owned()));
    }
    let mut field_names: SmallVec<[_; 8]> = event
        .fields
        .keys()
        .map(String::as_str)
        .chain(["message"])
        .collect();
    field_names.sort_unstable();

    let target = event.target.as_deref().unwrap_or("acta");
    let name = event.name.as_deref().unwrap_or("event");
    let module_path = event.module_path.as_deref();
    let file = event.file.as_deref();

    let mut registry = SCHEMAS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(callsite) = registry.schemas.iter().copied().find(|callsite| {
        let metadata = callsite.metadata();
        metadata.is_event() == kind.is_event()
            && metadata.is_span() == kind.is_span()
            && metadata.level() == &event.level
            && metadata.target() == target
            && metadata.name() == name
            && metadata.module_path() == module_path
            && metadata.file() == file
            && metadata.line() == event.line
            && metadata.fields().len() == field_names.len()
            && metadata
                .fields()
                .iter()
                .zip(&field_names)
                .all(|(field, expected)| field.name() == *expected)
    }) {
        drop(registry);
        callsite.register();
        return Ok(callsite.metadata());
    }

    if registry.schemas.len() >= 4096 {
        return Err(crate::ActaError::EventSchemaLimit);
    }
    let cost = [
        (target != "acta").then_some(target),
        (name != "event").then_some(name),
        module_path,
        file,
    ]
    .into_iter()
    .flatten()
    .chain(
        field_names
            .iter()
            .copied()
            .filter(|field| *field != "message"),
    )
    .try_fold(0_usize, |bytes, value| {
        bytes.checked_add(value.len())?.checked_add(64)
    })
    .and_then(|bytes| {
        bytes
            .checked_add(field_names.len().checked_mul(size_of::<&'static str>())?)?
            .checked_add(size_of::<DynamicCallsite>())?
            .checked_add(256)
    })
    .filter(|cost| *cost <= MAX_SCHEMA_BYTES)
    .ok_or(crate::ActaError::EventSchemaBudget)?;
    if registry
        .bytes
        .checked_add(cost)
        .is_none_or(|bytes| bytes > MAX_SCHEMA_BYTES)
    {
        return Err(crate::ActaError::EventSchemaBudget);
    }
    registry
        .schemas
        .try_reserve(1)
        .map_err(|_| crate::ActaError::EventSchemaAllocation)?;
    registry.bytes += cost;

    let leak = |value: &str, known: &'static str| -> &'static str {
        if value == known {
            known
        } else {
            Box::leak(Box::<str>::from(value))
        }
    };
    let callsite: &'static DynamicCallsite = Box::leak(Box::new(DynamicCallsite {
        metadata: OnceLock::new(),
        registered: Once::new(),
    }));
    let metadata = callsite.metadata.get_or_init(|| {
        Metadata::new(
            leak(name, "event"),
            leak(target, "acta"),
            event.level,
            file.map(|file| leak(file, "")),
            event.line,
            module_path.map(|module_path| leak(module_path, "")),
            FieldSet::new(
                Box::leak(
                    field_names
                        .iter()
                        .map(|field| leak(field, "message"))
                        .collect::<Box<[_]>>(),
                ),
                Identifier(callsite),
            ),
            kind,
        )
    });
    registry.schemas.push(callsite);
    drop(registry);
    callsite.register();
    Ok(metadata)
}

pub(crate) fn with_values<R>(
    field_set: &FieldSet,
    message: Option<&str>,
    fields: &serde_json::Map<String, serde_json::Value>,
    record: impl FnOnce(&ValueSet<'_>) -> R,
) -> crate::Result<R> {
    let json = fields
        .iter()
        .map(|(name, value)| {
            let field = field_set
                .field(name.as_str())
                .ok_or_else(|| crate::ActaError::Span(format!("unknown span field: {name}")))?;
            Ok((
                field.index(),
                match value {
                    serde_json::Value::Bool(value) => JsonFieldValue::Bool(*value),
                    serde_json::Value::Number(number) => number
                        .as_i64()
                        .map(JsonFieldValue::I64)
                        .or_else(|| number.as_u64().map(JsonFieldValue::U64))
                        .or_else(|| number.as_f64().map(JsonFieldValue::F64))
                        .unwrap_or_else(|| JsonFieldValue::Json(tracing::field::display(value))),
                    serde_json::Value::String(value) => JsonFieldValue::String(value),
                    serde_json::Value::Null
                    | serde_json::Value::Array(_)
                    | serde_json::Value::Object(_) => {
                        JsonFieldValue::Json(tracing::field::display(value))
                    }
                },
            ))
        })
        .collect::<crate::Result<SmallVec<[_; 8]>>>()?;
    let mut values = SmallVec::<[Option<&dyn Value>; 8]>::from_elem(None, field_set.len());
    if let Some(message) = &message
        && let Some(slot) = field_set
            .field("message")
            .and_then(|field| values.get_mut(field.index()))
    {
        *slot = Some(message);
    }
    for (index, value) in &json {
        if let Some(slot) = values.get_mut(*index) {
            *slot = Some(match value {
                JsonFieldValue::Bool(value) => value,
                JsonFieldValue::I64(value) => value,
                JsonFieldValue::U64(value) => value,
                JsonFieldValue::F64(value) => value,
                JsonFieldValue::String(value) => value,
                JsonFieldValue::Json(value) => value,
            });
        }
    }
    Ok(record(&field_set.value_set_all(&values)))
}

enum JsonFieldValue<'a> {
    Bool(bool),
    I64(i64),
    U64(u64),
    F64(f64),
    String(&'a str),
    Json(tracing::field::DisplayValue<&'a serde_json::Value>),
}

#[cfg(feature = "serde")]
#[allow(clippy::single_call_fn)]
mod level {
    use serde::{Deserialize as _, Deserializer, Serializer};
    use tracing::Level;

    pub(super) fn serialize<S: Serializer>(
        level: &Level,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(level.as_str())
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Level, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}
