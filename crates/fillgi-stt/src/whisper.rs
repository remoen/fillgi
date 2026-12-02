//! encoder-decoder 패밀리: Whisper 계열
//!
//! ```text
//! 오디오 ─ mel ─> [encoder] ─ hidden ─┐
//!                                      v
//! <|sot|><|ko|><|transcribe|><|notimestamps|> ─> [decoder] ─> 다음 토큰 ─> ... <|endoftext|>
//! ```
//!
//! 디코더는 optimum이 만드는 `decoder_model_merged.onnx`(KV캐시 내장)를 기본으로 쓰고,
//! 캐시 입력이 없는 디코더면 매 단계 전체 토큰을 다시 넣는 방식으로 돌아감 (느리지만 동작함).

use crate::error::{Error, Result};
use crate::manifest::{DecoderConfig, Preprocess, TensorNames};
use crate::mel::MelExtractor;
use crate::recognizer::{LoadOptions, Recognizer, open_session};
use crate::registry::{InstalledModel, ModelInfo};
use ort::session::{Session, SessionInputValue};
use ort::value::{DynValue, Tensor, TensorElementType, ValueType};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use tokenizers::Tokenizer;

pub struct Whisper {
    info: ModelInfo,
    mel: MelExtractor,
    encoder: Session,
    decoder: Session,
    tokenizer: Tokenizer,
    cfg: DecoderConfig,
    names: TensorNames,
    kv: Option<KvLayout>,
    sot: u32,
    eos: u32,
    task: Option<u32>,
    no_timestamps: Option<u32>,
    /// 언어 코드 -> 토큰 id (예: "ko" -> <|ko|>)
    lang_tokens: HashMap<String, u32>,
    /// 텍스트 중간에 나오면 안 되는 특수 토큰들
    suppress: HashSet<u32>,
}

/// merged 디코더의 KV캐시 입력 정보
struct KvLayout {
    /// (입력 이름, 출력 이름, heads, head_dim)
    entries: Vec<(String, String, i64, i64)>,
    use_cache_branch: bool,
}

impl Whisper {
    pub fn load(model: &InstalledModel, opts: &LoadOptions) -> Result<Self> {
        let m = &model.manifest;
        let mel = match m.preprocess {
            Preprocess::WhisperMel {
                n_mels,
                n_fft,
                hop_length,
                chunk_seconds,
            } => MelExtractor::new(m.sample_rate, n_fft, hop_length, n_mels, chunk_seconds),
            Preprocess::Raw { .. } => {
                return Err(Error::Unsupported(
                    "encoder-decoder + raw 전처리 (지원 예정)".into(),
                ));
            }
        };
        let need = |f: &Option<String>, what: &str| {
            f.clone()
                .ok_or_else(|| Error::Invalid(format!("files.{what} 없음")))
        };
        let encoder = open_session(&model.path(&need(&m.files.encoder, "encoder")?), opts)?;
        let decoder = open_session(&model.path(&need(&m.files.decoder, "decoder")?), opts)?;
        let tok_path = model.path(&m.files.tokenizer);
        let tokenizer = Tokenizer::from_file(&tok_path)
            .map_err(|e| Error::Tokenizer(format!("{}: {e}", tok_path.display())))?;

        check_float_input(&encoder, &m.tensors.input_features)?;
        let kv = KvLayout::detect(&decoder, &m.tensors)?;

        let id = |t: &str| tokenizer.token_to_id(t);
        let req = |t: &str| {
            id(t).ok_or_else(|| Error::Tokenizer(format!("토크나이저에 {t} 토큰이 없음")))
        };
        let sot = req(&m.decoder.start_token)?;
        let eos = req(&m.decoder.eos_token)?;
        let task = if m.decoder.task_token.is_empty() {
            None
        } else {
            id(&m.decoder.task_token)
        };
        let no_timestamps = if m.decoder.no_timestamps_token.is_empty() {
            None
        } else {
            id(&m.decoder.no_timestamps_token)
        };
        let lang_tokens = find_language_tokens(&tokenizer, &m.decoder.language_token);

        // 추가 토큰(특수 토큰, 타임스탬프 등)은 eos 빼고 전부 막음
        let suppress = tokenizer
            .get_added_tokens_decoder()
            .keys()
            .copied()
            .filter(|&t| t != eos)
            .collect();

        Ok(Self {
            info: model.info.clone(),
            mel,
            encoder,
            decoder,
            tokenizer,
            cfg: m.decoder.clone(),
            names: m.tensors.clone(),
            kv,
            sot,
            eos,
            task,
            no_timestamps,
            lang_tokens,
            suppress,
        })
    }

