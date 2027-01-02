use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GpuPreference {
    #[default]
    Auto,
    Discrete,
    Integrated,
}

impl GpuPreference {
    pub fn is_auto(&self) -> bool {
        matches!(self, Self::Auto)
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Discrete => "discrete",
            Self::Integrated => "integrated",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => Some(Self::Auto),
            "discrete" | "high" => Some(Self::Discrete),
            "integrated" | "low" => Some(Self::Integrated),
            _ => None,
        }
    }

    /// Official Windows Graphics Settings (`HKCU\Software\Microsoft\DirectX\UserGpuPreferences`)
    /// value data for an executable path.
    pub fn windows_reg_value(&self) -> &'static str {
        match self {
            Self::Auto => "GpuPreference=0;",
            Self::Integrated => "GpuPreference=1;",
            Self::Discrete => "GpuPreference=2;",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedGpus {
    #[serde(default)]
    pub discrete: Option<String>,
    #[serde(default)]
    pub integrated: Option<String>,
    #[serde(default)]
    pub all: Vec<String>,
}

/// Classifies a display adapter as discrete or integrated, returning `None` for
/// software/virtual/remote adapters.
pub fn classify_gpu(name: &str, device_id: &str) -> Option<GpuPreference> {
    let n = name.trim();
    if n.is_empty() {
        return None;
    }
    let low = n.to_ascii_lowercase();
    let id = device_id.to_ascii_lowercase();

    for skip in [
        "microsoft basic display",
        "microsoft remote display",
        "parsec",
        "virtual display",
        "mirror driver",
        "meta virtual",
        "citrix",
        "vmware",
        "virtualbox",
        "idd sample",
    ] {
        if low.contains(skip) {
            return None;
        }
    }

    if low.contains("nvidia") || id.contains("ven_10de") {
        return Some(GpuPreference::Discrete);
    }

    if low.contains("intel") || id.contains("ven_8086") {
        if low.contains("arc")
            && (low.contains(" a3")
                || low.contains(" a5")
                || low.contains(" a7")
                || low.contains(" b5")
                || low.contains(" pro a"))
        {
            return Some(GpuPreference::Discrete);
        }
        return Some(GpuPreference::Integrated);
    }

    if low.contains("amd") || low.contains("radeon") || id.contains("ven_1002") {
        if low.contains(" rx ")
            || low.contains(" r9 ")
            || low.contains(" r7 ")
            || low.contains(" xt")
            || low.contains("pro w")
            || low.contains("firepro")
        {
            return Some(GpuPreference::Discrete);
        }
        if low.contains("vega")
            || low.contains("780m")
            || low.contains("680m")
            || low.contains("610m")
            || low.contains("radeon(tm) graphics")
            || low.contains("radeon graphics")
        {
            return Some(GpuPreference::Integrated);
        }
        return Some(GpuPreference::Discrete);
    }

    Some(GpuPreference::Discrete)
}

pub fn summarize_gpus(raw: &[(String, String)]) -> DetectedGpus {
    let mut out = DetectedGpus::default();
    for (name, id) in raw {
        let trimmed = name.trim();
        let Some(kind) = classify_gpu(trimmed, id) else {
            continue;
        };
        if !out.all.iter().any(|x| x.eq_ignore_ascii_case(trimmed)) {
            out.all.push(trimmed.to_string());
        }
        match kind {
            GpuPreference::Discrete if out.discrete.is_none() => {
                out.discrete = Some(trimmed.to_string());
            }
            GpuPreference::Integrated if out.integrated.is_none() => {
                out.integrated = Some(trimmed.to_string());
            }
            _ => {}
        }
    }
    out
}

/// Normalizes an executable path for `HKCU\Software\Microsoft\DirectX\UserGpuPreferences`
/// (strips extended-length `\\?\` prefix and uses Windows backslashes).
pub fn normalize_windows_exe_path(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('/', "\\");
    if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        raw
    }
}

#[cfg(windows)]
pub fn detect() -> DetectedGpus {
    use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;
    let base = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let mut raw = Vec::new();
    for i in 0..16u32 {
        let sub = format!(r"{base}\{i:04}");
        let Some(desc) = crate::platform::windows::log_text(HKEY_LOCAL_MACHINE, &sub, "DriverDesc")
        else {
            continue;
        };
        let dev_id =
            crate::platform::windows::log_text(HKEY_LOCAL_MACHINE, &sub, "MatchingDeviceId")
                .unwrap_or_default();
        raw.push((desc, dev_id));
    }
    summarize_gpus(&raw)
}

#[cfg(not(windows))]
pub fn detect() -> DetectedGpus {
    DetectedGpus::default()
}

