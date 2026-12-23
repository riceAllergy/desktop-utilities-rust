use std::path::Path;

#[derive(Debug, Clone)]
pub struct BatterySnapshot {
    pub percent: u8,
    pub available: bool,
    pub on_external_power: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct ResourceSnapshot {
    pub cpu_percent: Option<f32>,
    pub memory_percent: Option<f32>,
    pub disk_used_percent: Option<f32>,
    pub disk_free_gb: Option<f64>,
    pub drive: String,
    pub sampled_at: chrono::DateTime<chrono::Local>,
}

#[derive(Default)]
pub struct ResourceSampler {
    previous_cpu: Option<(u64, u64)>,
}

impl ResourceSampler {
    pub fn sample(&mut self, drive: &str) -> ResourceSnapshot {
        #[cfg(target_os = "windows")]
        {
            let cpu_percent = windows::cpu_usage(&mut self.previous_cpu);
            let (memory_percent, disk_used_percent, disk_free_gb) = windows::memory_and_disk(drive);
            return ResourceSnapshot {
                cpu_percent,
                memory_percent,
                disk_used_percent,
                disk_free_gb,
                drive: drive.to_owned(),
                sampled_at: chrono::Local::now(),
            };
        }

        #[cfg(not(target_os = "windows"))]
        {
            let _ = drive;
            ResourceSnapshot {
                cpu_percent: None,
                memory_percent: None,
                disk_used_percent: None,
                disk_free_gb: None,
                drive: "Unavailable".to_owned(),
                sampled_at: chrono::Local::now(),
            }
        }
    }
}

pub fn battery_snapshot() -> Option<BatterySnapshot> {
    #[cfg(target_os = "windows")]
    { return windows::battery_snapshot(); }
    #[cfg(not(target_os = "windows"))]
    { None }
}

pub fn foreground_executable() -> Option<String> {
    #[cfg(target_os = "windows")]
    { return windows::foreground_executable(); }
    #[cfg(not(target_os = "windows"))]
    { None }
}

pub fn set_system_mute(muted: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    { return windows::set_system_mute(muted); }
    #[cfg(not(target_os = "windows"))]
    { let _ = muted; Err("System audio control is currently supported on Windows only.".to_owned()) }
}

pub fn system_is_muted() -> Result<bool, String> {
    #[cfg(target_os = "windows")]
    { return windows::system_is_muted(); }
    #[cfg(not(target_os = "windows"))]
    { Err("System audio control is currently supported on Windows only.".to_owned()) }
}

pub fn set_startup_on_login(enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    { return windows::set_startup_on_login(enabled); }
    #[cfg(not(target_os = "windows"))]
    { let _ = enabled; Err("Automatic sign-in launch is currently supported on Windows only.".to_owned()) }
}

pub fn path_exists(path: &str) -> bool {
    Path::new(path).exists()
}

#[cfg(target_os = "windows")]
mod windows {
    use super::BatterySnapshot;
    use std::ffi::c_void;
    use std::mem::MaybeUninit;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr::{null, null_mut};
    use std::process::Command;

    #[repr(C)]
    struct SystemPowerStatus {
        ac_line_status: u8,
        battery_flag: u8,
        battery_life_percent: u8,
        system_status_flag: u8,
        battery_life_time: u32,
        battery_full_life_time: u32,
    }

    #[repr(C)]
    struct MemoryStatusEx {
        length: u32,
        memory_load: u32,
        total_phys: u64,
        avail_phys: u64,
        total_page_file: u64,
        avail_page_file: u64,
        total_virtual: u64,
        avail_virtual: u64,
        avail_extended_virtual: u64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct FileTime { low: u32, high: u32 }

    impl FileTime {
        fn value(self) -> u64 { ((self.high as u64) << 32) | self.low as u64 }
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
        fn GlobalMemoryStatusEx(status: *mut MemoryStatusEx) -> i32;
        fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
        fn GetDiskFreeSpaceExW(
            directory: *const u16,
            free_bytes_available: *mut u64,
            total_bytes: *mut u64,
            total_free_bytes: *mut u64,
        ) -> i32;
        fn OpenProcess(access: u32, inherit: i32, process_id: u32) -> *mut c_void;
        fn QueryFullProcessImageNameW(process: *mut c_void, flags: u32, buffer: *mut u16, size: *mut u32) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> *mut c_void;
        fn GetWindowThreadProcessId(window: *mut c_void, process_id: *mut u32) -> u32;
    }

    pub fn battery_snapshot() -> Option<BatterySnapshot> {
        let mut status = MaybeUninit::<SystemPowerStatus>::zeroed();
        let ok = unsafe { GetSystemPowerStatus(status.as_mut_ptr()) };
        if ok == 0 { return None; }
        let status = unsafe { status.assume_init() };
        let available = status.battery_life_percent != 255;
        let percent = if available { status.battery_life_percent.min(100) } else { 0 };
        let on_external_power = match status.ac_line_status {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        };
        Some(BatterySnapshot { percent, available, on_external_power })
    }

