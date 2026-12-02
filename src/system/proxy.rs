use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub struct SystemProxyStatus {
    pub enabled: bool,
    pub server: String,
    pub bypass: String,
}

/// Snapshot of Windows system proxy registry values captured before takeover,
/// used to faithfully restore the previous configuration when cancelling takeover.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemProxyBackup {
    pub enabled: bool,
    pub server: Option<String>,
    pub bypass: Option<String>,
}

impl SystemProxyBackup {
    /// Human-readable summary of the backed-up system proxy state.
    pub fn describe(&self) -> String {
        if self.enabled {
            match self.server.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                Some(server) => server.to_string(),
                None => "已启用代理".to_string(),
            }
        } else {
            "未启用代理".to_string()
        }
    }
}

/// Result of cancelling system proxy takeover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisableProxyOutcome {
    /// Restored the saved pre-takeover system proxy snapshot.
    Restored(SystemProxyBackup),
    /// No pre-takeover backup existed; simply disabled system proxy.
    DisabledWithoutBackup,
}

/// Enable system proxy takeover, capturing the existing system proxy configuration
/// into `backup` when transitioning from unmanaged to managed.
pub fn enable_takeover_with<FCapture, FApply>(
    managed: &mut bool,
    backup: &mut Option<SystemProxyBackup>,
    server: &str,
    bypass: &str,
    capture: FCapture,
    apply: FApply,
) -> Result<()>
where
    FCapture: FnOnce() -> Result<SystemProxyBackup>,
    FApply: FnOnce(&str, &str) -> Result<()>,
{
    let captured = if !*managed {
        Some(capture()?)
    } else {
        None
    };

    apply(server, bypass)?;

    if let Some(snapshot) = captured {
        *backup = Some(snapshot);
    }
    *managed = true;
    Ok(())
}

/// Cancel system proxy takeover, restoring the saved pre-takeover configuration
/// if present, or disabling the system proxy otherwise.
pub fn disable_takeover_with<FRestore, FDisable>(
    managed: &mut bool,
    backup: &mut Option<SystemProxyBackup>,
    restore: FRestore,
    disable: FDisable,
) -> Result<DisableProxyOutcome>
where
    FRestore: FnOnce(&SystemProxyBackup) -> Result<()>,
    FDisable: FnOnce() -> Result<()>,
{
    if let Some(saved) = backup.as_ref() {
        restore(saved)?;
        let restored = backup.take().unwrap();
        *managed = false;
        Ok(DisableProxyOutcome::Restored(restored))
    } else {
        disable()?;
        *managed = false;
        Ok(DisableProxyOutcome::DisabledWithoutBackup)
    }
}

/// Three explicit takeover states for Windows System Proxy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemProxyTakeoverState {
    /// 未接管：应用未设置为接管系统代理
    Unmanaged,
    /// 接管并且生效：应用已接管，系统注册表已指向本机 Mihomo 代理端口且服务运行中
    ManagedEffective,
    /// 设置为接管但未生效：应用设置为接管，但系统代理未启用/被外部修改，或 Mihomo 服务未运行
    ManagedIneffective,
}

impl SystemProxyTakeoverState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unmanaged => "未接管",
            Self::ManagedEffective => "接管并且生效",
            Self::ManagedIneffective => "设置为接管但未生效",
        }
    }
}

/// Check whether Windows `ProxyServer` string points to `expected` (e.g. `127.0.0.1:7890`).
pub fn server_matches_expected(actual: &str, expected: &str) -> bool {
    let actual_norm = actual.trim().to_ascii_lowercase();
    let expected_norm = expected.trim().to_ascii_lowercase();
    if actual_norm.is_empty() || expected_norm.is_empty() {
        return false;
    }
    if actual_norm == expected_norm
        || actual_norm == format!("http://{expected_norm}")
        || actual_norm == format!("https://{expected_norm}")
    {
        return true;
    }
    // Handle per-protocol format such as "http=127.0.0.1:7890;https=127.0.0.1:7890"
    let mut saw_http = false;
    for part in actual_norm.split(';') {
        let p = part.trim();
        if let Some(val) = p.strip_prefix("http=") {
            if val == expected_norm {
                saw_http = true;
            } else {
                return false;
            }
        } else if let Some(val) = p.strip_prefix("https=") {
            if val != expected_norm {
                return false;
            }
        }
    }
    saw_http
}

