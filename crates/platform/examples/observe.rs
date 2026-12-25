//! THROWAWAY experiment: which notices does Windows send when an app comes or goes, and does the list follow?
use smooth_platform::apps;
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

static START: OnceLock<Instant> = OnceLock::new();
fn log(s: String) {
    println!("[{:7.2}] {s}", START.get().unwrap().elapsed().as_secs_f32());
}
const REGS: [(&str, &[GUID], bool, i32); 4] = [
    ("AppsFolder/shell", &[FOLDERID_AppsFolder], false, 2),
    ("AppsFolder/both-recursive", &[FOLDERID_AppsFolder], true, 0x8000 | 3),
    ("Programs/both", &[FOLDERID_Programs, FOLDERID_CommonPrograms], true, 0x8000 | 0x1000 | 3),
    ("Programs/shell-only", &[FOLDERID_Programs, FOLDERID_CommonPrograms], true, 0x8000 | 2),
];
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if (WM_APP..WM_APP + 4).contains(&m) {
            let n = (m - WM_APP) as usize;
            if REGS[n].3 & 0x8000 != 0 {
                let (mut p, mut e) = (std::ptr::null_mut(), 0i32);
                let lock = SHChangeNotification_Lock(HANDLE(w.0 as _), l.0 as u32, Some(&mut p), Some(&mut e));
                let mut names = vec![];
                if !lock.is_invalid() {
                    for i in 0..2 {
                        let one = *p.add(i);
                        if !one.is_null() {
                            names.push(SHGetNameFromIDList(one, SIGDN_DESKTOPABSOLUTEPARSING).map(smooth_platform::util::take).unwrap_or("?".into()));
                        }
                    }
                    let _ = SHChangeNotification_Unlock(lock);
                }
                log(format!("   NOTICE {} event={e:#x} {names:?}", REGS[n].0));
            } else {
                log(format!("   NOTICE {} event={:#x}", REGS[n].0, l.0));
            }
            return LRESULT(0);
        }
        DefWindowProcW(h, m, w, l)
    }
}
fn has(name: &str) -> bool {
    apps::installed().iter().any(|a| a.name == name)
}
fn until(name: &str, want: bool) {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(20) {
        if has(name) == want {
            log(format!("LIST same process: {name} listed={want} after {:?}", t.elapsed()));
            std::thread::sleep(Duration::from_secs(4));
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    log(format!("LIST same process: {name} listed={want} NEVER within 20 s"));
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
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: w!("Observe39"), ..Default::default() };
        RegisterClassW(&wc);
        let h = CreateWindowExW(Default::default(), w!("Observe39"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None).unwrap();
        for (n, (name, folders, deep, how)) in REGS.iter().enumerate() {
            let v: Vec<_> = folders.iter().map(|f| SHChangeNotifyEntry { pidl: SHGetKnownFolderIDList(f, 0, None).unwrap(), fRecursive: (*deep).into() }).collect();
            let r = SHChangeNotifyRegister(h, SHCNRF_SOURCE(*how), 0x7fff_ffff, WM_APP + n as u32, v.len() as i32, v.as_ptr());
            log(format!("registered {name}: {r}"));
        }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    });
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    std::thread::sleep(Duration::from_secs(2));
    ps("Get-Process explorer,StartMenuExperienceHost,sihost -ErrorAction SilentlyContinue | Select-Object -Property Name,Id,SessionId | Out-String; (Get-Process -Id $PID).SessionId; (Get-ComputerInfo).OsName");
    let t = Instant::now();
    log(format!("{} apps in {:?}", apps::installed().len(), t.elapsed()));
    log("--- idle for 60 s: how chatty is it?".into());
    std::thread::sleep(Duration::from_secs(60));
    let user = PathBuf::from(std::env::var("APPDATA").unwrap()).join(r"Microsoft\Windows\Start Menu\Programs");
    let all = PathBuf::from(std::env::var("ProgramData").unwrap()).join(r"Microsoft\Windows\Start Menu\Programs");
    let exe = std::env::current_exe().unwrap().to_string_lossy().into_owned();
    for (what, dir) in [("user", &user), ("everybody", &all)] {
        let name = format!("Ztest {what}");
        log(format!("=== shortcut for {what}: create"));
        let at = dir.join(format!("{name}.lnk"));
        apps::write_link(&at, &exe, "", "").unwrap();
        until(&name, true);
        log(format!("=== shortcut for {what}: delete (plain file delete, nobody tells the shell)"));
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
    if let Ok(p) = std::env::var("ZPKG") {
        log("=== package: register".into());
        ps(&format!("Add-AppxPackage -Register '{p}'"));
        until("Ztest package", true);
        log("=== package: remove".into());
        ps("Get-AppxPackage Ztest.Package | Remove-AppxPackage");
        until("Ztest package", false);
    }
    log("=== explorer restarted".into());
    ps("Stop-Process -Name explorer -Force; Start-Sleep 5; if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer }; Start-Sleep 8; Get-Process explorer | Out-String");
    let at = user.join("Ztest after.lnk");
    apps::write_link(&at, &exe, "", "").unwrap();
    until("Ztest after", true);
    std::fs::remove_file(&at).unwrap();
    until("Ztest after", false);
    log("done".into());
}