    pub fn cpu_usage(previous: &mut Option<(u64, u64)>) -> Option<f32> {
        let mut idle = MaybeUninit::<FileTime>::uninit();
        let mut kernel = MaybeUninit::<FileTime>::uninit();
        let mut user = MaybeUninit::<FileTime>::uninit();
        let ok = unsafe { GetSystemTimes(idle.as_mut_ptr(), kernel.as_mut_ptr(), user.as_mut_ptr()) };
        if ok == 0 { return None; }
        let idle = unsafe { idle.assume_init() }.value();
        let kernel = unsafe { kernel.assume_init() }.value();
        let user = unsafe { user.assume_init() }.value();
        let total = kernel.saturating_add(user);
        let current = (idle, total);
        let result = previous.map(|(old_idle, old_total)| {
            let total_delta = total.saturating_sub(old_total);
            let idle_delta = idle.saturating_sub(old_idle);
            if total_delta == 0 { 0.0 } else {
                (100.0 * (total_delta.saturating_sub(idle_delta) as f64 / total_delta as f64)) as f32
            }
        });
        *previous = Some(current);
        result.map(|value| value.clamp(0.0, 100.0))
    }

    pub fn memory_and_disk(drive: &str) -> (Option<f32>, Option<f32>, Option<f64>) {
        let mut memory = MemoryStatusEx {
            length: std::mem::size_of::<MemoryStatusEx>() as u32,
            memory_load: 0,
            total_phys: 0,
            avail_phys: 0,
            total_page_file: 0,
            avail_page_file: 0,
            total_virtual: 0,
            avail_virtual: 0,
            avail_extended_virtual: 0,
        };
        let memory_percent = if unsafe { GlobalMemoryStatusEx(&mut memory) } != 0 {
            Some(memory.memory_load.min(100) as f32)
        } else { None };

        let root = if drive.trim().is_empty() { "C:\\" } else { drive.trim() };
        let mut wide: Vec<u16> = std::ffi::OsStr::new(root).encode_wide().collect();
        if !wide.ends_with(&[0]) { wide.push(0); }
        let mut available = 0u64;
        let mut total = 0u64;
        let mut free_total = 0u64;
        let disk_percent = if unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut available, &mut total, &mut free_total) } != 0 && total > 0 {
            Some(((total.saturating_sub(free_total) as f64 / total as f64) * 100.0) as f32)
        } else { None };
        let free_gb = if total > 0 { Some(free_total as f64 / 1_073_741_824.0) } else { None };
        (memory_percent, disk_percent, free_gb)
    }

