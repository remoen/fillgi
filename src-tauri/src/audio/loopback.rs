//! 프로그램/시스템 소리 캡처 — Windows WASAPI 프로세스 루프백 (Windows 10 2004 이상).
//! 따로 권한이 필요 없다. 시스템 소리는 필기 자신의 소리를 뺀 전체, 프로그램 소리는 그 프로세스 트리의 소리다.
//! 프로그램 id는 실행 파일 이름(`chrome.exe`)이다. PID는 바뀌므로 녹음을 시작할 때 찾는다.

use std::any::Any;
use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;

use anyhow::{anyhow, Context, Result};
use wasapi::{AudioClient, Direction, SampleType, StreamMode, WaveFormat};
use windows::core::{BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindow, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowThreadProcessId,
    IsWindowVisible, GWL_EXSTYLE, GW_OWNER, WS_EX_TOOLWINDOW,
};

use super::resample::Resampler;
use super::{downmix, spawn_capture, AudioApp, CaptureHandle, ChunkSender, Msg, SAMPLE_RATE};

pub enum Target {
    System,
    App(String),
}

/// 창이 있어도 소리를 낼 일이 없는 셸 프로세스
const IGNORED: &[&str] = &[
    "applicationframehost.exe",
    "textinputhost.exe",
    "shellexperiencehost.exe",
    "startmenuexperiencehost.exe",
    "searchhost.exe",
    "lockapp.exe",
];

/// 루프백으로 요청하는 형식. 프로세스 루프백은 장치 형식을 알려주지 않으므로 고정해서 받고 변환한다.
const CAPTURE_RATE: u32 = 48_000;
const CAPTURE_CHANNELS: usize = 2;

/// 창이 떠 있는 프로그램 목록 (실행 파일 이름 기준 중복 제거)
pub fn list_apps() -> Result<Vec<AudioApp>> {
    let own_pid = std::process::id();
    let own_exe = std::env::current_exe().ok().map(|p| exe_name(&p));
    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    for pid in window_pids()? {
        if pid == own_pid {
            continue;
        }
        let Some(path) = process_path(pid) else { continue };
        let exe = exe_name(Path::new(&path));
        if IGNORED.contains(&exe.as_str()) || own_exe.as_ref() == Some(&exe) || !seen.insert(exe.clone()) {
            continue;
        }
        apps.push(AudioApp { name: display_name(&path).unwrap_or_else(|| stem(&exe)), id: exe });
    }
    apps.sort_by_key(|a| a.name.to_lowercase());
    Ok(apps)
}

pub fn app_name(exe: &str) -> String {
    list_apps()
        .ok()
        .and_then(|apps| apps.into_iter().find(|a| a.id == exe))
        .map_or_else(|| stem(exe), |a| a.name)
}

pub fn start(target: Target, source: usize, tx: ChunkSender) -> Result<CaptureHandle> {
    match target {
        // 자기 프로세스 트리를 뺀 전체
        Target::System => open("system", std::process::id(), false, source, tx),
        // 그 프로그램의 루트 프로세스와 자식들
        Target::App(exe) => open(&format!("app-{exe}"), root_pid(&exe)?, true, source, tx),
    }
}

/// `include_tree`가 true면 pid의 프로세스 트리만, false면 그 트리를 뺀 나머지 전체를 받는다
fn open(name: &str, pid: u32, include_tree: bool, source: usize, tx: ChunkSender) -> Result<CaptureHandle> {
    spawn_capture(name, move || {
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<()>>(1);
        let flag = stop.clone();
        // COM 객체는 Send가 아니므로 만들기부터 해제까지 이 스레드에서 한다
        let thread = std::thread::Builder::new()
            .name(format!("loopback-{pid}"))
            .spawn(move || capture_loop(pid, include_tree, source, tx, &flag, ready_tx))?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Box::new(LoopGuard { stop, thread: Some(thread) }) as Box<dyn Any>),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                let _ = thread.join();
                Err(anyhow!("캡처 스레드가 비정상 종료되었습니다"))
            }
        }
    })
}