    fn encode(&mut self, samples: &[f32]) -> Result<DynValue> {
        let feats = self.mel.compute(samples);
        let shape = [1usize, self.mel.n_mels(), self.mel.n_frames()];
        let input = Tensor::from_array((shape, feats))?;
        let mut out = self.encoder.run(vec![(
            self.names.input_features.as_str(),
            SessionInputValue::from(input),
        )])?;
        out.remove(&self.names.encoder_output).ok_or_else(|| {
            Error::Invalid(format!("인코더 출력 {} 없음", self.names.encoder_output))
        })
    }

    fn prompt(&self, lang: Option<u32>) -> Vec<u32> {
        let mut p = vec![self.sot];
        if let Some(l) = lang {
            p.push(l);
            // 영어 전용 모델은 언어/작업 토큰이 없음
            if let Some(t) = self.task {
                p.push(t);
            }
        }
        if let Some(t) = self.no_timestamps {
            p.push(t);
        }
        p
    }

    /// 다국어 모델에서 언어 자동 감지: <|sot|> 다음 토큰 중 언어 토큰만 비교
    fn detect_language(&mut self, hidden: &DynValue) -> Result<Option<u32>> {
        if self.lang_tokens.is_empty() {
            return Ok(None);
        }
        let mut state = DecodeState::default();
        let logits = self.step(hidden, &[self.sot], &mut state)?;
        let best = self
            .lang_tokens
            .values()
            .copied()
            .filter(|&t| (t as usize) < logits.len())
            .max_by(|&a, &b| logits[a as usize].total_cmp(&logits[b as usize]));
        Ok(best)
    }

    /// 디코더 한 단계. `new_tokens`는 이번에 새로 넣는 토큰 (첫 단계는 프롬프트 전체).
    /// 마지막 위치의 logits를 돌려줌.
    fn step(
        &mut self,
        hidden: &DynValue,
        new_tokens: &[u32],
        state: &mut DecodeState,
    ) -> Result<Vec<f32>> {
        let n = &self.names;
        // 캐시가 없는 디코더면 매번 전체 시퀀스
        state.all.extend_from_slice(new_tokens);
        let ids: Vec<i64> = match self.kv {
            Some(_) => new_tokens.iter().map(|&t| t as i64).collect(),
            None => state.all.iter().map(|&t| t as i64).collect(),
        };
        let ids_len = ids.len();
        let input_ids = Tensor::from_array(([1usize, ids_len], ids))?;

        let mut inputs: Vec<(Cow<'_, str>, SessionInputValue<'_>)> = vec![
            (Cow::Borrowed(n.input_ids.as_str()), input_ids.into()),
            (
                Cow::Borrowed(n.encoder_hidden_states.as_str()),
                hidden.into(),
            ),
        ];

        if let Some(kv) = &self.kv {
            let first = state.cache.is_empty();
            if first {
                // 빈 캐시 [1, heads, 0, head_dim]
                for (inp, _, heads, dim) in &kv.entries {
                    let empty = Tensor::<f32>::from_array((
                        [1usize, *heads as usize, 0, *dim as usize],
                        Vec::<f32>::new(),
                    ))?;
                    state.cache.insert(inp.clone(), empty.into_dyn());
                }
            }
            for (inp, ..) in &kv.entries {
                inputs.push((Cow::Owned(inp.clone()), (&state.cache[inp]).into()));
            }
            if kv.use_cache_branch {
                let flag = Tensor::from_array(([1usize], vec![!first]))?;
                inputs.push((Cow::Borrowed(n.use_cache_branch.as_str()), flag.into()));
            }
        }

        let mut out = self.decoder.run(inputs)?;
        let logits = out
            .remove(&n.logits)
            .ok_or_else(|| Error::Invalid(format!("디코더 출력 {} 없음", n.logits)))?;
        let (shape, data) = logits.try_extract_tensor::<f32>()?;
        // [1, seq, vocab] -> 마지막 위치
        let vocab = *shape.last().unwrap_or(&0) as usize;
        let last = data[data.len() - vocab..].to_vec();

        if let Some(kv) = &self.kv {
            let first_done = state.steps == 0;
            for (inp, outp, ..) in &kv.entries {
                // 인코더 쪽 캐시는 첫 단계에서 한 번만 계산됨 -> 그 뒤로는 유지
                if !first_done && inp.contains(".encoder.") {
                    continue;
                }
                let v = out
                    .remove(outp.as_str())
                    .ok_or_else(|| Error::Invalid(format!("디코더 출력 {outp} 없음")))?;
                state.cache.insert(inp.clone(), v);
            }
        }
        state.steps += 1;
        Ok(last)
    }