    pub fn foreground_executable() -> Option<String> {
        let window = unsafe { GetForegroundWindow() };
        if window.is_null() { return None; }
        let mut process_id = 0u32;
        unsafe { GetWindowThreadProcessId(window, &mut process_id); }
        if process_id == 0 { return None; }
        const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id) };
        if process.is_null() { return None; }
        let mut buffer = vec![0u16; 32_768];
        let mut size = buffer.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut size) };
        unsafe { CloseHandle(process); }
        if ok == 0 || size == 0 { return None; }
        let full = String::from_utf16_lossy(&buffer[..size as usize]);
        Path::new(&full).file_name().map(|name| name.to_string_lossy().to_string())
    }

    pub fn set_startup_on_login(enabled: bool) -> Result<(), String> {
        const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        const VALUE: &str = "DesktopUtilities";
        if enabled {
            let executable = std::env::current_exe().map_err(|error| error.to_string())?;
            let run_command = format!("\"{}\"", executable.display());
            let status = Command::new("reg.exe")
                .args(["add", KEY, "/v", VALUE, "/t", "REG_SZ", "/d"])
                .arg(run_command)
                .args(["/f"])
                .status().map_err(|error| error.to_string())?;
            if status.success() { Ok(()) } else { Err("Could not add the Windows startup registry entry.".to_owned()) }
        } else {
            let status = Command::new("reg.exe").args(["delete", KEY, "/v", VALUE, "/f"]).status()
                .map_err(|error| error.to_string())?;
            if status.success() { Ok(()) } else { Err("Could not remove the Windows startup registry entry (it may not exist).".to_owned()) }
        }
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Guid { data1: u32, data2: u16, data3: u16, data4: [u8; 8] }

    const CLSID_MM_DEVICE_ENUMERATOR: Guid = Guid {
        data1: 0xBCDE0395, data2: 0xE52F, data3: 0x467C,
        data4: [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E],
    };
    const IID_IMM_DEVICE_ENUMERATOR: Guid = Guid {
        data1: 0xA95664D2, data2: 0x9614, data3: 0x4F35,
        data4: [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6],
    };
    const IID_IAUDIO_ENDPOINT_VOLUME: Guid = Guid {
        data1: 0x5CDF2C82, data2: 0x841E, data3: 0x4546,
        data4: [0x97, 0x22, 0x0C, 0xF7, 0x40, 0x78, 0x22, 0x9A],
    };
    const CLSCTX_ALL: u32 = 0x17;
    const E_RENDER: i32 = 0;
    const E_CONSOLE: i32 = 0;

    #[allow(dead_code)]
    #[repr(C)]
    struct DeviceEnumeratorVTable {
        query_interface: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        enum_audio_endpoints: usize,
        get_default_audio_endpoint: unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> i32,
    }
    #[repr(C)] struct DeviceEnumerator { vtable: *const DeviceEnumeratorVTable }

    #[allow(dead_code)]
    #[repr(C)]
    struct DeviceVTable {
        query_interface: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        activate: unsafe extern "system" fn(*mut c_void, *const Guid, u32, *const c_void, *mut *mut c_void) -> i32,
    }
    #[repr(C)] struct Device { vtable: *const DeviceVTable }

    #[allow(dead_code)]
    #[repr(C)]
    struct EndpointVolumeVTable {
        query_interface: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        register_notify: usize,
        unregister_notify: usize,
        get_channel_count: usize,
        set_master_volume: usize,
        set_master_volume_scalar: usize,
        get_master_volume: usize,
        get_master_volume_scalar: usize,
        set_channel_volume: usize,
        set_channel_volume_scalar: usize,
        get_channel_volume: usize,
        get_channel_volume_scalar: usize,
        set_mute: unsafe extern "system" fn(*mut c_void, i32, *const Guid) -> i32,
        get_mute: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32,
    }
    #[repr(C)] struct EndpointVolume { vtable: *const EndpointVolumeVTable }

    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> i32;
        fn CoUninitialize();
        fn CoCreateInstance(clsid: *const Guid, outer: *mut c_void, context: u32, iid: *const Guid, object: *mut *mut c_void) -> i32;
    }

    struct AudioVolume( *mut EndpointVolume, *mut Device, *mut DeviceEnumerator, bool );
    impl Drop for AudioVolume {
        fn drop(&mut self) {
            unsafe {
                if !self.0.is_null() { ((*(*self.0).vtable).release)(self.0 as *mut c_void); }
                if !self.1.is_null() { ((*(*self.1).vtable).release)(self.1 as *mut c_void); }
                if !self.2.is_null() { ((*(*self.2).vtable).release)(self.2 as *mut c_void); }
                if self.3 { CoUninitialize(); }
            }
        }
    }

    fn audio_volume() -> Result<AudioVolume, String> {
        let init_result = unsafe { CoInitializeEx(null_mut(), 0x2) };
        if init_result < 0 { return Err(format!("COM initialization failed: 0x{:08X}", init_result as u32)); }
        let mut enumerator = null_mut();
        let create_result = unsafe { CoCreateInstance(
            &CLSID_MM_DEVICE_ENUMERATOR, null_mut(), CLSCTX_ALL, &IID_IMM_DEVICE_ENUMERATOR, &mut enumerator,
        ) };
        if create_result < 0 || enumerator.is_null() {
            unsafe { CoUninitialize(); }
            return Err(format!("Audio device enumeration failed: 0x{:08X}", create_result as u32));
        }
        let enumerator_ptr = enumerator as *mut DeviceEnumerator;
        let mut device = null_mut();
        let endpoint_result = unsafe {
            ((*(*enumerator_ptr).vtable).get_default_audio_endpoint)(enumerator, E_RENDER, E_CONSOLE, &mut device)
        };
        if endpoint_result < 0 || device.is_null() {
            unsafe { ((*(*enumerator_ptr).vtable).release)(enumerator); CoUninitialize(); }
            return Err(format!("Default audio endpoint was not available: 0x{:08X}", endpoint_result as u32));
        }
        let device_ptr = device as *mut Device;
        let mut volume = null_mut();
        let activate_result = unsafe {
            ((*(*device_ptr).vtable).activate)(device, &IID_IAUDIO_ENDPOINT_VOLUME, CLSCTX_ALL, null(), &mut volume)
        };
        if activate_result < 0 || volume.is_null() {
            unsafe {
                ((*(*device_ptr).vtable).release)(device);
                ((*(*enumerator_ptr).vtable).release)(enumerator);
                CoUninitialize();
            }
            return Err(format!("Audio endpoint volume interface failed: 0x{:08X}", activate_result as u32));
        }
        Ok(AudioVolume(volume as *mut EndpointVolume, device_ptr, enumerator_ptr, true))
    }

    pub fn set_system_mute(muted: bool) -> Result<(), String> {
        let volume = audio_volume()?;
        let result = unsafe { ((*(*volume.0).vtable).set_mute)(volume.0 as *mut c_void, if muted { 1 } else { 0 }, null()) };
        if result < 0 { Err(format!("Could not change system mute state: 0x{:08X}", result as u32)) } else { Ok(()) }
    }

    pub fn system_is_muted() -> Result<bool, String> {
        let volume = audio_volume()?;
        let mut muted = 0i32;
        let result = unsafe { ((*(*volume.0).vtable).get_mute)(volume.0 as *mut c_void, &mut muted) };
        if result < 0 { Err(format!("Could not read system mute state: 0x{:08X}", result as u32)) } else { Ok(muted != 0) }
    }

}
