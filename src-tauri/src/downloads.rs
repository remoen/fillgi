//! 설정 > 모델에서 모델 받기. 받을 수 있는 목록과 설치는 엔진(`fillgi_stt::catalog`)이 담당하고,
//! 여기서는 진행 상황을 `model:download` 이벤트로 보내고 취소 플래그를 관리한다.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Result, anyhow, bail};
use fillgi_stt::catalog;
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::paths;

/// 받는 중인 모델 id -> 취소 플래그
#[derive(Default)]
pub struct Downloads {
    running: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    model_id: String,
    downloaded_bytes: u64,
    total_bytes: u64,
}

impl Downloads {
    /// 모델을 받아 설치한다. 끝까지 받으면 true, 취소하면 false. 블로킹이므로 워커 스레드에서 호출.
    pub fn download(&self, app: &AppHandle, id: &str) -> Result<bool> {
        let entry = catalog::find(id).ok_or_else(|| anyhow!("받을 수 없는 모델: {id}"))?;
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut running = self.running.lock();
            if running.contains_key(id) {
                bail!("이미 받는 중입니다: {}", entry.name);
            }
            running.insert(id.to_string(), cancel.clone());
        }

        let result = paths::models_dir(app).and_then(|dir| {
            catalog::install(&entry, &dir, catalog::HUGGINGFACE, &cancel, |p| {
                let _ = app.emit(
                    "model:download",
                    DownloadProgress {
                        model_id: id.to_string(),
                        downloaded_bytes: p.downloaded_bytes,
                        total_bytes: p.total_bytes,
                    },
                );
            })
            .map_err(anyhow::Error::from)
        });
        self.running.lock().remove(id);

        match result {
            Ok(model) => {
                log::info!("모델 설치: {} ({})", model.info.id, model.dir.display());
                Ok(true)
            }
            Err(e) if matches!(e.downcast_ref(), Some(fillgi_stt::Error::Cancelled)) => Ok(false),
            Err(e) => Err(e),
        }
    }

    pub fn cancel(&self, id: &str) {
        if let Some(flag) = self.running.lock().get(id) {
            flag.store(true, Ordering::Relaxed);
        }
    }
}
