# Fillgi Model Adapter

Hugging Face의 Whisper 음성 인식 모델을 Fillgi 모델 패키지로 만드는 Python CLI입니다. 저장소의 리비전을 고정하고 기존 ONNX 그래프를 우선 검사합니다. 엔진 계약에 맞는 그래프가 없으면 Transformers safetensors 체크포인트를 내보냅니다.

## 설치

Fillgi 저장소 루트에서 Python 3.11 또는 3.12 가상환경을 사용합니다. ONNX 재사용에는 PyTorch가 필요 없습니다.

```powershell
py -3.12 -m venv ./skills/fillgi-model-adapter/.venv
$python = "./skills/fillgi-model-adapter/.venv/Scripts/python.exe"
& $python -m pip install -e "./skills/fillgi-model-adapter[test]"
& $python -m pip install "torch>=2.9,<2.10" --index-url https://download.pytorch.org/whl/cpu
```

마지막 명령은 safetensors 내보내기용입니다. 기본 인덱스를 사용하는 환경에서는 `-e "./skills/fillgi-model-adapter[export,test]"`로 설치할 수도 있습니다. macOS와 Linux에서는 같은 디렉터리에 `python3 -m venv`로 가상환경을 만든 뒤 그 안의 `bin/python`을 사용합니다.

## 변환 및 설치

가상환경을 활성화하거나 `fillgi-adapt` 대신 가상환경의 `Scripts\fillgi-adapt.exe`를 사용합니다. 아래 예시는 저장소 루트에서 실행합니다.

```text
fillgi-adapt inspect https://huggingface.co/openai/whisper-tiny
fillgi-adapt plan openai/whisper-tiny
fillgi-adapt convert openai/whisper-tiny --output ./models/tiny-package --progress
fillgi-adapt validate ./models/tiny-package --sample ./sample.wav --expected "a known phrase from the recording" --lang en
fillgi-adapt install ./models/tiny-package --sample ./sample.wav --expected "a known phrase from the recording" --lang en
```

`adapt`는 변환, 검증, 설치를 한 번에 실행합니다. `--revision`으로 브랜치, 태그, SHA를 지정할 수 있으며, 변환 보고서에는 실제 사용한 SHA가 남습니다. `plan`에서 파일 크기와 전략 후보를 확인한 뒤 필요한 경우 `--max-download-mib`로 기본 512 MiB의 누적 파일 예산을 조정합니다. `--strategy reuse-onnx` 또는 `--strategy export-safetensors`는 각각의 경로만 실행합니다. 기존 출력 폴더는 보존되므로 같은 패키지를 다시 확인하려면 `validate`를 사용합니다.

실제 추론은 Rust 1.92 이상과 플랫폼 빌드 도구가 준비된 Fillgi 체크아웃에서 Cargo로 실행합니다. 이미 빌드한 `transcribe` 바이너리는 `--engine`으로 지정할 수 있습니다. `--expected`에는 WAV에서 연속으로 발화된 문구를 지정합니다. 구두점과 대소문자를 정규화한 전사문에 그 문구가 있어야 통과합니다. 원본 체크포인트와의 토큰 비교에는 모델의 샘플레이트와 같은 모노 PCM16 WAV를 한 청크 이내 길이로 사용합니다.

`convert`는 산출물과 ONNX를 검사하며, 샘플 없이 실행하면 음성 검증 결과를 `skipped`로 기록합니다. `install`은 설치 사본으로 실제 Fillgi 추론을 다시 실행하고 성공한 패키지만 게시합니다. 기본 모델 디렉터리는 Windows에서 `%APPDATA%/io.github.remoen.fillgi/models`, macOS에서 `~/Library/Application Support/io.github.remoen.fillgi/models`, Linux에서 `$XDG_DATA_HOME/io.github.remoen.fillgi/models`입니다. 앱에서 표시하는 모델 경로가 다르거나 테스트용 레지스트리를 사용하려면 `--models-dir`을 지정합니다.

