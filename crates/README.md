# crates

Tauri에 의존하지 않는 Rust 라이브러리를 둡니다. 루트 `Cargo.toml` workspace의 `members`에 추가하세요.

예정:

- `fillgi-stt` — ort 기반 추론 엔진. `fillgi.model.toml` 매니페스트를 읽고, 아키텍처 패밀리
  (`ctc` / `encoder-decoder` / `transducer`)별 파이프라인으로 오디오 → 텍스트를 수행합니다.
  `src-tauri`는 이 crate를 감싸 IPC 계약([docs/ipc-contract.md](../docs/ipc-contract.md))을 구현합니다.
