# Whisper ONNX 모델 받기 (HuggingFace onnx-community, int8 양자화 버전)
# 사용법 (레포 루트에서):
#   .\crates\fillgi-stt\scripts\get-whisper.ps1                 # whisper-small (약 250MB)
#   .\crates\fillgi-stt\scripts\get-whisper.ps1 large-v3-turbo  # 정확도 높음 (약 1.1GB)
param(
    [ValidateSet("tiny", "base", "small", "large-v3-turbo")]
    [string]$Size = "small",
    [string]$Dest = "models"
)
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"  # 진행바 끄면 다운로드가 훨씬 빠름

$repo = "onnx-community/whisper-$Size"
$id = "whisper-$Size"
$mels = if ($Size -eq "large-v3-turbo") { 128 } else { 80 }
$dir = Join-Path $Dest $id
New-Item -ItemType Directory -Force -Path (Join-Path $dir "onnx") | Out-Null

$files = @("onnx/encoder_model_quantized.onnx", "onnx/decoder_model_merged_quantized.onnx", "tokenizer.json")
foreach ($f in $files) {
    $out = Join-Path $dir $f
    if (Test-Path $out) { Write-Host "있음: $f"; continue }
    Write-Host "받는 중: $f"
    Invoke-WebRequest -Uri "https://huggingface.co/$repo/resolve/main/$f" -OutFile $out
}

@"
id = "$id"
name = "Whisper $Size (int8)"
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
n_mels = $mels
"@ | Set-Content -Encoding utf8 (Join-Path $dir "fillgi.model.toml")

Write-Host "완료: $dir"
