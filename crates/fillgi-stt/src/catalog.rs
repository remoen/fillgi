//! 앱에서 바로 받을 수 있는 모델 목록과 다운로드
//!
//! HuggingFace onnx-community의 Whisper int8 양자화 버전을 받아서
//! `fillgi.model.toml`을 같이 써 준다 (모델 변환 스킬 없이 바로 쓸 수 있게).
//!
//! 받는 중에는 `models/.download-<id>/`에 쓰고, 전부 받은 뒤에 `models/<id>/`로 옮긴다.
//! 그래서 받다 만 모델은 목록(`registry::scan`)에 절대 안 잡힌다.

use crate::error::{Error, Result};
use crate::manifest::{MANIFEST_FILE, ModelFamily};
use crate::registry::InstalledModel;
use serde::Serialize;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const HUGGINGFACE: &str = "https://huggingface.co";

/// 연결/응답 대기와 읽기 한 번에 허용하는 시간. 네트워크가 끊기면 이 시간 뒤에 에러로 끝나야
/// 취소 플래그도 확인할 수 있다 (ureq 기본값은 타임아웃 없음).
const NETWORK_TIMEOUT: Duration = Duration::from_secs(30);

/// 받을 파일 하나
#[derive(Debug, Clone)]
pub struct RemoteFile {
    /// 저장소 안 경로 (모델 폴더 안에도 같은 경로로 저장)
    pub path: &'static str,
    /// 대략 크기. 진행률 계산용 (실제 크기는 받을 때 Content-Length로 갱신)
    pub approx_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct CatalogEntry {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub family: ModelFamily,
    /// HuggingFace 저장소 (예: onnx-community/whisper-small)
    pub repo: &'static str,
    pub files: Vec<RemoteFile>,
    /// 매니페스트 내용 (파일 경로는 `files`와 같아야 함)
    pub manifest: String,
}

impl CatalogEntry {
    pub fn approx_bytes(&self) -> u64 {
        self.files.iter().map(|f| f.approx_bytes).sum()
    }

    pub fn info(&self, installed: bool) -> CatalogModel {
        CatalogModel {
            id: self.id.to_string(),
            name: self.name.to_string(),
            description: self.description.to_string(),
            family: self.family,
            languages: Vec::new(),
            size_bytes: self.approx_bytes(),
            installed,
        }
    }
}

/// 프론트엔드 `CatalogModel`과 같은 모양
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogModel {
    pub id: String,
    pub name: String,
    pub description: String,
    pub family: ModelFamily,
    pub languages: Vec<String>,
    /// 받을 용량 (대략)
    pub size_bytes: u64,
    /// 모델 폴더에 같은 id가 이미 있음
    pub installed: bool,
}

/// 진행 상황. `on_progress`로 약 0.1초마다 전달
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
}

const ENCODER: &str = "onnx/encoder_model_quantized.onnx";
const DECODER: &str = "onnx/decoder_model_merged_quantized.onnx";
const TOKENIZER: &str = "tokenizer.json";

fn whisper(
    id: &'static str,
    name: &'static str,
    description: &'static str,
    repo: &'static str,
    n_mels: usize,
    encoder: u64,
    decoder: u64,
) -> CatalogEntry {
    let manifest = format!(
        r#"id = "{id}"
name = "{name}"
family = "encoder-decoder"
languages = []
sample_rate = 16000
streaming = false

[files]
encoder = "{ENCODER}"
decoder = "{DECODER}"
tokenizer = "{TOKENIZER}"

[preprocess]
type = "whisper-mel"
n_mels = {n_mels}
"#
    );
    CatalogEntry {
        id,
        name,
        description,
        family: ModelFamily::EncoderDecoder,
        repo,
        files: vec![
            RemoteFile {
                path: ENCODER,
                approx_bytes: encoder,
            },
            RemoteFile {
                path: DECODER,
                approx_bytes: decoder,
            },
            RemoteFile {
                path: TOKENIZER,
                approx_bytes: 2_480_466,
            },
        ],
        manifest,
    }
}