    fn greedy(&mut self, hidden: &DynValue, prompt: Vec<u32>) -> Result<Vec<u32>> {
        let mut state = DecodeState::default();
        let mut out: Vec<u32> = Vec::new();
        let mut feed = prompt;
        for _ in 0..self.cfg.max_new_tokens {
            let mut logits = self.step(hidden, &feed, &mut state)?;
            for &t in &self.suppress {
                if let Some(v) = logits.get_mut(t as usize) {
                    *v = f32::NEG_INFINITY;
                }
            }
            let next = argmax(&logits) as u32;
            if next == self.eos {
                break;
            }
            out.push(next);
            if let Some(keep) = repetition_cut(&out) {
                out.truncate(keep);
                break;
            }
            feed = vec![next];
        }
        Ok(out)
    }
}

#[derive(Default)]
struct DecodeState {
    cache: HashMap<String, DynValue>,
    all: Vec<u32>,
    steps: usize,
}

impl Recognizer for Whisper {
    fn info(&self) -> &ModelInfo {
        &self.info
    }

    fn max_samples(&self) -> usize {
        self.mel.n_samples()
    }

    fn supported_languages(&self) -> Vec<String> {
        if !self.info.languages.is_empty() {
            return self.info.languages.clone();
        }
        let mut v: Vec<_> = self.lang_tokens.keys().cloned().collect();
        v.sort();
        v
    }

    fn transcribe_chunk(&mut self, samples: &[f32], language: Option<&str>) -> Result<String> {
        if samples.is_empty() {
            return Ok(String::new());
        }
        let hidden = self.encode(samples)?;
        let lang = match language {
            Some(code) => {
                let code = code.split(['-', '_']).next().unwrap_or(code).to_lowercase();
                match self.lang_tokens.get(&code) {
                    Some(&t) => Some(t),
                    // 영어 전용 모델이면 언어 토큰 없이 진행
                    None if self.lang_tokens.is_empty() => None,
                    None => {
                        return Err(Error::Invalid(format!(
                            "이 모델은 '{code}' 언어를 지원하지 않음"
                        )));
                    }
                }
            }
            None => self.detect_language(&hidden)?,
        };
        let prompt = self.prompt(lang);
        let tokens = self.greedy(&hidden, prompt)?;
        let text = self
            .tokenizer
            .decode(&tokens, true)
            .map_err(|e| Error::Tokenizer(e.to_string()))?;
        Ok(text.trim().to_string())
    }
}

