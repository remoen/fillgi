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

/// OpenAI 호환 Chat Completions API (Ollama, LM Studio, llama.cpp server 등)
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SummarySettings {
    pub base_url: String,
    pub model: String,
    pub prompt: String,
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
            base_url: "http://localhost:11434/v1".into(),
            model: String::new(),
            prompt: DEFAULT_PROMPT.into(),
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