/// 앱에서 보여줄 다운로드 목록
pub fn catalog() -> Vec<CatalogEntry> {
    vec![
        whisper(
            "whisper-base",
            "Whisper base",
            "가장 가벼움. 빠르지만 한국어 정확도는 낮음",
            "onnx-community/whisper-base",
            80,
            23_201_314,
            53_693_315,
        ),
        whisper(
            "whisper-small",
            "Whisper small",
            "추천. 속도와 한국어 정확도의 균형",
            "onnx-community/whisper-small",
            80,
            92_326_160,
            156_750_845,
        ),
        whisper(
            "whisper-large-v3-turbo",
            "Whisper large-v3 turbo",
            "한국어 정확도 가장 높음. 용량이 크고 CPU에서는 느림",
            "onnx-community/whisper-large-v3-turbo",
            128,
            644_822_195,
            439_936_716,
        ),
    ]
}

pub fn find(id: &str) -> Option<CatalogEntry> {
    catalog().into_iter().find(|e| e.id == id)
}

/// 다운로드 목록 + 설치 여부
pub fn list(models_dir: &Path) -> Vec<CatalogModel> {
    catalog()
        .iter()
        .map(|e| e.info(models_dir.join(e.id).join(MANIFEST_FILE).is_file()))
        .collect()
}

/// 모델을 받아서 `models_dir/<id>/`에 설치한다.
///
/// - `base_url`: 보통 [`HUGGINGFACE`]. 테스트나 미러용으로 바꿀 수 있음
/// - `cancel`: true가 되면 멈추고 받던 파일을 지운 뒤 [`Error::Cancelled`]
/// - 이미 설치돼 있으면 에러 (지우고 다시 받으려면 폴더를 먼저 지울 것)
pub fn install(
    entry: &CatalogEntry,
    models_dir: &Path,
    base_url: &str,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(Progress),
) -> Result<InstalledModel> {
    let target = models_dir.join(entry.id);
    let io_err = |path: &Path| {
        let path = path.to_path_buf();
        move |source| Error::Io { path, source }
    };
    if target.join(MANIFEST_FILE).is_file() {
        return Err(Error::Invalid(format!("이미 설치된 모델: {}", entry.id)));
    }
    // 매니페스트 없는 폴더는 설치가 중간에 끊긴 흔적 (목록에도 미설치로 보인다). 지우고 다시 받는다
    if target.exists() {
        std::fs::remove_dir_all(&target).map_err(io_err(&target))?;
    }
    let tmp = models_dir.join(format!(".download-{}", entry.id));
    // 전에 받다 만 게 있으면 처음부터
    if tmp.exists() {
        std::fs::remove_dir_all(&tmp).map_err(io_err(&tmp))?;
    }
    std::fs::create_dir_all(&tmp).map_err(io_err(&tmp))?;

    let result = download_all(entry, &tmp, base_url, cancel, &mut on_progress).and_then(|()| {
        // 매니페스트는 맨 마지막에 이름을 바꿔 넣음: 매니페스트가 보이면 파일이 전부 있다는 뜻
        let part = tmp.join(format!("{MANIFEST_FILE}.part"));
        std::fs::write(&part, &entry.manifest).map_err(io_err(&part))?;
        std::fs::rename(&tmp, &target).map_err(io_err(&target))?;
        let manifest = target.join(MANIFEST_FILE);
        let moved = target.join(format!("{MANIFEST_FILE}.part"));
        if let Err(source) = std::fs::rename(&moved, &manifest) {
            let _ = std::fs::remove_dir_all(&target);
            return Err(Error::Io {
                path: manifest,
                source,
            });
        }
        InstalledModel::open(&target).inspect_err(|_| {
            let _ = std::fs::remove_dir_all(&target);
        })
    });
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    result
}

