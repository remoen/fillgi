use anyhow::Result;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::paths;

const DEFAULT_PROMPT: &str = "다음은 회의/강의 등을 받아 적은 전사 원본이다. \
핵심 내용을 한국어 마크다운 요약 노트로 정리하라. \
`## 요약`(핵심 bullet), `## 주요 내용`(주제별 정리), `## 할 일`(체크리스트, 없으면 생략) 순서로 작성하고, \
전사에 없는 내용은 지어내지 마라.";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// `system` | `light` | `dark`
    pub theme: String,
    /// 전사 언어 (BCP-47). None이면 자동 감지
    pub language: Option<String>,
    pub summary: SummarySettings,
}

/// 외부 API provider(Claude, Gemini, OpenRouter) 하나의 설정. 주소는 provider마다 고정이다.
///
/// 주의: `api_key`는 설정 파일(settings.json)에 평문으로 저장된다.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RemoteProvider {
    pub model: String,
    pub api_key: String,
}

// 로그/패닉 메시지로 키가 새지 않도록 Debug에서는 키를 가린다.
impl std::fmt::Debug for RemoteProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteProvider")
            .field("model", &self.model)
            .field("api_key", &if self.api_key.is_empty() { "" } else { "***" })
            .finish()
    }
}

/// 요약에 쓸 LLM. 로컬 서버와 외부 API를 `provider`로 골라 쓴다.
///
/// - `local`: OpenAI 호환 Chat Completions API (Ollama, LM Studio, llama.cpp server 등).
///   `base_url`/`model`을 쓴다. provider 도입 전 설정은 그대로 이 값으로 읽힌다.
/// - `claude` | `gemini` | `openrouter`: 같은 이름의 필드(모델, API 키)를 쓴다.
///
/// provider별 설정을 따로 보관하므로 전환해도 값이 지워지지 않는다.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SummarySettings {
    pub provider: String,
    pub base_url: String,
    pub model: String,
    pub prompt: String,
    pub claude: RemoteProvider,
    pub gemini: RemoteProvider,
    pub openrouter: RemoteProvider,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            language: None,
            summary: SummarySettings::default(),
        }
    }
}

impl Default for SummarySettings {
    fn default() -> Self {
        Self {
            provider: "local".into(),
            base_url: "http://localhost:11434/v1".into(),
            model: String::new(),
            prompt: DEFAULT_PROMPT.into(),
            claude: RemoteProvider::default(),
            gemini: RemoteProvider::default(),
            openrouter: RemoteProvider::default(),
        }
    }
}

pub fn load(app: &AppHandle) -> Result<Settings> {
    let path = paths::settings_file(app)?;
    if !path.exists() {
        return Ok(Settings::default());
    }
    Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
}

pub fn save(app: &AppHandle, settings: &Settings) -> Result<()> {
    let path = paths::settings_file(app)?;
    std::fs::write(path, serde_json::to_string_pretty(settings)?)?;
    Ok(())
}
