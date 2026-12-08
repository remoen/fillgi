//! 전사 원본 → 요약 노트. 설정의 provider에 따라 LLM API를 호출한다.
//!
//! - `local`: OpenAI 호환 Chat Completions API (Ollama `http://localhost:11434/v1`,
//!   LM Studio `http://localhost:1234/v1`, llama.cpp server 등)
//! - `openrouter`: OpenRouter (OpenAI 호환)
//! - `claude`: Anthropic Messages API
//! - `gemini`: Google Gemini `generateContent` API
//!
//! 전사 원본이 [`CHUNK_CHARS`]를 넘으면 구간별로 요약한 뒤 합쳐서 한 번 더 요약한다.

use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

use crate::notes::Note;
use crate::settings::{RemoteProvider, SummarySettings};

const OPENROUTER_URL: &str = "https://openrouter.ai/api/v1/chat/completions";
const CLAUDE_URL: &str = "https://api.anthropic.com/v1/messages";
const CLAUDE_VERSION: &str = "2023-06-01";
const CLAUDE_MAX_TOKENS: u32 = 4096;
const GEMINI_BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta/models";

/// 한 번에 LLM에 보내는 전사 원본의 최대 글자 수. 이보다 길면 나눠서 요약한다.
/// 작은 로컬 모델(컨텍스트 4~8K 토큰)에서도 한국어 전사가 들어가도록 보수적으로 잡았다.
const CHUNK_CHARS: usize = 6000;
/// 구간 요약을 합친 결과가 아직 [`CHUNK_CHARS`]를 넘을 때 다시 줄이는 최대 횟수
const MAX_REDUCE_ROUNDS: usize = 3;

const CHUNK_PROMPT: &str = "다음은 긴 전사 원본의 일부분이다. \
핵심 내용, 결정 사항, 할 일을 빠짐없이 한국어 bullet으로 정리하라. \
전사에 없는 내용은 지어내지 마라.";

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

/// 줄 경계를 유지하며 `max`자 이하로 나눈다. 한 줄이 `max`보다 길면 글자 단위로 자른다.
fn split_chunks(text: &str, max: usize) -> Vec<String> {
    let max = max.max(1);
    let mut chunks = Vec::new();
    let mut cur = String::new();
    let mut cur_len = 0usize;
    for line in text.lines() {
        let chars: Vec<char> = line.chars().collect();
        for piece in chars.chunks(max) {
            let piece: String = piece.iter().collect();
            let n = piece.chars().count();
            if cur_len + n + 1 > max && !cur.is_empty() {
                chunks.push(std::mem::take(&mut cur));
                cur_len = 0;
            }
            if !cur.is_empty() {
                cur.push('\n');
            }
            cur.push_str(&piece);
            cur_len += n + 1;
        }
    }
    if !cur.is_empty() {
        chunks.push(cur);
    }
    chunks
}

async fn post_json(url: &str, headers: &[(&str, &str)], body: &Value, what: &str) -> Result<Value> {
    let mut req = reqwest::Client::new()
        .post(url)
        .timeout(Duration::from_secs(600))
        .json(body);
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let resp = req
        .send()
        .await
        .with_context(|| format!("{what}에 연결할 수 없습니다 ({url})"))?;
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        bail!("{what} 오류 {status}: {}", text.chars().take(300).collect::<String>());
    }
    resp.json().await.context("LLM 응답을 해석할 수 없습니다")
}

/// OpenAI 호환 Chat Completions (로컬 서버, OpenRouter)
async fn chat_completions(
    url: &str,
    model: &str,
    api_key: Option<&str>,
    system: &str,
    user: &str,
    what: &str,
) -> Result<String> {
    let body = json!({
        "model": model,
        "stream": false,
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": user }
        ]
    });
    let auth = api_key.map(|k| format!("Bearer {k}"));
    let mut headers: Vec<(&str, &str)> = Vec::new();
    if let Some(a) = &auth {
        headers.push(("Authorization", a.as_str()));
    }
    let value = post_json(url, &headers, &body, what).await?;
    value["choices"][0]["message"]["content"]
        .as_str()
        .map(str::to_string)
        .context("LLM 응답에 내용이 없습니다")
}

async fn claude(c: &RemoteProvider, system: &str, user: &str) -> Result<String> {
    let body = json!({
        "model": c.model,
        "max_tokens": CLAUDE_MAX_TOKENS,
        "system": system,
        "messages": [{ "role": "user", "content": user }]
    });
    let headers = [
        ("x-api-key", c.api_key.as_str()),
        ("anthropic-version", CLAUDE_VERSION),
    ];
    let value = post_json(CLAUDE_URL, &headers, &body, "Claude API").await?;
    let text: String = value["content"]
        .as_array()
        .map(|blocks| {
            blocks
                .iter()
                .filter(|b| b["type"] == "text")
                .filter_map(|b| b["text"].as_str())
                .collect()
        })
        .unwrap_or_default();
    if text.is_empty() {
        bail!("LLM 응답에 내용이 없습니다");
    }
    Ok(text)
}

async fn gemini(c: &RemoteProvider, system: &str, user: &str) -> Result<String> {
    let url = format!("{GEMINI_BASE_URL}/{}:generateContent", c.model);
    let body = json!({
        "systemInstruction": { "parts": [{ "text": system }] },
        "contents": [{ "role": "user", "parts": [{ "text": user }] }]
    });
    // API 키는 URL이 아니라 헤더로 보낸다 (에러 메시지에 URL이 찍혀도 키가 새지 않도록)
    let headers = [("x-goog-api-key", c.api_key.as_str())];
    let value = post_json(&url, &headers, &body, "Gemini API").await?;
    let text: String = value["candidates"][0]["content"]["parts"]
        .as_array()
        .map(|parts| parts.iter().filter_map(|p| p["text"].as_str()).collect())
        .unwrap_or_default();
    if text.is_empty() {
        bail!("LLM 응답에 내용이 없습니다");
    }
    Ok(text)
}

