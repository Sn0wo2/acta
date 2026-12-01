#![deny(unsafe_code)]

#[cfg(not(target_arch = "wasm32"))]
#[allow(unsafe_code)]
pub mod c;
#[cfg(target_arch = "wasm32")]
pub mod wasm;
