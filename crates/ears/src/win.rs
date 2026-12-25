//! What the ears need from Windows.
use std::path::Path;

use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::{Memory::*, ProcessStatus::GetMappedFileNameW, Threading::GetCurrentProcess};
use windows::core::{HSTRING, w};

/// The way the Python version named a microphone: Windows cut the names after 31 characters there. The settings of the user keep these names.
pub const LONGEST: usize = 31;
pub const KIND: &str = ", MME";

/// The two switches of that page in the settings, for the whole PC and for this user, and the one for desktop apps.
pub fn blocked() -> bool {
    const KEEPS: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";
    [(HKEY_LOCAL_MACHINE, ""), (HKEY_CURRENT_USER, ""), (HKEY_CURRENT_USER, r"\NonPackaged")].into_iter().any(|(root, more)| {
        let (mut said, mut n) = ([0u16; 16], 32u32);
        unsafe { RegGetValueW(root, &HSTRING::from(format!("{KEEPS}{more}")), w!("Value"), RRF_RT_REG_SZ, None, Some(said.as_mut_ptr().cast()), Some(&mut n)) }.is_ok()
            && String::from_utf16_lossy(&said).trim_end_matches('\0') == "Deny"
    })
}

unsafe extern "C" {
    fn setlocale(category: i32, locale: *const std::ffi::c_char) -> *mut std::ffi::c_char;
}
/// So that the speech library finds a folder of any name.
pub fn any_path() {
    // sherpa-onnx opens some files with plain C++ streams. Without this a path with ë or 田 in it, as in many user names, is not found, and then it ends the whole program
    const LC_CTYPE: i32 = 2;
    unsafe { setlocale(LC_CTYPE, c".UTF8".as_ptr()) };
}
/// What this processor is and can do.
pub fn processor() -> String {
    use std::arch::x86_64::__cpuid;
    let mut cpu = Vec::new();
    for leaf in [0u32, 1, 7, 0x8000_0002, 0x8000_0003, 0x8000_0004] {
        #[allow(unused_unsafe)]
        let r = unsafe { __cpuid(leaf) };
        // leaf 1 also says which core was asked, in ebx
        cpu.push(format!("{:x}.{:x}.{:x}.{:x}", r.eax, if leaf == 1 { 0 } else { r.ebx }, r.ecx, r.edx));
    }
    cpu.join(" ")
}
/// Free space on the disk of a folder, in bytes.
pub fn free(folder: &Path) -> u64 {
    let mut left = 0;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(folder), Some(&mut left), None, None) }.map_or(0, |_| left)
}

/// The memory of this PC in GB.
pub fn memory() -> f64 {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() { m.ullTotalPhys as f64 / 1_073_741_824.0 } else { 0.0 }
}
/// Takes the mapped files whose names end like this out of the working set.
pub fn give_back(names: &[String]) {
    let (mut at, mut info) = (std::ptr::null::<std::ffi::c_void>(), MEMORY_BASIC_INFORMATION::default());
    let mut name = [0u16; 1024];
    unsafe {
        while VirtualQuery(Some(at), &mut info, size_of_val(&info)) != 0 {
            if info.State == MEM_COMMIT && info.Type == MEM_MAPPED {
                let n = GetMappedFileNameW(GetCurrentProcess(), info.BaseAddress, &mut name) as usize;
                let file = String::from_utf16_lossy(&name[..n]).to_lowercase();
                if names.iter().any(|x| file.ends_with(x)) {
                    let _ = VirtualUnlock(info.BaseAddress, info.RegionSize); // it was never locked: that takes it out of the working set
                }
            }
            at = info.BaseAddress.byte_add(info.RegionSize).cast_const();
        }
    }
}