/// Resolve the 3-state system proxy takeover status along with an optional diagnostic reason.
pub fn resolve_takeover_state(
    managed: bool,
    sys_proxy: &SystemProxyStatus,
    mixed_port: u16,
    service_running: bool,
) -> (SystemProxyTakeoverState, Option<&'static str>) {
    if !managed {
        return (SystemProxyTakeoverState::Unmanaged, None);
    }
    let expected = format!("127.0.0.1:{mixed_port}");
    if !sys_proxy.enabled {
        return (
            SystemProxyTakeoverState::ManagedIneffective,
            Some("Windows 系统代理当前已被关闭"),
        );
    }
    if !server_matches_expected(&sys_proxy.server, &expected) {
        return (
            SystemProxyTakeoverState::ManagedIneffective,
            Some("系统代理地址已被外部修改"),
        );
    }
    if !service_running {
        return (
            SystemProxyTakeoverState::ManagedIneffective,
            Some("Mihomo 服务未运行"),
        );
    }
    (SystemProxyTakeoverState::ManagedEffective, None)
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::io;
    use windows_sys::Win32::Networking::WinInet::{
        INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED, InternetSetOptionW,
    };
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};

    const INTERNET_SETTINGS_PATH: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";

    fn read_optional_string(key: &RegKey, name: &str) -> Result<Option<String>> {
        match key.get_value::<String, _>(name) {
            Ok(val) => Ok(Some(val)),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(err).with_context(|| format!("读取注册表项 {name} 失败")),
        }
    }

    fn write_optional_string(key: &RegKey, name: &str, value: Option<&str>) -> Result<()> {
        match value {
            Some(v) => key
                .set_value(name, &v)
                .with_context(|| format!("恢复注册表项 {name} 失败")),
            None => match key.delete_value(name) {
                Ok(()) => Ok(()),
                Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(err) => Err(err).with_context(|| format!("清除注册表项 {name} 失败")),
            },
        }
    }

    fn notify_internet_settings_changed() {
        // Notify Windows & browsers immediately so changes take effect without restart
        unsafe {
            InternetSetOptionW(
                std::ptr::null_mut(),
                INTERNET_OPTION_SETTINGS_CHANGED,
                std::ptr::null_mut(),
                0,
            );
            InternetSetOptionW(
                std::ptr::null_mut(),
                INTERNET_OPTION_REFRESH,
                std::ptr::null_mut(),
                0,
            );
        }
    }

    pub fn get_system_proxy() -> Result<SystemProxyStatus> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu
            .open_subkey_with_flags(INTERNET_SETTINGS_PATH, KEY_READ)
            .context("打开 Windows Internet Settings 注册表失败")?;

        let enabled: u32 = key.get_value("ProxyEnable").unwrap_or(0);
        let server: String = key.get_value("ProxyServer").unwrap_or_default();
        let bypass: String = key.get_value("ProxyOverride").unwrap_or_default();

        Ok(SystemProxyStatus {
            enabled: enabled != 0,
            server,
            bypass,
        })
    }

    pub fn capture_system_proxy_backup() -> Result<SystemProxyBackup> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu
            .open_subkey_with_flags(INTERNET_SETTINGS_PATH, KEY_READ)
            .context("打开 Windows Internet Settings 注册表失败")?;

        let enabled: u32 = match key.get_value("ProxyEnable") {
            Ok(v) => v,
            Err(err) if err.kind() == io::ErrorKind::NotFound => 0,
            Err(err) => return Err(err).context("读取注册表项 ProxyEnable 失败"),
        };
        let server = read_optional_string(&key, "ProxyServer")?;
        let bypass = read_optional_string(&key, "ProxyOverride")?;

        Ok(SystemProxyBackup {
            enabled: enabled != 0,
            server,
            bypass,
        })
    }

    pub fn restore_system_proxy(backup: &SystemProxyBackup) -> Result<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu
            .open_subkey_with_flags(INTERNET_SETTINGS_PATH, KEY_WRITE)
            .context("打开 Windows Internet Settings 注册表写入权限失败")?;

        let flag: u32 = if backup.enabled { 1 } else { 0 };
        key.set_value("ProxyEnable", &flag)
            .context("恢复 ProxyEnable 失败")?;
        write_optional_string(&key, "ProxyServer", backup.server.as_deref())?;
        write_optional_string(&key, "ProxyOverride", backup.bypass.as_deref())?;

        notify_internet_settings_changed();
        Ok(())
    }

    pub fn set_system_proxy(enable: bool, server: &str, bypass: &str) -> Result<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu
            .open_subkey_with_flags(INTERNET_SETTINGS_PATH, KEY_WRITE)
            .context("打开 Windows Internet Settings 注册表写入权限失败")?;

        let flag: u32 = if enable { 1 } else { 0 };
        key.set_value("ProxyEnable", &flag)
            .context("设置 ProxyEnable 失败")?;

        if enable {
            if !server.trim().is_empty() {
                key.set_value("ProxyServer", &server.trim())
                    .context("设置 ProxyServer 失败")?;
            }
            if !bypass.trim().is_empty() {
                key.set_value("ProxyOverride", &bypass.trim())
                    .context("设置 ProxyOverride 失败")?;
            }
        }

        notify_internet_settings_changed();
        Ok(())
    }
}

