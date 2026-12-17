use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
pub struct Volume {
    capacity: u64,
    available: u64,
}

// 只查询主目录所在卷，不为统计剩余容量枚举其他挂载点。
#[cfg(unix)]
pub fn volume(path: &Path) -> Option<Volume> {
    use std::{ffi::CString, mem::MaybeUninit, os::unix::ffi::OsStrExt};
    let dir = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut output = MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: 路径已以 NUL 结尾，仅在系统调用成功后读取结构体。
    let info = unsafe {
        if libc::statvfs(dir.as_ptr(), output.as_mut_ptr()) != 0 {
            return None;
        }
        output.assume_init()
    };
    let block = info.f_frsize as u64;
    Some(Volume {
        capacity: (info.f_blocks as u64).checked_mul(block)?,
        available: (info.f_bavail as u64).checked_mul(block)?,
    })
}

#[cfg(windows)]
pub fn volume(path: &Path) -> Option<Volume> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let dir: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut capacity = 0;
    let mut available = 0;
    // SAFETY: UTF-16 路径与两个输出变量在系统调用期间保持有效。
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            dir.as_ptr(),
            &mut available,
            &mut capacity,
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(Volume {
        capacity,
        available,
    })
}
