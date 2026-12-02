use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("파일을 읽을 수 없음 ({path}): {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("매니페스트 오류 ({path}): {message}")]
    Manifest { path: PathBuf, message: String },

    #[error("ONNX Runtime 오류: {0}")]
    Ort(String),

    #[error("토크나이저 오류: {0}")]
    Tokenizer(String),

    #[error("다운로드 실패: {0}")]
    Download(String),

    #[error("다운로드를 취소했습니다")]
    Cancelled,

    #[error("아직 지원하지 않음: {0}")]
    Unsupported(String),

    #[error("{0}")]
    Invalid(String),
}

impl<T> From<ort::Error<T>> for Error {
    fn from(e: ort::Error<T>) -> Self {
        Error::Ort(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;
