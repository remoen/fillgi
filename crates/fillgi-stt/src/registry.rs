//! 모델 폴더 스캔 (`list_models` 명령에서 사용)
//!
//! ```text
//! models/
//! ├─ whisper-small/
//! │  ├─ fillgi.model.toml
//! │  ├─ onnx/encoder_model.onnx ...
//! └─ whisper-large-v3-turbo/
//!    └─ ...
//! ```

use crate::error::{Error, Result};
use crate::manifest::{MANIFEST_FILE, Manifest, ModelFamily, resolve};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// 프론트엔드 `ModelInfo`와 같은 모양 (camelCase)
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub family: ModelFamily,
    pub languages: Vec<String>,
    pub sample_rate: u32,
    pub streaming: bool,
    pub size_bytes: u64,
}

/// 설치된 모델 하나 (폴더 경로 + 매니페스트)
#[derive(Debug, Clone)]
pub struct InstalledModel {
    pub dir: PathBuf,
    pub manifest: Manifest,
    pub info: ModelInfo,
}

impl InstalledModel {
    pub fn open(dir: &Path) -> Result<Self> {
        let manifest = Manifest::load(dir)?;
        let mut size_bytes = 0;
        for rel in manifest.file_list() {
            let path = resolve(dir, rel);
            let meta = std::fs::metadata(&path).map_err(|source| Error::Io {
                path: path.clone(),
                source,
            })?;
            size_bytes += meta.len();
            // 큰 모델은 가중치를 옆 파일(.onnx_data / .onnx.data)에 따로 저장함
            for ext in ["onnx_data", "onnx.data"] {
                let side = path.with_extension(ext);
                if let Ok(m) = std::fs::metadata(&side) {
                    size_bytes += m.len();
                }
            }
        }
        let info = ModelInfo {
            id: manifest.id.clone(),
            name: manifest.name.clone(),
            family: manifest.family,
            languages: manifest.languages.clone(),
            sample_rate: manifest.sample_rate,
            streaming: manifest.streaming,
            size_bytes,
        };
        Ok(Self {
            dir: dir.to_path_buf(),
            manifest,
            info,
        })
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        resolve(&self.dir, rel)
    }
}

/// `root` 바로 아래 폴더들 중 매니페스트가 있는 것만 모음.
/// 망가진 모델은 건너뛰고 두 번째 값으로 돌려줌 (화면에 경고 띄울 때 사용).
pub fn scan(root: &Path) -> Result<(Vec<InstalledModel>, Vec<Error>)> {
    let entries = std::fs::read_dir(root).map_err(|source| Error::Io {
        path: root.to_path_buf(),
        source,
    })?;
    let mut models = Vec::new();
    let mut errors = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        // .download-* 같은 임시 폴더는 건너뜀
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if !dir.join(MANIFEST_FILE).is_file() {
            continue;
        }
        match InstalledModel::open(&dir) {
            Ok(m) => models.push(m),
            Err(e) => {
                log::warn!("모델 건너뜀: {e}");
                errors.push(e);
            }
        }
    }
    // 같은 id가 두 번 나오면 뒤의 것은 무시
    models.sort_by(|a, b| a.info.id.cmp(&b.info.id));
    models.dedup_by(|b, a| {
        let dup = a.info.id == b.info.id;
        if dup {
            errors.push(Error::Invalid(format!(
                "모델 id 중복: {} ({})",
                b.info.id,
                b.dir.display()
            )));
        }
        dup
    });
    Ok((models, errors))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_model(root: &Path, folder: &str, id: &str) {
        let dir = root.join(folder);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(MANIFEST_FILE),
            format!(
                "id = \"{id}\"\nname = \"테스트\"\nfamily = \"encoder-decoder\"\nlanguages = [\"ko\"]\n\
                 [files]\nencoder = \"e.onnx\"\ndecoder = \"d.onnx\"\ntokenizer = \"t.json\"\n"
            ),
        )
        .unwrap();
        std::fs::write(dir.join("e.onnx"), vec![0u8; 10]).unwrap();
        std::fs::write(dir.join("d.onnx"), vec![0u8; 20]).unwrap();
        std::fs::write(dir.join("d.onnx_data"), vec![0u8; 5]).unwrap();
        std::fs::write(dir.join("t.json"), b"{}").unwrap();
    }

    #[test]
    fn scan_finds_models_and_sizes() {
        let root = std::env::temp_dir().join(format!("fillgi_scan_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        write_model(&root, "a", "model-a");
        write_model(&root, "b", "model-a"); // 중복 id
        std::fs::create_dir_all(root.join("not-a-model")).unwrap();
        write_model(&root, ".download-c", "model-c"); // 받는 중인 임시 폴더
        std::fs::create_dir_all(root.join("broken")).unwrap();
        std::fs::write(root.join("broken").join(MANIFEST_FILE), "id = ").unwrap();

        let (models, errors) = scan(&root).unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].info.size_bytes, 10 + 20 + 5 + 2);
        assert_eq!(models[0].info.languages, vec!["ko"]);
        assert_eq!(errors.len(), 2); // broken + 중복

        let json = serde_json::to_value(&models[0].info).unwrap();
        assert_eq!(json["sampleRate"], 16000);
        assert_eq!(json["sizeBytes"], 37);
        assert_eq!(json["family"], "encoder-decoder");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
