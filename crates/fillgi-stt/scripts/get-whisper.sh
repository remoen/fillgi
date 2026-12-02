#!/bin/sh
# Whisper ONNX 모델 받기 (HuggingFace onnx-community, int8 양자화 버전)
# 사용법 (레포 루트에서): sh crates/fillgi-stt/scripts/get-whisper.sh [tiny|base|small|large-v3-turbo]
set -e
SIZE=${1:-small}
DEST=${2:-models}
case "$SIZE" in tiny|base|small) MELS=80 ;; large-v3-turbo) MELS=128 ;; *) echo "모델: tiny base small large-v3-turbo"; exit 1 ;; esac
ID="whisper-$SIZE"
DIR="$DEST/$ID"
mkdir -p "$DIR/onnx"
for f in onnx/encoder_model_quantized.onnx onnx/decoder_model_merged_quantized.onnx tokenizer.json; do
  if [ -f "$DIR/$f" ]; then echo "있음: $f"; continue; fi
  echo "받는 중: $f"
  curl -fL -o "$DIR/$f" "https://huggingface.co/onnx-community/whisper-$SIZE/resolve/main/$f"
done
cat > "$DIR/fillgi.model.toml" <<TOML
id = "$ID"
name = "Whisper $SIZE (int8)"
family = "encoder-decoder"
languages = []
sample_rate = 16000
streaming = false

[files]
encoder = "onnx/encoder_model_quantized.onnx"
decoder = "onnx/decoder_model_merged_quantized.onnx"
tokenizer = "tokenizer.json"

[preprocess]
type = "whisper-mel"
n_mels = $MELS
TOML
echo "완료: $DIR"