## 지원 범위

- Whisper ASR의 float32 그래프 입출력을 지원합니다. 양자화 가중치는 그래프 검사, CPU ONNX Runtime 세션 및 실제 추론이 통과하는 경우 재사용할 수 있습니다.
- 캐시 없는 디코더와 Fillgi에 맞는 merged KV-cache 디코더를 검사합니다. 신규 내보내기는 캐시 없는 경로를 사용하며 긴 전사에서는 더 느릴 수 있습니다.
- Whisper 전처리와 토크나이저, 엔진이 처리할 수 있는 프롬프트를 갖춘 전체 체크포인트를 지원합니다. 사전 처리, 파일 또는 엔진 계약이 다른 경우 오류 코드와 원인을 반환합니다.
- CTC에는 파형 전처리와 CTC recognizer가, Transducer에는 prediction/joint 네트워크와 검색을 지원하는 recognizer가 필요합니다. 원격 Python 코드, pickle 가중치, LoRA 단독 체크포인트와 다른 모델 아키텍처는 지원 범위 밖입니다.
- Hub가 요구하는 접근 동의는 모델 페이지에서 완료한 뒤 `hf auth login`으로 인증합니다. 라이선스와 접근 제한은 `inspect`에서 확인합니다. 라이선스가 없는 모델의 재배포 권한은 확인이 필요합니다.

Rust 계약의 출처는 [모델 매니페스트](../../docs/model-manifest.md), [Whisper 엔진](../../crates/fillgi-stt/src/whisper.rs), [레지스트리](../../crates/fillgi-stt/src/registry.rs)입니다. 매니페스트 문서의 패밀리 열거형에는 CTC와 Transducer도 포함되지만 실제 로더는 Whisper만 실행합니다.

실제 가중치로 확인한 리비전, Fillgi 전사 결과와 미검증 범위는 [Windows 통합 검증](PLAN.md#windows-통합-검증)에 정리했습니다.

## 앱 및 Agent 연동

CLI의 stdout은 `ok`와 `result` 또는 `error`를 담는 JSON 한 줄입니다. 변환, 검증, 설치에 `--progress`를 주면 단계와 예상 다운로드 바이트가 stderr의 JSON 이벤트로 나옵니다. 라이브러리나 런타임의 진단 메시지도 stderr에 출력될 수 있습니다. 성공은 종료 코드 0, 도메인 오류는 1, CLI 인자 오류는 2, 키보드 취소는 130입니다. Tauri는 CLI를 자식 프로세스로 실행하거나 Python에서 `hub.inspect`, `hub.plan`, `pipeline.convert`, `pipeline.validate`, `pipeline.install`을 호출할 수 있습니다. 진행 콜백은 단계별 취소에 사용할 수 있습니다. 프로세스 강제 종료 후에는 실행 중인 변환이 없는지 확인하고 남은 숨김 작업 폴더와 잠금을 정리하면 됩니다.

Agent 스킬의 원본은 이 디렉터리입니다. 프로젝트 루트에서 원하는 Agent의 스킬 경로에 이 폴더를 복사하거나 링크합니다.

| Agent       | 프로젝트에서 발견하는 경로                     |
| ----------- | ---------------------------------------------- |
| Claude Code | `.claude/skills/fillgi-model-adapter/SKILL.md` |
| Codex       | `.agents/skills/fillgi-model-adapter/SKILL.md` |

Windows에서는 `New-Item -ItemType Junction`으로 디렉터리를 연결할 수 있습니다. 프로젝트 설정은 [Claude Code 스킬 문서](https://code.claude.com/docs/en/skills)와 [Codex 스킬 문서](https://developers.openai.com/codex/skills)를 참고합니다.

```text
python -m pytest -q skills/fillgi-model-adapter/tests
cargo test --locked -p fillgi-stt
```
