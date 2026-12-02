//! 모든 모델이 구현하는 공통 인터페이스와 모델 로드

use crate::error::{Error, Result};
use crate::manifest::ModelFamily;
use crate::registry::{InstalledModel, ModelInfo};
use ort::environment::Environment;
use ort::session::Session;
use ort::session::builder::GraphOptimizationLevel;
use std::path::Path;
use std::sync::OnceLock;

/// 오디오(모델 샘플레이트, 모노, -1.0~1.0) -> 텍스트
pub trait Recognizer: Send {
    fn info(&self) -> &ModelInfo;

    /// 한 번에 넣을 수 있는 최대 샘플 수. 이보다 길면 `transcribe`가 잘라서 처리
    fn max_samples(&self) -> usize;

    /// 고를 수 있는 언어 코드 (다국어 모델). 비어 있으면 매니페스트의 languages를 따름
    fn supported_languages(&self) -> Vec<String> {
        self.info().languages.clone()
    }

    /// `max_samples` 이하 길이 한 조각 전사
    fn transcribe_chunk(&mut self, samples: &[f32], language: Option<&str>) -> Result<String>;

    /// 길이 제한 없이 전사 (긴 파일용)
    fn transcribe(&mut self, samples: &[f32], language: Option<&str>) -> Result<String> {
        let mut parts = Vec::new();
        for chunk in samples.chunks(self.max_samples().max(1)) {
            let text = self.transcribe_chunk(chunk, language)?;
            if !text.is_empty() {
                parts.push(text);
            }
        }
        Ok(parts.join(" "))
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Device {
    #[default]
    Cpu,
    /// `cuda` 기능으로 빌드했을 때만 (NVIDIA)
    Cuda,
    /// `directml` 기능으로 빌드했을 때만 (Windows GPU 전부)
    DirectMl,
    /// `coreml` 기능으로 빌드했을 때만 (macOS)
    CoreMl,
}

#[derive(Debug, Clone, Default)]
pub struct LoadOptions {
    /// None이면 ONNX Runtime 기본값 (물리 코어 수)
    pub threads: Option<usize>,
    /// GPU를 못 쓰면 자동으로 CPU로 돌아감
    pub device: Device,
}

/// 매니페스트의 family를 보고 맞는 파이프라인으로 로드
pub fn load(model: &InstalledModel, opts: &LoadOptions) -> Result<Box<dyn Recognizer>> {
    match model.manifest.family {
        ModelFamily::EncoderDecoder => Ok(Box::new(crate::whisper::Whisper::load(model, opts)?)),
        ModelFamily::Ctc => Err(Error::Unsupported("ctc 패밀리 (지원 예정)".into())),
        ModelFamily::Transducer => Err(Error::Unsupported("transducer 패밀리 (지원 예정)".into())),
    }
}

static ENV: OnceLock<Environment> = OnceLock::new();

/// ONNX Runtime 환경은 프로그램 전체에서 하나만 만듦
fn environment() -> Result<&'static Environment> {
    if let Some(env) = ENV.get() {
        return Ok(env);
    }
    let env = ort::init().with_name("fillgi").build()?;
    Ok(ENV.get_or_init(|| env))
}

pub(crate) fn open_session(path: &Path, opts: &LoadOptions) -> Result<Session> {
    if !path.is_file() {
        return Err(Error::Invalid(format!(
            "모델 파일이 없음: {}",
            path.display()
        )));
    }
    let env = environment()?;
    let mut builder =
        Session::builder(env)?.with_optimization_level(GraphOptimizationLevel::Level3)?;
    if let Some(n) = opts.threads {
        builder = builder.with_intra_threads(n)?;
    }
    builder = add_device(builder, opts.device)?;
    Ok(builder.commit_from_file(path)?)
}

#[allow(unused_variables)]
fn add_device(
    builder: ort::session::builder::SessionBuilder,
    device: Device,
) -> Result<ort::session::builder::SessionBuilder> {
    let ep = match device {
        Device::Cpu => return Ok(builder),
        #[cfg(feature = "cuda")]
        Device::Cuda => ort::ep::CUDA::default().build(),
        #[cfg(feature = "directml")]
        Device::DirectMl => ort::ep::DirectML::default().build(),
        #[cfg(feature = "coreml")]
        Device::CoreMl => ort::ep::CoreML::default().build(),
        #[allow(unreachable_patterns)]
        other => {
            return Err(Error::Unsupported(format!(
                "{other:?} 장치는 해당 기능(feature)을 켜고 빌드해야 함"
            )));
        }
    };
    #[allow(unreachable_code)]
    Ok(builder.with_execution_providers([ep])?)
}