#[cfg(not(windows))]
mod win {
    use super::*;
    pub fn get_system_proxy() -> Result<SystemProxyStatus> {
        Ok(SystemProxyStatus::default())
    }
    pub fn capture_system_proxy_backup() -> Result<SystemProxyBackup> {
        anyhow::bail!("系统代理设置仅支持 Windows")
    }
    pub fn restore_system_proxy(_backup: &SystemProxyBackup) -> Result<()> {
        anyhow::bail!("系统代理设置仅支持 Windows")
    }
    pub fn set_system_proxy(_enable: bool, _server: &str, _bypass: &str) -> Result<()> {
        anyhow::bail!("系统代理设置仅支持 Windows")
    }
}

pub use win::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_three_system_proxy_states() {
        let ok_reg = SystemProxyStatus {
            enabled: true,
            server: "127.0.0.1:7890".into(),
            bypass: String::new(),
        };
        let off_reg = SystemProxyStatus {
            enabled: false,
            server: "127.0.0.1:7890".into(),
            bypass: String::new(),
        };
        let other_reg = SystemProxyStatus {
            enabled: true,
            server: "127.0.0.1:10809".into(),
            bypass: String::new(),
        };

        assert_eq!(
            resolve_takeover_state(false, &off_reg, 7890, true).0,
            SystemProxyTakeoverState::Unmanaged
        );
        assert_eq!(
            resolve_takeover_state(true, &ok_reg, 7890, true).0,
            SystemProxyTakeoverState::ManagedEffective
        );
        assert_eq!(
            resolve_takeover_state(true, &off_reg, 7890, true).0,
            SystemProxyTakeoverState::ManagedIneffective
        );
        assert_eq!(
            resolve_takeover_state(true, &other_reg, 7890, true).0,
            SystemProxyTakeoverState::ManagedIneffective
        );
        assert_eq!(
            resolve_takeover_state(true, &ok_reg, 7890, false).0,
            SystemProxyTakeoverState::ManagedIneffective
        );
    }

    #[test]
    fn takeover_captures_preserves_on_reapply_and_restores_on_disable() {
        use std::cell::RefCell;

        let original = SystemProxyBackup {
            enabled: true,
            server: Some("127.0.0.1:7788".into()),
            bypass: Some("localhost;127.*;<local>".into()),
        };
        let reg = RefCell::new(original.clone());

        let mut managed = false;
        let mut backup = None;

        // 1. Enable takeover -> captures original and overwrites registry
        enable_takeover_with(
            &mut managed,
            &mut backup,
            "127.0.0.1:7890",
            "localhost;127.*;192.168.*;<local>",
            || Ok(reg.borrow().clone()),
            |server, bypass| {
                *reg.borrow_mut() = SystemProxyBackup {
                    enabled: true,
                    server: Some(server.to_string()),
                    bypass: Some(bypass.to_string()),
                };
                Ok(())
            },
        )
        .unwrap();

        assert!(managed);
        assert_eq!(backup.as_ref(), Some(&original));
        assert_eq!(reg.borrow().server.as_deref(), Some("127.0.0.1:7890"));

        // 2. Simulate external modification, then reapply -> MUST NOT overwrite original backup
        reg.borrow_mut().server = Some("127.0.0.1:10809".into());
        enable_takeover_with(
            &mut managed,
            &mut backup,
            "127.0.0.1:7890",
            "localhost;127.*;192.168.*;<local>",
            || panic!("capture must not be called when already managed"),
            |server, bypass| {
                *reg.borrow_mut() = SystemProxyBackup {
                    enabled: true,
                    server: Some(server.to_string()),
                    bypass: Some(bypass.to_string()),
                };
                Ok(())
            },
        )
        .unwrap();

        assert!(managed);
        assert_eq!(backup.as_ref(), Some(&original));
        assert_eq!(reg.borrow().server.as_deref(), Some("127.0.0.1:7890"));

        // 3. Cancel takeover -> restores exact original snapshot and clears backup
        let outcome = disable_takeover_with(
            &mut managed,
            &mut backup,
            |saved| {
                *reg.borrow_mut() = saved.clone();
                Ok(())
            },
            || panic!("disable fallback must not be called when backup exists"),
        )
        .unwrap();

        assert!(!managed);
        assert_eq!(backup, None);
        assert_eq!(outcome, DisableProxyOutcome::Restored(original.clone()));
        assert_eq!(*reg.borrow(), original);
    }

    #[test]
    fn disable_without_backup_falls_back_to_disabling_proxy() {
        let mut managed = true;
        let mut backup = None;
        let mut disabled_called = false;

        let outcome = disable_takeover_with(
            &mut managed,
            &mut backup,
            |_| panic!("restore must not be called without backup"),
            || {
                disabled_called = true;
                Ok(())
            },
        )
        .unwrap();

        assert!(disabled_called);
        assert!(!managed);
        assert_eq!(backup, None);
        assert_eq!(outcome, DisableProxyOutcome::DisabledWithoutBackup);
    }

    #[test]
    fn failed_restore_keeps_backup_and_managed_state() {
        let original = SystemProxyBackup {
            enabled: true,
            server: Some("127.0.0.1:7788".into()),
            bypass: None,
        };
        let mut managed = true;
        let mut backup = Some(original.clone());

        let err = disable_takeover_with(
            &mut managed,
            &mut backup,
            |_| anyhow::bail!("registry locked"),
            || Ok(()),
        )
        .unwrap_err();

        assert!(err.to_string().contains("registry locked"));
        assert!(managed);
        assert_eq!(backup, Some(original));
    }

    #[test]
    fn failed_apply_does_not_persist_backup_or_managed() {
        let original = SystemProxyBackup {
            enabled: false,
            server: None,
            bypass: None,
        };
        let mut managed = false;
        let mut backup = None;

        let err = enable_takeover_with(
            &mut managed,
            &mut backup,
            "127.0.0.1:7890",
            "localhost",
            || Ok(original.clone()),
            |_, _| anyhow::bail!("access denied"),
        )
        .unwrap_err();

        assert!(err.to_string().contains("access denied"));
        assert!(!managed);
        assert_eq!(backup, None);
    }
}