/// Applies the profile's Windows Graphics Settings preference for the game's executable
/// (`jre64\bin\java.exe`). Returns `Ok(true)` if the registry value was written, `Ok(false)`
/// if no change was needed (e.g. `Auto` with no existing override).
#[cfg(windows)]
pub fn apply_for_exe(exe: &Path, pref: GpuPreference) -> Result<bool, String> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
        RegCreateKeyExW, RegSetValueExW,
    };

    const SUBKEY: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";
    let canonical = std::fs::canonicalize(exe).unwrap_or_else(|_| exe.to_path_buf());
    let exe_str = normalize_windows_exe_path(&canonical);
    if exe_str.is_empty() {
        return Ok(false);
    }

    let existing = crate::platform::windows::log_text(HKEY_CURRENT_USER, SUBKEY, &exe_str);
    if pref.is_auto() && existing.is_none() {
        return Ok(false);
    }

    let value_data = pref.windows_reg_value();
    if existing.as_deref() == Some(value_data) {
        return Ok(false);
    }

    let subkey_w: Vec<u16> = SUBKEY.encode_utf16().chain(std::iter::once(0)).collect();
    let name_w: Vec<u16> = exe_str.encode_utf16().chain(std::iter::once(0)).collect();
    let data_w: Vec<u16> = value_data
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    let mut hkey: HKEY = std::ptr::null_mut();
    // SAFETY: NUL-terminated UTF-16 key name; valid pointer to receive handle.
    let rc = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey_w.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut hkey,
            std::ptr::null_mut(),
        )
    };
    if rc != ERROR_SUCCESS {
        return Err(format!("RegCreateKeyExW failed ({rc})"));
    }

    // SAFETY: hkey is open; name_w and data_w are NUL-terminated UTF-16 slices.
    let set_rc = unsafe {
        RegSetValueExW(
            hkey,
            name_w.as_ptr(),
            0,
            REG_SZ,
            data_w.as_ptr().cast(),
            (data_w.len() * 2) as u32,
        )
    };
    // SAFETY: closing opened registry handle.
    unsafe {
        RegCloseKey(hkey);
    }
    if set_rc != ERROR_SUCCESS {
        return Err(format!("RegSetValueExW failed ({set_rc})"));
    }
    Ok(true)
}

#[cfg(not(windows))]
pub fn apply_for_exe(_exe: &Path, _pref: GpuPreference) -> Result<bool, String> {
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_nvidia_intel_amd_and_skips_virtual_adapters() {
        assert_eq!(
            classify_gpu("NVIDIA GeForce RTX 2060", r"pci\ven_10de&dev_1f15"),
            Some(GpuPreference::Discrete)
        );
        assert_eq!(
            classify_gpu("Intel(R) UHD Graphics", r"PCI\VEN_8086&DEV_9BC4"),
            Some(GpuPreference::Integrated)
        );
        assert_eq!(
            classify_gpu("Intel(R) Arc(TM) A770 Graphics", r"PCI\VEN_8086&DEV_56A0"),
            Some(GpuPreference::Discrete)
        );
        assert_eq!(
            classify_gpu("AMD Radeon RX 6700 XT", r"PCI\VEN_1002&DEV_73DF"),
            Some(GpuPreference::Discrete)
        );
        assert_eq!(
            classify_gpu("AMD Radeon(TM) Graphics", r"PCI\VEN_1002&DEV_1638"),
            Some(GpuPreference::Integrated)
        );
        assert_eq!(classify_gpu("Microsoft Basic Display Adapter", ""), None);
        assert_eq!(classify_gpu("Parsec Virtual Display Adapter", ""), None);
    }

    #[test]
    fn summarize_gpus_picks_discrete_and_integrated_without_duplicates() {
        let raw = vec![
            (
                "NVIDIA GeForce RTX 2060".to_string(),
                r"pci\ven_10de&dev_1f15".to_string(),
            ),
            (
                "Intel(R) UHD Graphics".to_string(),
                r"PCI\VEN_8086&DEV_9BC4".to_string(),
            ),
            ("Microsoft Basic Display Adapter".to_string(), String::new()),
            (
                "NVIDIA GeForce RTX 2060".to_string(),
                r"pci\ven_10de&dev_1f15".to_string(),
            ),
        ];
        let s = summarize_gpus(&raw);
        assert_eq!(s.discrete.as_deref(), Some("NVIDIA GeForce RTX 2060"));
        assert_eq!(s.integrated.as_deref(), Some("Intel(R) UHD Graphics"));
        assert_eq!(s.all.len(), 2);
    }

    #[test]
    fn gpu_preference_round_trip_and_windows_registry_values() {
        for pref in [
            GpuPreference::Auto,
            GpuPreference::Discrete,
            GpuPreference::Integrated,
        ] {
            assert_eq!(GpuPreference::parse(pref.as_str()), Some(pref));
        }
        assert_eq!(GpuPreference::Auto.windows_reg_value(), "GpuPreference=0;");
        assert_eq!(
            GpuPreference::Integrated.windows_reg_value(),
            "GpuPreference=1;"
        );
        assert_eq!(
            GpuPreference::Discrete.windows_reg_value(),
            "GpuPreference=2;"
        );
    }

    #[test]
    fn normalizes_windows_exe_paths_stripping_verbatim_prefix() {
        assert_eq!(
            normalize_windows_exe_path(Path::new(r"\\?\C:\Steam\jre64\bin\java.exe")),
            r"C:\Steam\jre64\bin\java.exe"
        );
        assert_eq!(
            normalize_windows_exe_path(Path::new(r"\\?\UNC\server\share\java.exe")),
            r"\\server\share\java.exe"
        );
        assert_eq!(
            normalize_windows_exe_path(Path::new("D:/Steam/jre64/bin/java.exe")),
            r"D:\Steam\jre64\bin\java.exe"
        );
    }
}