impl KvLayout {
    fn detect(decoder: &Session, names: &TensorNames) -> Result<Option<Self>> {
        let output_names: HashSet<&str> = decoder.outputs().iter().map(|o| o.name()).collect();
        let mut entries = Vec::new();
        let mut use_cache_branch = false;
        for input in decoder.inputs() {
            let name = input.name();
            if name == names.use_cache_branch {
                use_cache_branch = true;
                continue;
            }
            let Some(rest) = name.strip_prefix(names.past_prefix.as_str()) else {
                continue;
            };
            let out = format!("{}{rest}", names.present_prefix);
            if !output_names.contains(out.as_str()) {
                return Err(Error::Invalid(format!(
                    "캐시 입력 {name}에 대응하는 출력 {out}이 없음"
                )));
            }
            let ValueType::Tensor { ty, shape, .. } = input.dtype() else {
                return Err(Error::Invalid(format!("{name}이 텐서가 아님")));
            };
            if *ty != TensorElementType::Float32 {
                return Err(Error::Unsupported(format!(
                    "{name}: {ty:?} 캐시 (float32 모델을 쓰세요)"
                )));
            }
            if shape.len() != 4 || shape[1] <= 0 || shape[3] <= 0 {
                return Err(Error::Invalid(format!(
                    "{name}의 모양을 알 수 없음: {:?}",
                    &shape[..]
                )));
            }
            entries.push((name.to_string(), out, shape[1], shape[3]));
        }
        if entries.is_empty() {
            log::info!("디코더에 KV캐시 입력이 없음: 캐시 없이 디코딩 (느림)");
            return Ok(None);
        }
        Ok(Some(Self {
            entries,
            use_cache_branch,
        }))
    }
}

fn check_float_input(session: &Session, name: &str) -> Result<()> {
    let input = session
        .inputs()
        .iter()
        .find(|i| i.name() == name)
        .ok_or_else(|| Error::Invalid(format!("인코더 입력 {name} 없음")))?;
    match input.dtype() {
        ValueType::Tensor {
            ty: TensorElementType::Float32,
            ..
        } => Ok(()),
        other => Err(Error::Unsupported(format!(
            "인코더 입력 형식 {other:?} (float32 모델을 쓰세요)"
        ))),
    }
}

/// `<|{lang}|>` 형식 토큰을 전부 찾음. 언어 코드는 소문자 2~3글자 (en, ko, haw, yue ...)
fn find_language_tokens(tok: &Tokenizer, pattern: &str) -> HashMap<String, u32> {
    let Some((pre, post)) = pattern.split_once("{lang}") else {
        return HashMap::new();
    };
    tok.get_added_tokens_decoder()
        .iter()
        .filter_map(|(&id, t)| {
            let code = t.content.strip_prefix(pre)?.strip_suffix(post)?;
            let ok = (2..=3).contains(&code.len()) && code.chars().all(|c| c.is_ascii_lowercase());
            ok.then(|| (code.to_string(), id))
        })
        .collect()
}

fn argmax(v: &[f32]) -> usize {
    v.iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map(|(i, _)| i)
        .unwrap_or(0)
}

/// 같은 토큰 묶음이 계속 반복되면(환각 루프) 반복 한 번만 남기고 자를 위치를 돌려줌
fn repetition_cut(tokens: &[u32]) -> Option<usize> {
    for period in 1..=8 {
        let times = if period == 1 { 10 } else { 4 };
        let span = period * times;
        if tokens.len() < span {
            continue;
        }
        let tail = &tokens[tokens.len() - span..];
        let unit = &tail[..period];
        if tail.chunks(period).all(|c| c == unit) {
            return Some(tokens.len() - span + period);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argmax_basic() {
        assert_eq!(argmax(&[0.1, 3.0, -1.0, 2.9]), 1);
        assert_eq!(argmax(&[f32::NEG_INFINITY, -5.0]), 1);
    }

    #[test]
    fn repetition_detected() {
        let mut t = vec![1, 2, 3];
        t.extend([7, 8].repeat(4));
        assert_eq!(repetition_cut(&t), Some(5)); // 1 2 3 7 8
        let mut t = vec![5];
        t.extend([9].repeat(10));
        assert_eq!(repetition_cut(&t), Some(2));
        assert_eq!(repetition_cut(&[1, 2, 3, 4, 5, 6, 7, 8]), None);
        assert_eq!(repetition_cut(&[4, 4, 4]), None);
    }
}