struct LoopGuard {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for LoopGuard {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn capture_loop(
    pid: u32,
    include_tree: bool,
    source: usize,
    tx: ChunkSender,
    stop: &AtomicBool,
    ready: mpsc::SyncSender<Result<()>>,
) {
    let init = || -> Result<_> {
        wasapi::initialize_mta().ok().context("COM 초기화 실패")?;
        let format = WaveFormat::new(32, 32, SampleType::Float, CAPTURE_RATE as usize, CAPTURE_CHANNELS, None);
        let mut client = AudioClient::new_application_loopback_client(pid, include_tree)
            .map_err(|e| anyhow!("소리 캡처를 열 수 없습니다 (Windows 10 2004 이상 필요): {e}"))?;
        let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 0 };
        client.initialize_client(&format, Direction::Capture, mode, None)?;
        let event = client.set_get_eventhandle()?;
        let capture = client.get_audiocaptureclient()?;
        client.start_stream()?;
        Ok((client, event, capture, format.get_blockalign() as usize))
    };
    let (client, event, capture, block_align) = match init() {
        Ok(v) => {
            let _ = ready.send(Ok(()));
            v
        }
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };

    let mut resampler = Resampler::new(CAPTURE_RATE, SAMPLE_RATE);
    let mut queue: VecDeque<u8> = VecDeque::new();
    while !stop.load(Ordering::Relaxed) {
        // 아무 소리도 나지 않으면 이벤트가 오지 않는다. 시간 초과는 정지 확인 기회일 뿐이다.
        // 빈 구간은 녹음 writer가 벽시계 기준으로 0을 채운다.
        if event.wait_for_event(100).is_err() {
            continue;
        }
        loop {
            match capture.get_next_packet_size() {
                Ok(Some(n)) if n > 0 => {}
                Ok(_) => break,
                Err(e) => {
                    log::warn!("루프백 패킷 크기 읽기 실패: {e}");
                    break;
                }
            }
            if let Err(e) = capture.read_from_device_to_deque(&mut queue) {
                log::warn!("루프백 읽기 실패: {e}");
                break;
            }
        }
        let whole = queue.len() / block_align * block_align;
        if whole == 0 {
            continue;
        }
        let bytes: Vec<u8> = queue.drain(..whole).collect();
        let floats: Vec<f32> = bytes
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        let samples = resampler.process(&downmix(&floats, CAPTURE_CHANNELS));
        if !samples.is_empty() && tx.send(Msg::Chunk { source, samples }).is_err() {
            break;
        }
    }
    if let Err(e) = client.stop_stream() {
        log::warn!("루프백 정지 실패: {e}");
    }
}

// ── 프로세스와 창 ──

/// 사용자에게 보이는 최상위 창을 가진 프로세스 (앞에 있는 창 순서)
fn window_pids() -> Result<Vec<u32>> {
    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let pids = unsafe { &mut *(lparam.0 as *mut Vec<u32>) };
        if unsafe { is_app_window(hwnd) } {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
            if pid != 0 && !pids.contains(&pid) {
                pids.push(pid);
            }
        }
        BOOL(1)
    }
    let mut pids: Vec<u32> = Vec::new();
    unsafe { EnumWindows(Some(visit), LPARAM(&mut pids as *mut Vec<u32> as isize)) }
        .context("창 목록을 읽을 수 없습니다")?;
    Ok(pids)
}

unsafe fn is_app_window(hwnd: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || GetWindowTextLengthW(hwnd) == 0 {
            return false;
        }
        if GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.is_invalid()) {
            return false;
        }
        if GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return false;
        }
        // 다른 가상 데스크톱에 있거나 숨겨진 UWP 창
        let mut cloaked = 0u32;
        let ok = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut c_void,
            size_of::<u32>() as u32,
        );
        !(ok.is_ok() && cloaked != 0)
    }
}

fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let res = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(handle);
        res.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// pid → (부모 pid, 실행 파일 이름 소문자)
fn process_table() -> Result<HashMap<u32, (u32, String)>> {
    let mut table = HashMap::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).context("프로세스 목록을 읽을 수 없습니다")?;
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut entry).is_ok();
        while more {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            let exe = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
            table.insert(entry.th32ProcessID, (entry.th32ParentProcessID, exe));
            more = Process32NextW(snap, &mut entry).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    Ok(table)
}

/// 프로그램의 루트 프로세스. Chrome처럼 소리를 자식 프로세스에서 내는 프로그램도 트리째 잡으려면 루트가 필요하다.
fn root_pid(exe: &str) -> Result<u32> {
    let table = process_table()?;
    let is_exe = |pid: &u32| table.get(pid).is_some_and(|(_, e)| e == exe);
    let start = window_pids()?
        .into_iter()
        .find(is_exe)
        .or_else(|| table.keys().copied().find(is_exe))
        .with_context(|| format!("실행 중인 프로그램을 찾을 수 없습니다: {exe}"))?;

    // 같은 실행 파일인 부모를 따라 올라간다 (PID 재사용으로 생기는 순환을 막으려고 횟수를 제한)
    let mut pid = start;
    for _ in 0..32 {
        match table.get(&pid) {
            Some((parent, _)) if *parent != pid && is_exe(parent) => pid = *parent,
            _ => break,
        }
    }
    Ok(pid)
}

