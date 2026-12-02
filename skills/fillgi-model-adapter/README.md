# fillgi-model-adapter (예정)

임의의 STT 모델(Hugging Face 등)을 fillgi가 로드할 수 있는 형식으로 변환하는 LLM Agent 스킬입니다.

산출물:

```
<model-id>/
├─ fillgi.model.toml   # 매니페스트: id, name, family, languages, sample_rate, streaming, files, tokenizer
├─ *.onnx              # ONNX로 export된 그래프
└─ tokenizer.*         # 토크나이저/vocab
```

스킬은 Rust 코드를 생성하지 않습니다. 엔진이 지원하는 아키텍처 패밀리 중 하나에 맞춰
입출력 텐서 이름·전처리(멜 스펙트로그램 파라미터 등)를 매니페스트에 기술하는 것이 핵심입니다.
매니페스트 스펙은 엔진(`crates/fillgi-stt`)과 함께 확정합니다.
