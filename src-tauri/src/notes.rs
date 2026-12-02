//! 필기 저장소.
//!
//! ```text
//! notes/<id>/
//! ├─ meta.json       NoteMeta
//! ├─ audio.wav       모든 녹음을 이어 붙인 재생용 음성 (녹음마다 소스별 트랙을 믹스)
//! ├─ tracks/*.wav    녹음별·소스별 원본 트랙 (16kHz mono) — `<녹음 번호>-<소스>.wav`
//! ├─ transcript.md   전사 원본
//! └─ summary.md      요약 노트
//! ```

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

pub const AUDIO_FILE: &str = "audio.wav";
pub const TRACKS_DIR: &str = "tracks";
const META_FILE: &str = "meta.json";
const TRANSCRIPT_FILE: &str = "transcript.md";
const SUMMARY_FILE: &str = "summary.md";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    Input,
    App,
    System,
    File,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteSource {
    pub id: String,
    pub kind: SourceKind,
    pub label: String,
}

/// 녹음 한 번. 필기에서 여러 번 녹음하면 음성은 이어 붙는다.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recording {
    pub started_at: i64,
    /// 필기 음성(audio.wav)에서 이 녹음이 시작하는 위치
    pub offset_ms: u64,
    pub duration_ms: u64,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub source_id: String,
    /// `tracks/` 아래 파일 이름
    pub file: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteMeta {
    pub id: String,
    pub title: String,
    pub created_at: i64,
    pub duration_ms: u64,
    pub model_id: Option<String>,
    /// 지금까지 녹음에 쓰인 소스 (중복 없이)
    pub sources: Vec<NoteSource>,
    #[serde(default)]
    pub recordings: Vec<Recording>,
}

impl NoteMeta {
    pub fn new(title: String) -> Self {
        Self {
            id: new_id(),
            title,
            created_at: now_ms(),
            duration_ms: 0,
            model_id: None,
            sources: Vec::new(),
            recordings: Vec::new(),
        }
    }

