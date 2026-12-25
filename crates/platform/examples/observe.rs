//! THROWAWAY experiment: the real `apps::watch`, with a window that does what the shell will do.
use smooth_platform::apps;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering::SeqCst};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

static START: OnceLock<Instant> = OnceLock::new();
static HWIN: AtomicIsize = AtomicIsize::new(0);
static CREATED: AtomicU32 = AtomicU32::new(0);
static NOTICES: AtomicU32 = AtomicU32::new(0);
static READS: AtomicU32 = AtomicU32::new(0);
static LAST: Mutex<Option<Instant>> = Mutex::new(None);
static SHOWN: Mutex<Vec<String>> = Mutex::new(vec![]);
const NEWS: u32 = WM_APP + 3;
const QUIET: Duration = Duration::from_secs(3);
fn log(s: String) {
    println!("[{:7.2}] {s}", START.get().unwrap().elapsed().as_secs_f32());
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m == NEWS {
            apps::told(w, l);
            NOTICES.fetch_add(1, SeqCst);
            *LAST.lock().unwrap() = Some(Instant::now());
            log("   notice".into());
            return LRESULT(0);
        }
        if m == CREATED.load(SeqCst) {
            log("   TaskbarCreated: asking again".into());
            apps::watch(HWIN.load(SeqCst), NEWS);
            return LRESULT(0);
        }
        DefWindowProcW(h, m, w, l)
    }
}
fn names() -> Vec<String> {
    apps::installed().into_iter().map(|a| a.name).collect()
}
fn until(name: &str, want: bool) {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(25) {
        if SHOWN.lock().unwrap().iter().any(|n| n == name) == want {
            log(format!("RESULT ok: what is SHOWN follows, {name} listed={want} after {:?}", t.elapsed()));
            std::thread::sleep(Duration::from_secs(5));
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    log(format!("RESULT STALE: {name} listed={want} never shown within 25 s; a fresh reading says {}", names().iter().any(|n| n == name)));
}
fn ps(s: &str) {
    let o = Command::new("powershell").args(["-NoProfile", "-Command", s]).output().unwrap();
    log(format!("ps: {s} -> {} {} {}", o.status, String::from_utf8_lossy(&o.stdout).trim(), String::from_utf8_lossy(&o.stderr).trim()));
}
fn main() {
    START.set(Instant::now()).unwrap();
    std::thread::spawn(|| unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let hi = GetModuleHandleW(None).unwrap();
        CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), SeqCst);
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: w!("Observe39"), ..Default::default() };
        RegisterClassW(&wc);
        let h = CreateWindowExW(Default::default(), w!("Observe39"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None).unwrap();
        HWIN.store(h.0 as isize, SeqCst);
        apps::watch(h.0 as isize, NEWS);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    });
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    *SHOWN.lock().unwrap() = names();
    // The stand-in for `Tick::Apps`: read once it has been quiet for a while.
    std::thread::spawn(|| unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        loop {
            std::thread::sleep(Duration::from_millis(50));
            let due = LAST.lock().unwrap().is_some_and(|t| t.elapsed() >= QUIET);
            if due {
                *LAST.lock().unwrap() = None;
                let t = Instant::now();
                let v = names();
                READS.fetch_add(1, SeqCst);
                log(format!("   read {} apps in {:?}", v.len(), t.elapsed()));
                *SHOWN.lock().unwrap() = v;
            }
        }
    });
    std::thread::sleep(Duration::from_secs(2));
    ps("(Get-CimInstance Win32_OperatingSystem).Caption + ' ' + [Environment]::OSVersion.Version; Get-Process explorer | Select-Object Name,Id,SessionId | Out-String");
    let count = || (NOTICES.load(SeqCst), READS.load(SeqCst));
    let quiet = |what: &str, secs: u64, f: &dyn Fn()| {
        let was = count();
        f();
        std::thread::sleep(Duration::from_secs(secs));
        let now = count();
        log(format!("QUIET {what}: {} notices, {} readings", now.0 - was.0, now.1 - was.1));
    };
    quiet("doing nothing for 60 s", 60, &|| {});
    quiet("reading 30 times and loading 100 icons, then 20 s", 20, &|| {
        for _ in 0..30 {
            names();
        }
        for a in apps::installed().iter().take(100) {
            apps::icon(&a.id, 64);
        }
    });
    let user = PathBuf::from(std::env::var("APPDATA").unwrap()).join(r"Microsoft\Windows\Start Menu\Programs");
    let all = PathBuf::from(std::env::var("ProgramData").unwrap()).join(r"Microsoft\Windows\Start Menu\Programs");
    let exe = std::env::current_exe().unwrap().to_string_lossy().into_owned();
    for (what, dir) in [("user", &user), ("everybody", &all)] {
        let name = format!("Ztest {what}");
        log(format!("=== shortcut for {what}: create"));
        let at = dir.join(format!("{name}.lnk"));
        apps::write_link(&at, &exe, "", "").unwrap();
        until(&name, true);
        log(format!("=== shortcut for {what}: delete"));
        std::fs::remove_file(&at).unwrap();
        until(&name, false);
    }
    let dir = user.join("Ztest folder");
    log("=== shortcut in a folder of its own: create".into());
    std::fs::create_dir_all(&dir).unwrap();
    apps::write_link(&dir.join("Ztest deep.lnk"), &exe, "", "").unwrap();
    until("Ztest deep", true);
    log("=== whole folder deleted".into());
    std::fs::remove_dir_all(&dir).unwrap();
    until("Ztest deep", false);
    log("=== package: register".into());
    ps(&format!("Add-AppxPackage -Register '{}'", std::env::var("ZPKG").unwrap()));
    until("Ztest package", true);
    log("=== package: remove".into());
    ps("Get-AppxPackage Ztest.Package | Remove-AppxPackage");
    until("Ztest package", false);
    log("=== burst: 60 shortcuts come and go over 6 s".into());
    quiet("burst", 12, &|| {
        for i in 0..60 {
            let at = user.join(format!("Ztest burst {i}.lnk"));
            apps::write_link(&at, &exe, "", "").unwrap();
            std::thread::sleep(Duration::from_millis(100));
            std::fs::remove_file(&at).unwrap();
        }
    });
    log("=== explorer restarted".into());
    ps("Stop-Process -Name explorer -Force; Start-Sleep 5; if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer }; Start-Sleep 8; Get-Process explorer | Out-String");
    let at = user.join("Ztest after.lnk");
    apps::write_link(&at, &exe, "", "").unwrap();
    until("Ztest after", true);
    std::fs::remove_file(&at).unwrap();
    until("Ztest after", false);
    quiet("at the end, for 40 s", 40, &|| {});
    log("done".into());
}
