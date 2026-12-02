//! 모델 디렉터리에서 `fillgi.model.toml` 매니페스트를 찾는다.

use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

pub const MANIFEST: &str = "fillgi.model.toml";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ModelFamily {
    Ctc,
    EncoderDecoder,
    Transducer,
}

#[derive(Debug, Deserialize)]
struct Manifest {
    id: String,
    name: String,
    family: ModelFamily,
    #[serde(default)]
    languages: Vec<String>,
    #[serde(default = "default_rate")]
    sample_rate: u32,
    #[serde(default)]
    streaming: bool,
}

fn default_rate() -> u32 {
    16_000
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    id: String,
    name: String,
    family: ModelFamily,
    languages: Vec<String>,
    sample_rate: u32,
    streaming: bool,
    size_bytes: u64,
}

fn dir_size(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => dir_size(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

pub fn list(models_dir: &Path) -> Result<Vec<ModelInfo>> {
    let mut models = Vec::new();
    for entry in std::fs::read_dir(models_dir)?.flatten() {
        let manifest = entry.path().join(MANIFEST);
        let Ok(text) = std::fs::read_to_string(&manifest) else {
            continue;
        };
        match toml::from_str::<Manifest>(&text) {
            Ok(m) => models.push(ModelInfo {
                id: m.id,
                name: m.name,
                family: m.family,
                languages: m.languages,
                sample_rate: m.sample_rate,
                streaming: m.streaming,
                size_bytes: dir_size(&entry.path()),
            }),
            Err(e) => log::warn!("잘못된 매니페스트 {}: {e}", manifest.display()),
        }
    }
    models.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(models)
}
