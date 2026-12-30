//! 开机自启动：
//! - 普通模式：`HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Mousetroke`
//! - 管理员模式：计划任务 `Mousetroke`（`/SC ONLOGON /RL HIGHEST`，无 UAC 弹窗）

use std::os::windows::process::CommandExt;
use std::process::Command;

use windows::core::PCWSTR;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SAM_FLAGS, REG_VALUE_TYPE, REG_SZ,
};

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE_NAME: &str = "Mousetroke";
const TASK_NAME: &str = "Mousetroke";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn open_run_key(access: REG_SAM_FLAGS) -> Result<HKEY, String> {
    let mut wide: Vec<u16> = RUN_KEY.encode_utf16().chain([0]).collect();
    let mut hkey = HKEY::default();
    let err = unsafe {
        RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(wide.as_mut_ptr()), Some(0), access, &mut hkey)
    };
    if err.0 != 0 {
        return Err(mousetroke_core::i18n::tf(
            mousetroke_core::i18n::keys::ERROR_AUTOSTART_OPEN,
            &[("err", &err.0.to_string())],
        ));
    }
    Ok(hkey)
}

fn exe_path() -> Result<String, String> {
    std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .map_err(|e| e.to_string())
}

fn run_schtasks(args: &[&str]) -> Result<(), String> {
    let out = Command::new("schtasks.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Err(if !stderr.is_empty() { stderr } else { stdout })
}

fn is_run_key_enabled() -> bool {
    let Ok(hkey) = open_run_key(KEY_READ) else {
        return false;
    };
    let mut name: Vec<u16> = VALUE_NAME.encode_utf16().chain([0]).collect();
    let mut ty = REG_VALUE_TYPE(0);
    let mut cb = 0u32;
    let err = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(name.as_mut_ptr()),
            None,
            Some(&mut ty),
            None,
            Some(&mut cb),
        )
    };
    let _ = unsafe { RegCloseKey(hkey) };
    err.0 == 0 && cb > 0
}

static ADMIN_CACHE: std::sync::Mutex<Option<(std::time::Instant, bool)>> = std::sync::Mutex::new(None);
const ADMIN_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(5);

fn query_admin_task_uncached() -> bool {
    run_schtasks(&["/Query", "/TN", TASK_NAME]).is_ok()
}

fn update_admin_cache(val: bool) {
    if let Ok(mut slot) = ADMIN_CACHE.lock() {
        *slot = Some((std::time::Instant::now(), val));
    }
}

pub fn is_admin_enabled() -> bool {
    if let Ok(slot) = ADMIN_CACHE.lock() {
        if let Some((at, val)) = *slot {
            if at.elapsed() < ADMIN_CACHE_TTL {
                return val;
            }
        }
    }
    let val = query_admin_task_uncached();
    update_admin_cache(val);
    val
}

pub fn is_enabled() -> bool {
    is_run_key_enabled() || is_admin_enabled()
}

fn set_run_key(enabled: bool, exe: &str) -> Result<bool, String> {
    let hkey = open_run_key(KEY_WRITE)?;
    let mut name: Vec<u16> = VALUE_NAME.encode_utf16().chain([0]).collect();
    let result = if enabled {
        let path = format!("\"{exe}\" run");
        let data: Vec<u8> = path
            .encode_utf16()
            .chain([0])
            .flat_map(|c| c.to_le_bytes())
            .collect();
        let err = unsafe {
            RegSetValueExW(hkey, PCWSTR(name.as_mut_ptr()), None, REG_SZ, Some(&data))
        };
        if err.0 != 0 {
            Err(mousetroke_core::i18n::tf(
                mousetroke_core::i18n::keys::ERROR_AUTOSTART_WRITE,
                &[("err", &err.0.to_string())],
            ))
        } else {
            Ok(true)
        }
    } else {
        let err = unsafe { RegDeleteValueW(hkey, PCWSTR(name.as_mut_ptr())) };
        if err.0 != 0 && err.0 != 2 {
            Err(mousetroke_core::i18n::tf(
                mousetroke_core::i18n::keys::ERROR_AUTOSTART_DELETE,
                &[("err", &err.0.to_string())],
            ))
        } else {
            Ok(false)
        }
    };
    let _ = unsafe { RegCloseKey(hkey) };
    result
}

fn delete_admin_task() -> Result<(), String> {
    if !query_admin_task_uncached() {
        update_admin_cache(false);
        return Ok(());
    }
    if run_schtasks(&["/Delete", "/TN", TASK_NAME, "/F"]).is_ok() {
        update_admin_cache(false);
        return Ok(());
    }
    crate::input::shell_execute("runas", "schtasks.exe", &format!("/Delete /TN {TASK_NAME} /F"));
    for _ in 0..60 {
        std::thread::sleep(std::time::Duration::from_millis(200));
        if !query_admin_task_uncached() {
            update_admin_cache(false);
            return Ok(());
        }
    }
    Err("无法删除管理员自启动计划任务（可能已取消 UAC）".into()) // i18n:allow Windows admin autostart error
}

fn create_admin_task(exe: &str) -> Result<(), String> {
    let tr = format!("\"{exe}\" run");
    if run_schtasks(&[
        "/Create", "/TN", TASK_NAME, "/SC", "ONLOGON", "/RL", "HIGHEST", "/F", "/TR", &tr,
    ])
    .is_ok()
    {
        update_admin_cache(true);
        return Ok(());
    }
    let args = format!(
        "/Create /TN {TASK_NAME} /SC ONLOGON /RL HIGHEST /F /TR \"\\\"{exe}\\\" run\""
    );
    crate::input::shell_execute("runas", "schtasks.exe", &args);
    for _ in 0..60 {
        std::thread::sleep(std::time::Duration::from_millis(200));
        if query_admin_task_uncached() {
            update_admin_cache(true);
            return Ok(());
        }
    }
    Err("无法创建管理员自启动计划任务（可能已取消 UAC）".into()) // i18n:allow Windows admin autostart error
}

/// 以当前进程 exe 设置自启动（保持现有管理员模式）。
pub fn set(enabled: bool) -> Result<bool, String> {
    set_with_admin(enabled, is_admin_enabled(), &exe_path()?)
}

/// 以指定 exe 设置普通自启动（兼容原签名）。
pub fn set_for(enabled: bool, exe: &str) -> Result<bool, String> {
    set_with_admin(enabled, false, exe)
}

/// 设置开机自启动及是否以管理员权限（计划任务 `/RL HIGHEST`）启动。
pub fn set_with_admin(enabled: bool, admin: bool, exe: &str) -> Result<bool, String> {
    if !enabled {
        let _ = set_run_key(false, exe);
        delete_admin_task()?;
        return Ok(false);
    }
    if admin {
        create_admin_task(exe)?;
        let _ = set_run_key(false, exe);
        Ok(true)
    } else {
        delete_admin_task()?;
        set_run_key(true, exe)
    }
}
