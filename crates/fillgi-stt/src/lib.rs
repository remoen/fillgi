//! fillgi-stt: ort(ONNX Runtime) 기반 로컬 STT 엔진

pub mod error;
pub mod manifest;

pub use error::{Error, Result};
pub use manifest::{Manifest, ModelFamily};
