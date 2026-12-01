use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use tracing::Metadata;

#[derive(Clone, Debug)]
pub(crate) struct Span(
    pub(crate) tracing::Span,
    pub(crate) &'static Metadata<'static>,
);

#[derive(Debug, Default)]
pub(crate) struct Spans(Mutex<SpanState>);

#[derive(Debug, Default)]
struct SpanState {
    next: u32,
    spans: HashMap<u32, Span>,
}

impl Spans {
    pub(crate) fn get(&self, id: u32) -> crate::Result<Span> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .spans
            .get(&id)
            .cloned()
            .ok_or_else(|| crate::ActaError::Span(format!("invalid span: {id}")))
    }

    pub(crate) fn insert(&self, span: Span) -> crate::Result<u32> {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let id = state
            .next
            .checked_add(1)
            .ok_or_else(|| crate::ActaError::Span("span handles exhausted".to_owned()))?;
        state.next = id;
        state.spans.insert(id, span);
        drop(state);
        Ok(id)
    }

    pub(crate) fn close(&self, id: u32) -> crate::Result<()> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .spans
            .remove(&id)
            .map(drop)
            .ok_or_else(|| crate::ActaError::Span(format!("invalid span: {id}")))
    }
}
