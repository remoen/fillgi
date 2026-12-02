//! 전사 원본 → 요약 노트. OpenAI 호환 Chat Completions API를 쓰는 로컬 LLM 서버를 호출한다
//! (Ollama `http://localhost:11434/v1`, LM Studio `http://localhost:1234/v1`, llama.cpp server 등).

use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

use crate::notes::Note;
use crate::settings::SummarySettings;

fn transcript_text(note: &Note) -> String {
    note.transcript
        .iter()
        .map(|seg| {
            let label = note
                .meta
                .sources
                .iter()
                .find(|s| s.id == seg.source_id)
                .map_or(seg.source_id.as_str(), |s| s.label.as_str());
            let secs = seg.start_ms / 1000;
            format!("[{}:{:02}] {label}: {}", secs / 60, secs % 60, seg.text)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub async fn generate(settings: &SummarySettings, note: &Note) -> Result<String> {
    if settings.model.trim().is_empty() {
        bail!("설정 > 요약에서 사용할 LLM 모델을 지정하세요.");
    }
    if note.transcript.is_empty() {
        bail!("전사 내용이 없어 요약할 수 없습니다.");
    }

    let url = format!("{}/chat/completions", settings.base_url.trim_end_matches('/'));
    let body = json!({
        "model": settings.model,
        "stream": false,
        "messages": [
            { "role": "system", "content": settings.prompt },
            { "role": "user", "content": format!("제목: {}\n\n{}", note.meta.title, transcript_text(note)) }
        ]
    });

    let resp = reqwest::Client::new()
        .post(&url)
        .timeout(Duration::from_secs(600))
        .json(&body)
        .send()
        .await
        .with_context(|| format!("LLM 서버에 연결할 수 없습니다 ({url})"))?;
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        bail!("LLM 서버 오류 {status}: {}", text.chars().take(300).collect::<String>());
    }
    let value: Value = resp.json().await.context("LLM 응답을 해석할 수 없습니다")?;
    let content = value["choices"][0]["message"]["content"]
        .as_str()
        .context("LLM 응답에 내용이 없습니다")?;
    Ok(content.trim().to_string())
}
