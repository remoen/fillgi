//! `fillgi.model.toml` 매니페스트.
//!
//! 모델 폴더 하나에 매니페스트 하나. 엔진은 이 파일만 보고 모델을 어떻게 돌릴지 결정한다.
//! 필드 설명은 docs/model-manifest.md 참고.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MANIFEST_FILE: &str = "fillgi.model.toml";

/// 엔진이 지원하는 모델 아키텍처 패밀리 (프론트엔드 `ModelFamily`와 같음)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ModelFamily {
    Ctc,
    EncoderDecoder,
    Transducer,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub family: ModelFamily,
    /// BCP-47 언어 코드. 비어 있으면 다국어(자동 감지)
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default = "default_sample_rate")]
    pub sample_rate: u32,
    #[serde(default)]
    pub streaming: bool,
    pub files: Files,
    #[serde(default)]
    pub preprocess: Preprocess,
    #[serde(default)]
    pub decoder: DecoderConfig,
    #[serde(default)]
    pub tensors: TensorNames,
}

/// 모델 폴더 기준 상대 경로
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Files {
    /// encoder-decoder: 인코더 그래프
    pub encoder: Option<String>,
    /// encoder-decoder: 디코더 그래프 (KV캐시가 합쳐진 merged 버전 권장)
    pub decoder: Option<String>,
    /// ctc: 단일 그래프
    pub model: Option<String>,
    /// HuggingFace tokenizer.json
    pub tokenizer: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Preprocess {
    /// Whisper 방식 log-mel 스펙트로그램
    WhisperMel {
        #[serde(default = "default_n_mels")]
        n_mels: usize,
        #[serde(default = "default_n_fft")]
        n_fft: usize,
        #[serde(default = "default_hop")]
        hop_length: usize,
        /// 한 번에 넣는 길이 (Whisper는 30초 고정)
        #[serde(default = "default_chunk_seconds")]
        chunk_seconds: u32,
    },
    /// 파형 그대로 (wav2vec2 등)
    Raw {
        #[serde(default)]
        normalize: bool,
    },
}

impl Default for Preprocess {
    fn default() -> Self {
        Preprocess::WhisperMel {
            n_mels: default_n_mels(),
            n_fft: default_n_fft(),
            hop_length: default_hop(),
            chunk_seconds: default_chunk_seconds(),
        }
    }
}

/// encoder-decoder 디코딩 설정. 기본값은 Whisper 기준.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DecoderConfig {
    pub max_new_tokens: usize,
    pub start_token: String,
    pub eos_token: String,
    /// `{lang}` 자리에 언어 코드가 들어감. 토크나이저에 없으면 언어 토큰 생략 (영어 전용 모델)
    pub language_token: String,
    /// 비워두면 안 넣음
    pub task_token: String,
    pub no_timestamps_token: String,
}

impl Default for DecoderConfig {
    fn default() -> Self {
        Self {
            max_new_tokens: 224,
            start_token: "<|startoftranscript|>".into(),
            eos_token: "<|endoftext|>".into(),
            language_token: "<|{lang}|>".into(),
            task_token: "<|transcribe|>".into(),
            no_timestamps_token: "<|notimestamps|>".into(),
        }
    }
}

/// ONNX 그래프 입출력 이름. 기본값은 HuggingFace optimum(onnx-community) export 기준.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TensorNames {
    pub input_features: String,
    pub encoder_output: String,
    pub input_ids: String,
    pub encoder_hidden_states: String,
    pub logits: String,
    pub use_cache_branch: String,
    pub past_prefix: String,
    pub present_prefix: String,
}

impl Default for TensorNames {
    fn default() -> Self {
        Self {
            input_features: "input_features".into(),
            encoder_output: "last_hidden_state".into(),
            input_ids: "input_ids".into(),
            encoder_hidden_states: "encoder_hidden_states".into(),
            logits: "logits".into(),
            use_cache_branch: "use_cache_branch".into(),
            past_prefix: "past_key_values.".into(),
            present_prefix: "present.".into(),
        }
    }
}

fn default_sample_rate() -> u32 {
    16000
}
fn default_n_mels() -> usize {
    80
}
fn default_n_fft() -> usize {
    400
}
fn default_hop() -> usize {
    160
}
fn default_chunk_seconds() -> u32 {
    30
}