fn download_all(
    entry: &CatalogEntry,
    dir: &Path,
    base_url: &str,
    cancel: &AtomicBool,
    on_progress: &mut impl FnMut(Progress),
) -> Result<()> {
    // 파일마다 실제 크기를 알게 되면 바꿔 끼움
    let mut sizes: Vec<u64> = entry.files.iter().map(|f| f.approx_bytes).collect();
    let mut done_before = 0u64; // 앞 파일들 합계
    let mut last_report = Instant::now() - Duration::from_secs(1);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(NETWORK_TIMEOUT))
        .timeout_recv_response(Some(NETWORK_TIMEOUT))
        .timeout_per_read(Some(NETWORK_TIMEOUT))
        .build()
        .into();

    for (i, file) in entry.files.iter().enumerate() {
        let url = format!(
            "{}/{}/resolve/main/{}",
            base_url.trim_end_matches('/'),
            entry.repo,
            file.path
        );
        let dest = dir.join(file.path);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|source| Error::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        log::info!("다운로드: {url}");

        let mut resp = agent
            .get(&url)
            .call()
            .map_err(|e| Error::Download(format!("{}: {e}", file.path)))?;
        let expected = resp.body().content_length();
        if let Some(len) = expected {
            sizes[i] = len;
        }
        let mut reader = resp.body_mut().as_reader();
        let mut out = std::fs::File::create(&dest).map_err(|source| Error::Io {
            path: dest.clone(),
            source,
        })?;
        let mut buf = vec![0u8; 256 * 1024];
        let mut got = 0u64;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            let n = reader
                .read(&mut buf)
                .map_err(|e| Error::Download(format!("{}: {e}", file.path)))?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|source| Error::Io {
                path: dest.clone(),
                source,
            })?;
            got += n as u64;
            if last_report.elapsed() >= Duration::from_millis(100) {
                last_report = Instant::now();
                let total = sizes.iter().sum::<u64>().max(done_before + got);
                on_progress(Progress {
                    downloaded_bytes: done_before + got,
                    total_bytes: total,
                });
            }
        }
        out.flush().map_err(|source| Error::Io {
            path: dest.clone(),
            source,
        })?;
        if expected.is_some_and(|len| len != got) {
            return Err(Error::Download(format!(
                "{}: 받다가 끊김 ({got}/{} bytes)",
                file.path, sizes[i]
            )));
        }
        sizes[i] = got;
        done_before += got;
    }
    on_progress(Progress {
        downloaded_bytes: done_before,
        total_bytes: done_before,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::Manifest;
    use std::net::TcpListener;
    use std::path::PathBuf;
    use std::sync::Arc;

    #[test]
    fn catalog_manifests_are_valid() {
        for e in catalog() {
            let m = Manifest::from_str(&e.manifest, Path::new("x")).unwrap();
            assert_eq!(m.id, e.id);
            let mut listed = m.file_list();
            listed.sort();
            let mut files: Vec<_> = e.files.iter().map(|f| f.path).collect();
            files.sort();
            assert_eq!(listed, files, "{}", e.id);
        }
        assert!(find("whisper-small").is_some());
        assert!(find("없는거").is_none());
    }

    /// 테스트용 HTTP 서버: 요청 경로별로 내용을 돌려줌. 느리게 보내기 옵션.
    fn serve(files: Vec<(&'static str, Vec<u8>)>, slow: bool) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let files = Arc::new(files);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { break };
                let files = files.clone();
                std::thread::spawn(move || {
                    let mut req = [0u8; 2048];
                    let n = s.read(&mut req).unwrap_or(0);
                    let line = String::from_utf8_lossy(&req[..n]);
                    let path = line.split_whitespace().nth(1).unwrap_or("").to_string();
                    match files.iter().find(|(p, _)| path.ends_with(p)) {
                        Some((_, body)) => {
                            let head = format!(
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                body.len()
                            );
                            let _ = s.write_all(head.as_bytes());
                            for chunk in body.chunks(if slow { 1024 } else { body.len().max(1) }) {
                                if s.write_all(chunk).is_err() {
                                    return;
                                }
                                if slow {
                                    std::thread::sleep(Duration::from_millis(5));
                                }
                            }
                        }
                        None => {
                            let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                        }
                    }
                });
            }
        });
        format!("http://{addr}")
    }

    fn tiny_entry() -> CatalogEntry {
        let mut e = find("whisper-base").unwrap();
        e.id = "test-model";
        e.manifest = e.manifest.replace("whisper-base", "test-model");
        e
    }

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fillgi_dl_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn fake_files() -> Vec<(&'static str, Vec<u8>)> {
        vec![
            (ENCODER, vec![1u8; 300_000]),
            (DECODER, vec![2u8; 500_000]),
            (TOKENIZER, b"{}".to_vec()),
        ]
    }

    #[test]
    fn install_downloads_and_writes_manifest() {
        let base = serve(fake_files(), false);
        let dir = temp_dir("ok");
        let mut last = None;
        let m = install(&tiny_entry(), &dir, &base, &AtomicBool::new(false), |p| {
            last = Some(p)
        })
        .unwrap();
        assert_eq!(m.info.id, "test-model");
        assert_eq!(m.info.size_bytes, 300_000 + 500_000 + 2);
        // 마지막 진행률은 100%, 실제 크기 기준
        assert_eq!(
            last,
            Some(Progress {
                downloaded_bytes: 800_002,
                total_bytes: 800_002
            })
        );
        assert!(!dir.join(".download-test-model").exists());
        let listed = list(&dir);
        assert!(listed.iter().all(|c| !c.installed)); // 카탈로그 id가 아니므로
        // 다시 설치하면 에러
        assert!(install(&tiny_entry(), &dir, &base, &AtomicBool::new(false), |_| {}).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn progress_is_monotonic() {
        let base = serve(fake_files(), true);
        let dir = temp_dir("prog");
        let mut seen = Vec::new();
        install(&tiny_entry(), &dir, &base, &AtomicBool::new(false), |p| {
            seen.push(p)
        })
        .unwrap();
        assert!(seen.len() >= 3, "{seen:?}");
        for w in seen.windows(2) {
            assert!(w[1].downloaded_bytes >= w[0].downloaded_bytes);
        }
        assert!(seen.iter().all(|p| p.downloaded_bytes <= p.total_bytes));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cancel_cleans_up() {
        let base = serve(fake_files(), true);
        let dir = temp_dir("cancel");
        let cancel = AtomicBool::new(false);
        let r = install(&tiny_entry(), &dir, &base, &cancel, |p| {
            if p.downloaded_bytes > 50_000 {
                cancel.store(true, Ordering::Relaxed);
            }
        });
        assert!(matches!(r, Err(Error::Cancelled)), "{r:?}");
        assert!(!dir.join("test-model").exists());
        assert!(!dir.join(".download-test-model").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_file_fails_and_cleans_up() {
        let base = serve(vec![(ENCODER, vec![1u8; 10])], false);
        let dir = temp_dir("404");
        let r = install(&tiny_entry(), &dir, &base, &AtomicBool::new(false), |_| {});
        assert!(matches!(r, Err(Error::Download(_))), "{r:?}");
        assert!(std::fs::read_dir(&dir).unwrap().next().is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn list_marks_installed() {
        let dir = temp_dir("list");
        std::fs::create_dir_all(dir.join("whisper-small")).unwrap();
        std::fs::write(dir.join("whisper-small").join(MANIFEST_FILE), "x").unwrap();
        let l = list(&dir);
        assert_eq!(l.len(), 3);
        assert!(
            l.iter()
                .find(|c| c.id == "whisper-small")
                .unwrap()
                .installed
        );
        assert!(!l.iter().find(|c| c.id == "whisper-base").unwrap().installed);
        let json = serde_json::to_value(&l[0]).unwrap();
        assert!(json.get("sizeBytes").is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