    /// 소스를 추가하거나, 이미 있으면 라벨을 갱신한다
    pub fn upsert_source(&mut self, source: NoteSource) {
        match self.sources.iter_mut().find(|s| s.id == source.id) {
            Some(existing) => *existing = source,
            None => self.sources.push(source),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub id: u32,
    pub source_id: String,
    pub text: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub meta: NoteMeta,
    pub summary: String,
    pub transcript: Vec<Segment>,
    pub audio_path: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct NotePatch {
    pub title: Option<String>,
    pub summary: Option<String>,
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

/// 시간순으로 정렬되는 id: `<epoch ms>-<random>`
pub fn new_id() -> String {
    let rand = uuid::Uuid::new_v4().simple().to_string();
    format!("{}-{}", now_ms(), &rand[..6])
}

/// 녹음 번호와 소스 id로 트랙 파일 이름을 만든다 (`1`, `app:com.google.Chrome` → `01-app-com.google.Chrome.wav`)
pub fn track_file_name(recording: usize, source_id: &str) -> String {
    let safe: String = source_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '-' })
        .collect();
    format!("{recording:02}-{safe}.wav")
}

pub struct NoteStore {
    root: PathBuf,
}

impl NoteStore {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn dir(&self, id: &str) -> Result<PathBuf> {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            bail!("잘못된 필기 id: {id}");
        }
        Ok(self.root.join(id))
    }

    pub fn tracks_dir(&self, id: &str) -> Result<PathBuf> {
        let dir = self.dir(id)?.join(TRACKS_DIR);
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    pub fn audio_path(&self, id: &str) -> Result<PathBuf> {
        Ok(self.dir(id)?.join(AUDIO_FILE))
    }

    pub fn list(&self) -> Result<Vec<NoteMeta>> {
        let mut list: Vec<NoteMeta> = std::fs::read_dir(&self.root)?
            .flatten()
            .filter_map(|e| read_meta(&e.path()).ok())
            .collect();
        list.sort_by_key(|m| std::cmp::Reverse(m.created_at));
        Ok(list)
    }

    pub fn meta(&self, id: &str) -> Result<NoteMeta> {
        read_meta(&self.dir(id)?).with_context(|| format!("필기를 찾을 수 없습니다: {id}"))
    }

    pub fn get(&self, id: &str) -> Result<Note> {
        let dir = self.dir(id)?;
        let meta = self.meta(id)?;
        let summary = std::fs::read_to_string(dir.join(SUMMARY_FILE)).unwrap_or_default();
        let transcript = std::fs::read_to_string(dir.join(TRANSCRIPT_FILE))
            .map(|md| parse_transcript(&md, &meta.sources))
            .unwrap_or_default();
        let audio = dir.join(AUDIO_FILE);
        Ok(Note {
            meta,
            summary,
            transcript,
            audio_path: audio.exists().then(|| audio.to_string_lossy().into_owned()),
        })
    }

    pub fn create(&self, meta: &NoteMeta) -> Result<()> {
        let dir = self.dir(&meta.id)?;
        std::fs::create_dir_all(dir.join(TRACKS_DIR))?;
        self.save_meta(meta)?;
        std::fs::write(dir.join(SUMMARY_FILE), "")?;
        self.write_transcript(meta, &[])
    }

    pub fn save_meta(&self, meta: &NoteMeta) -> Result<()> {
        let path = self.dir(&meta.id)?.join(META_FILE);
        std::fs::write(path, serde_json::to_string_pretty(meta)?)?;
        Ok(())
    }

    pub fn update(&self, id: &str, patch: NotePatch) -> Result<NoteMeta> {
        let mut meta = self.meta(id)?;
        if let Some(title) = patch.title {
            meta.title = title;
            self.save_meta(&meta)?;
        }
        if let Some(summary) = patch.summary {
            self.write_summary(id, &summary)?;
        }
        Ok(meta)
    }

    pub fn write_summary(&self, id: &str, summary: &str) -> Result<()> {
        std::fs::write(self.dir(id)?.join(SUMMARY_FILE), summary)?;
        Ok(())
    }

    pub fn write_transcript(&self, meta: &NoteMeta, segments: &[Segment]) -> Result<()> {
        let path = self.dir(&meta.id)?.join(TRANSCRIPT_FILE);
        std::fs::write(path, render_transcript(meta, segments))?;
        Ok(())
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        let dir = self.dir(id)?;
        if dir.exists() {
            std::fs::remove_dir_all(dir)?;
        }
        Ok(())
    }
}

fn read_meta(dir: &Path) -> Result<NoteMeta> {
    Ok(serde_json::from_str(&std::fs::read_to_string(dir.join(META_FILE))?)?)
}

// ── transcript.md ──────────────────────────────────────
// - [00:00:12.400–00:00:18.900] **Zoom**: 네, 그럼 오늘 회의 시작하겠습니다.

fn fmt_ts(ms: u64) -> String {
    let (h, m, s, milli) = (ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000);
    format!("{h:02}:{m:02}:{s:02}.{milli:03}")
}

fn parse_ts(s: &str) -> Option<u64> {
    let (hms, milli) = s.split_once('.')?;
    let mut parts = hms.split(':').map(|p| p.parse::<u64>().ok());
    let (h, m, sec) = (parts.next()??, parts.next()??, parts.next()??);
    Some(((h * 60 + m) * 60 + sec) * 1000 + milli.parse::<u64>().ok()?)
}

pub fn render_transcript(meta: &NoteMeta, segments: &[Segment]) -> String {
    let mut out = format!("# {}\n\n", meta.title);
    for seg in segments {
        let label = meta
            .sources
            .iter()
            .find(|s| s.id == seg.source_id)
            .map_or(seg.source_id.as_str(), |s| s.label.as_str());
        let _ = writeln!(
            out,
            "- [{}–{}] **{}**: {}",
            fmt_ts(seg.start_ms),
            fmt_ts(seg.end_ms),
            label,
            seg.text.trim()
        );
    }
    out
}

pub fn parse_transcript(md: &str, sources: &[NoteSource]) -> Vec<Segment> {
    md.lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("- [")?;
            let (range, rest) = rest.split_once("] **")?;
            let (start, end) = range.split_once('–')?;
            let (label, text) = rest.split_once("**: ")?;
            let source_id = sources
                .iter()
                .find(|s| s.label == label)
                .map_or_else(|| label.to_string(), |s| s.id.clone());
            Some((parse_ts(start)?, parse_ts(end)?, source_id, text.to_string()))
        })
        .enumerate()
        .map(|(i, (start_ms, end_ms, source_id, text))| Segment {
            id: i as u32,
            source_id,
            text,
            start_ms,
            end_ms,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transcript_roundtrip() {
        let meta = NoteMeta {
            id: "1".into(),
            title: "회의".into(),
            created_at: 0,
            duration_ms: 0,
            model_id: None,
            sources: vec![NoteSource {
                id: "app:us.zoom.xos".into(),
                kind: SourceKind::App,
                label: "Zoom".into(),
            }],
            recordings: vec![],
        };
        let segments = vec![Segment {
            id: 0,
            source_id: "app:us.zoom.xos".into(),
            text: "안녕하세요: 반갑습니다".into(),
            start_ms: 3_723_456,
            end_ms: 3_725_000,
        }];
        let md = render_transcript(&meta, &segments);
        assert!(md.contains("- [01:02:03.456–01:02:05.000] **Zoom**: 안녕하세요: 반갑습니다"));
        let parsed = parse_transcript(&md, &meta.sources);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].source_id, "app:us.zoom.xos");
        assert_eq!(parsed[0].start_ms, 3_723_456);
        assert_eq!(parsed[0].text, "안녕하세요: 반갑습니다");
    }
}