fn exe_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn stem(exe: &str) -> String {
    let stem = exe.strip_suffix(".exe").unwrap_or(exe);
    let mut chars = stem.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// 실행 파일의 "파일 설명" (예: chrome.exe → Google Chrome)
fn display_name(path: &str) -> Option<String> {
    unsafe {
        let path_w = wide(path);
        let size = GetFileVersionInfoSizeW(PCWSTR(path_w.as_ptr()), None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(PCWSTR(path_w.as_ptr()), None, size, data.as_mut_ptr() as *mut c_void).ok()?;

        let query = |key: &str| -> Option<(*const c_void, u32)> {
            let key_w = wide(key);
            let mut ptr: *mut c_void = std::ptr::null_mut();
            let mut len = 0u32;
            VerQueryValueW(data.as_ptr() as *const c_void, PCWSTR(key_w.as_ptr()), &mut ptr, &mut len)
                .as_bool()
                .then_some((ptr as *const c_void, len))
                .filter(|(p, l)| !p.is_null() && *l > 0)
        };

        let (ptr, len) = query("\\VarFileInfo\\Translation")?;
        let pairs = std::slice::from_raw_parts(ptr as *const u16, len as usize / 2);
        for pair in pairs.chunks_exact(2) {
            let key = format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", pair[0], pair[1]);
            if let Some((p, l)) = query(&key) {
                let text = std::slice::from_raw_parts(p as *const u16, l as usize);
                let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
                let name = String::from_utf16_lossy(&text[..end]).trim().to_string();
                if !name.is_empty() {
                    return Some(name);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// 1초짜리 440Hz 사인파 WAV
    fn write_tone(path: &Path) {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 44_100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        for i in 0..44_100 {
            let t = i as f32 / 44_100.0;
            w.write_sample(((t * 440.0 * std::f32::consts::TAU).sin() * 0.2 * i16::MAX as f32) as i16).unwrap();
        }
        w.finalize().unwrap();
    }

    #[test]
    fn stem_capitalizes_exe_name() {
        assert_eq!(stem("chrome.exe"), "Chrome");
        assert_eq!(stem("zoom"), "Zoom");
    }

    #[test]
    #[ignore = "실제 오디오 출력 장치 필요, 스피커로 소리가 난다"]
    fn loopback_separates_processes() {
        println!("apps: {:?}", list_apps().unwrap().iter().map(|a| (&a.id, &a.name)).collect::<Vec<_>>());

        let wav = std::env::temp_dir().join("fillgi-loopback-test.wav");
        write_tone(&wav);
        // 재생하는 PowerShell 프로세스
        let mut player = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command"])
            .arg(format!(
                "$p = New-Object Media.SoundPlayer '{}'; for ($i = 0; $i -lt 4; $i++) {{ $p.PlaySync() }}",
                wav.display()
            ))
            .spawn()
            .unwrap();
        // 소리를 내지 않는 무관한 프로세스
        let mut idle = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", "Start-Sleep 6"])
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(800));

        let (tx, rx) = mpsc::channel();
        let handles = vec![
            open("player", player.id(), true, 0, tx.clone()).unwrap(),
            open("idle", idle.id(), true, 1, tx.clone()).unwrap(),
            // 시스템 소리 모드(트리 제외). 재생기가 이 테스트의 자식이라 자기 pid 대신 무관한 프로세스를 뺀다.
            open("system", idle.id(), false, 2, tx.clone()).unwrap(),
        ];
        std::thread::sleep(Duration::from_secs(2));
        handles.into_iter().for_each(CaptureHandle::stop);
        let _ = player.kill();
        let _ = idle.kill();

        let (mut p, mut i, mut s) = (0f32, 0f32, 0f32);
        while let Ok(Msg::Chunk { source, samples }) = rx.try_recv() {
            let m = samples.iter().fold(0f32, |m, x| m.max(x.abs()));
            match source {
                0 => p = p.max(m),
                1 => i = i.max(m),
                _ => s = s.max(m),
            }
        }
        println!("player peak {p:.3}, idle peak {i:.3}, system peak {s:.3}");
        assert!(p > 0.05, "재생 중인 프로세스의 소리가 잡히지 않음");
        assert!(i < 0.01, "무관한 프로세스에서 소리가 잡힘");
        assert!(s > 0.05, "시스템 소리가 잡히지 않음");
    }
}
