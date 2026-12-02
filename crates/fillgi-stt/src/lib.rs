//! fillgi-stt: ort(ONNX Runtime) 기반 로컬 STT 엔진

pub mod audio;
pub mod error;
pub mod manifest;
pub mod mel;
pub mod recognizer;
pub mod registry;
mod whisper;

pub use error::{Error, Result};
pub use manifest::{Manifest, ModelFamily};
pub use recognizer::{Device, LoadOptions, Recognizer};
pub use registry::{InstalledModel, ModelInfo};
