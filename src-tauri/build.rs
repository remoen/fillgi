fn main() {
    #[cfg(target_os = "macos")]
    link_swift_runtime();
    tauri_build::build()
}

/// screencapturekit의 Swift 브리지가 쓰는 호환 라이브러리(libswiftCompatibility*.a) 경로를 추가한다.
/// crate는 Xcode 툴체인 경로만 보므로 Command Line Tools만 설치된 환경에서 링크가 실패한다.
#[cfg(target_os = "macos")]
fn link_swift_runtime() {
    let Ok(out) = std::process::Command::new("xcrun").args(["--find", "swift"]).output() else {
        return;
    };
    let swift = std::path::PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    // <toolchain>/usr/bin/swift → <toolchain>/usr/lib/swift/macosx
    if let Some(usr) = swift.parent().and_then(|bin| bin.parent()) {
        let lib = usr.join("lib/swift/macosx");
        if lib.exists() {
            println!("cargo:rustc-link-search=native={}", lib.display());
        }
    }
}
