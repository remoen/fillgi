//! fillgi-stt: ort(ONNX Runtime) 기반 로컬 STT 엔진
//!
//! ```no_run
//! use fillgi_stt::{registry, recognizer::{self, LoadOptions}};
//! # fn main() -> fillgi_stt::Result<()> {
//! let (models, _broken) = registry::scan("models".as_ref())?;
//! let mut model = recognizer::load(&models[0], &LoadOptions::default())?;
//! let audio: Vec<f32> = vec![0.0; 16000]; // 16kHz 모노
//! let text = model.transcribe(&audio, Some("ko"))?;
//! # Ok(()) }
//! ```
//!
//! 실시간 마이크 입력은 [`stream::StreamingTranscriber`]를 쓰면 됨.

pub mod audio;
pub mod catalog;
pub mod error;
pub mod manifest;
pub mod mel;
pub mod recognizer;
pub mod registry;
pub mod stream;
mod whisper;

pub use error::{Error, Result};
pub use manifest::{Manifest, ModelFamily};
pub use recognizer::{Device, LoadOptions, Recognizer};
pub use registry::{InstalledModel, ModelInfo};
pub use stream::{StreamConfig, StreamEvent, StreamingTranscriber};