impl Manifest {
    pub fn from_str(text: &str, path: &Path) -> Result<Self> {
        // Windows PowerShell 5.1이 utf8로 저장하면 앞에 BOM이 붙음
        let text = text.trim_start_matches('\u{feff}');
        let m: Manifest = toml::from_str(text).map_err(|e| Error::Manifest {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;
        m.validate(path)?;
        Ok(m)
    }

    /// 모델 폴더 또는 매니페스트 파일 경로를 받아서 읽음
    pub fn load(path: &Path) -> Result<Self> {
        let file = if path.is_dir() {
            path.join(MANIFEST_FILE)
        } else {
            path.to_path_buf()
        };
        let text = std::fs::read_to_string(&file).map_err(|source| Error::Io {
            path: file.clone(),
            source,
        })?;
        Self::from_str(&text, &file)
    }

    fn validate(&self, path: &Path) -> Result<()> {
        let bad = |msg: &str| Error::Manifest {
            path: path.to_path_buf(),
            message: msg.to_string(),
        };
        if self.id.trim().is_empty() {
            return Err(bad("id가 비어 있음"));
        }
        if self.id.contains(['/', '\\']) || self.id == "." || self.id == ".." {
            return Err(bad("id에 경로 구분자를 쓸 수 없음"));
        }
        // 파일은 모델 폴더 안의 상대 경로여야 한다 (절대 경로나 `..`로 폴더 밖을 가리키지 못하게)
        for file in self.file_list() {
            let rel = Path::new(file);
            let escapes = rel.components().any(|c| {
                !matches!(
                    c,
                    std::path::Component::Normal(_) | std::path::Component::CurDir
                )
            });
            if file.trim().is_empty() || escapes {
                return Err(bad(&format!(
                    "파일 경로는 모델 폴더 안의 상대 경로여야 함: {file}"
                )));
            }
        }
        match self.family {
            ModelFamily::EncoderDecoder => {
                if self.files.encoder.is_none() || self.files.decoder.is_none() {
                    return Err(bad(
                        "encoder-decoder는 files.encoder, files.decoder가 필요함",
                    ));
                }
            }
            ModelFamily::Ctc | ModelFamily::Transducer => {}
        }
        Ok(())
    }

    /// 매니페스트에 적힌 파일 전체 (용량 계산, 존재 확인용)
    pub fn file_list(&self) -> Vec<&str> {
        let f = &self.files;
        [
            f.encoder.as_deref(),
            f.decoder.as_deref(),
            f.model.as_deref(),
            Some(f.tokenizer.as_str()),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

/// 상대 경로를 모델 폴더 기준 절대 경로로
pub(crate) fn resolve(dir: &Path, rel: &str) -> PathBuf {
    dir.join(rel)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHISPER: &str = r#"
id = "whisper-small"
name = "Whisper Small"
family = "encoder-decoder"

[files]
encoder = "onnx/encoder_model.onnx"
decoder = "onnx/decoder_model_merged.onnx"
tokenizer = "tokenizer.json"
"#;

    #[test]
    fn minimal_whisper_uses_defaults() {
        let m = Manifest::from_str(WHISPER, Path::new("x.toml")).unwrap();
        assert_eq!(m.family, ModelFamily::EncoderDecoder);
        assert_eq!(m.sample_rate, 16000);
        assert!(m.languages.is_empty());
        assert!(!m.streaming);
        match m.preprocess {
            Preprocess::WhisperMel {
                n_mels,
                chunk_seconds,
                ..
            } => {
                assert_eq!(n_mels, 80);
                assert_eq!(chunk_seconds, 30);
            }
            _ => panic!("기본 전처리는 whisper-mel"),
        }
        assert_eq!(m.decoder.max_new_tokens, 224);
        assert_eq!(m.tensors.past_prefix, "past_key_values.");
        assert_eq!(m.file_list().len(), 3);
    }

    #[test]
    fn large_v3_needs_128_mels() {
        let text = format!("{WHISPER}\n[preprocess]\ntype = \"whisper-mel\"\nn_mels = 128\n");
        let m = Manifest::from_str(&text, Path::new("x.toml")).unwrap();
        assert!(matches!(
            m.preprocess,
            Preprocess::WhisperMel { n_mels: 128, .. }
        ));
    }

    // scripts/get-whisper.* 가 만드는 매니페스트 (PowerShell BOM 포함)
    #[test]
    fn script_manifest_with_bom() {
        let text = "\u{feff}id = \"whisper-small\"\nname = \"Whisper small (int8)\"\nfamily = \"encoder-decoder\"\n\
            languages = []\nsample_rate = 16000\nstreaming = false\n\n[files]\n\
            encoder = \"onnx/encoder_model_quantized.onnx\"\ndecoder = \"onnx/decoder_model_merged_quantized.onnx\"\n\
            tokenizer = \"tokenizer.json\"\n\n[preprocess]\ntype = \"whisper-mel\"\nn_mels = 80\n";
        let m = Manifest::from_str(text, Path::new("x.toml")).unwrap();
        assert_eq!(m.id, "whisper-small");
        assert_eq!(
            m.files.decoder.as_deref(),
            Some("onnx/decoder_model_merged_quantized.onnx")
        );
    }

    #[test]
    fn family_kebab_case() {
        let s = serde_json::to_string(&ModelFamily::EncoderDecoder).unwrap();
        assert_eq!(s, "\"encoder-decoder\"");
    }

    #[test]
    fn rejects_missing_decoder() {
        let text = WHISPER.replace("decoder = \"onnx/decoder_model_merged.onnx\"\n", "");
        assert!(Manifest::from_str(&text, Path::new("x.toml")).is_err());
    }

    #[test]
    fn rejects_typo_field() {
        let text = WHISPER.replace("family =", "famly = \"ctc\"\nfamily =");
        assert!(Manifest::from_str(&text, Path::new("x.toml")).is_err());
    }

    #[test]
    fn rejects_path_in_id() {
        let text = WHISPER.replace("whisper-small", "../evil");
        assert!(Manifest::from_str(&text, Path::new("x.toml")).is_err());
        let text = WHISPER.replace("\"whisper-small\"", "\"..\"");
        assert!(Manifest::from_str(&text, Path::new("x.toml")).is_err());
    }

    #[test]
    fn rejects_files_outside_model_dir() {
        for bad in ["../../etc/passwd", "/etc/passwd", "onnx/../../x.onnx"] {
            let text = WHISPER.replace("onnx/encoder_model.onnx", bad);
            assert!(
                Manifest::from_str(&text, Path::new("x.toml")).is_err(),
                "{bad}"
            );
        }
        let text = WHISPER.replace("onnx/encoder_model.onnx", "./onnx/encoder_model.onnx");
        assert!(Manifest::from_str(&text, Path::new("x.toml")).is_ok());
    }
}
