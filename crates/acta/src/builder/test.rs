#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::io;

use super::*;

#[test]
fn set_filter_with_raw_directive_updates_guard() {
    let guard = build_dispatch(
        Config::builder()
            .with_filter(EnvFilter::new("info"))
            .with_writers([Writer::custom(io::sink)])
            .build(),
    )
    .unwrap();
    guard
        .set_filter(EnvFilter::try_new("info,my_crate=debug").unwrap())
        .expect("set_filter with raw directive should succeed");
    tracing::dispatcher::with_default(&guard.dispatch, || {
        assert!(tracing::enabled!(Level::INFO));
        assert!(!tracing::enabled!(Level::TRACE));
    });
}