fn require_remote(c: &RemoteProvider, name: &str) -> Result<()> {
    if c.model.trim().is_empty() {
        bail!("설정 > 요약에서 {name} 모델을 지정하세요.");
    }
    if c.api_key.trim().is_empty() {
        bail!("설정 > 요약에서 {name} API 키를 입력하세요.");
    }
    Ok(())
}

/// provider 설정을 검사한다. 긴 전사를 나눠 요약하기 전에 한 번 호출해서 설정 오류를 바로 알린다.
fn validate(s: &SummarySettings) -> Result<()> {
    match s.provider.as_str() {
        "local" if s.model.trim().is_empty() => bail!("설정 > 요약에서 사용할 LLM 모델을 지정하세요."),
        "local" => Ok(()),
        "claude" => require_remote(&s.claude, "Claude"),
        "gemini" => require_remote(&s.gemini, "Gemini"),
        "openrouter" => require_remote(&s.openrouter, "OpenRouter"),
        other => bail!("지원하지 않는 요약 provider입니다: {other}"),
    }
}

/// system 지시문과 user 내용으로 LLM을 한 번 호출한다.
async fn complete(s: &SummarySettings, system: &str, user: &str) -> Result<String> {
    let text = match s.provider.as_str() {
        "local" => {
            let url = format!("{}/chat/completions", s.base_url.trim_end_matches('/'));
            chat_completions(&url, &s.model, None, system, user, "LLM 서버").await?
        }
        "openrouter" => {
            let c = &s.openrouter;
            chat_completions(OPENROUTER_URL, &c.model, Some(&c.api_key), system, user, "OpenRouter")
                .await?
        }
        "claude" => claude(&s.claude, system, user).await?,
        "gemini" => gemini(&s.gemini, system, user).await?,
        other => bail!("지원하지 않는 요약 provider입니다: {other}"),
    };
    Ok(text.trim().to_string())
}

/// 각 조각을 [`CHUNK_PROMPT`]로 요약해 이어 붙인다.
async fn summarize_chunks(s: &SummarySettings, text: &str) -> Result<String> {
    let mut parts = Vec::new();
    for chunk in split_chunks(text, CHUNK_CHARS) {
        parts.push(complete(s, CHUNK_PROMPT, &chunk).await?);
    }
    Ok(parts.join("\n\n"))
}

pub async fn generate(settings: &SummarySettings, note: &Note) -> Result<String> {
    validate(settings)?;
    if note.transcript.is_empty() {
        bail!("전사 내용이 없어 요약할 수 없습니다.");
    }

    let title = &note.meta.title;
    let full = transcript_text(note);
    if full.chars().count() <= CHUNK_CHARS {
        return complete(settings, &settings.prompt, &format!("제목: {title}\n\n{full}")).await;
    }

    // 긴 전사: 구간 요약 → (필요하면 재압축) → 병합 요약
    let mut merged = summarize_chunks(settings, &full).await?;
    for _ in 0..MAX_REDUCE_ROUNDS {
        if merged.chars().count() <= CHUNK_CHARS {
            break;
        }
        merged = summarize_chunks(settings, &merged).await?;
    }
    let user = format!(
        "제목: {title}\n\n아래는 긴 전사 원본을 구간별로 요약한 것이다. 하나의 요약 노트로 합쳐 정리하라.\n\n{merged}"
    );
    complete(settings, &settings.prompt, &user).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_text_is_one_chunk() {
        assert_eq!(split_chunks("a\nb\nc", 100), vec!["a\nb\nc"]);
    }

    #[test]
    fn splits_on_line_boundaries() {
        let text = "aaaa\nbbbb\ncccc";
        // 줄 하나는 4자 + 개행 1 = 5로 계산되므로 두 줄까지 들어간다
        let chunks = split_chunks(text, 10);
        assert_eq!(chunks, vec!["aaaa\nbbbb", "cccc"]);
    }

    #[test]
    fn splits_overlong_line_by_chars() {
        let chunks = split_chunks("가나다라마바", 4);
        assert!(chunks.iter().all(|c| c.chars().count() <= 4));
        assert_eq!(chunks.concat(), "가나다라마바");
    }

    #[test]
    fn chunks_never_exceed_max_and_keep_all_text() {
        let text = (0..200).map(|i| format!("줄 {i} 내용입니다")).collect::<Vec<_>>().join("\n");
        let chunks = split_chunks(&text, 100);
        assert!(chunks.iter().all(|c| c.chars().count() <= 100));
        assert_eq!(chunks.join("\n"), text);
    }

    #[test]
    fn validate_requires_model_and_key() {
        let mut s = SummarySettings::default();
        assert!(validate(&s).is_err()); // local: 모델 없음
        s.model = "qwen3:8b".into();
        assert!(validate(&s).is_ok());

        s.provider = "claude".into();
        assert!(validate(&s).is_err());
        s.claude.model = "claude-sonnet-5-5".into();
        assert!(validate(&s).is_err()); // 키 없음
        s.claude.api_key = "k".into();
        assert!(validate(&s).is_ok());

        s.provider = "nope".into();
        assert!(validate(&s).is_err());
    }
}
