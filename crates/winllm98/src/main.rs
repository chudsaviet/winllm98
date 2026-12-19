//! WinLLM98 entry point, global allocator and memory accounting.
//!
//! `#![no_main]`: we provide `_WinMainCRTStartup` ourselves (no CRT on the
//! link line) and the target uses `-Cpanic=immediate-abort`, so panics are an
//! abort and the `#[panic_handler]` below is only a backstop.

#![no_std]
#![no_main]

extern crate alloc;

use core::ffi::c_void;

mod app;
mod res;
mod sys;
mod ui_cell;

use core::sync::atomic::{AtomicUsize, Ordering};

/// Header size (bytes) stored in front of every allocation. HeapAlloc
/// guarantees 8-byte alignment of the block start, so `block + 8` keeps an
/// 8-byte alignment for the data.
const HDR: usize = 8;

#[global_allocator]
static ALLOC: Alloc = Alloc;

struct Alloc;

static MEM_CURRENT: AtomicUsize = AtomicUsize::new(0);
static MEM_PEAK: AtomicUsize = AtomicUsize::new(0);

/// Bytes currently live (header included). UI thread reads this for the
/// status line; the worker thread updates it atomically.
pub fn mem_current() -> usize {
    MEM_CURRENT.load(Ordering::Relaxed)
}

/// Peak bytes ever live (header included).
pub fn mem_peak() -> usize {
    MEM_PEAK.load(Ordering::Relaxed)
}

fn bump_mem(delta: usize) {
    let cur = MEM_CURRENT.fetch_add(delta, Ordering::Relaxed) + delta;
    MEM_PEAK.fetch_max(cur, Ordering::Relaxed);
}

fn shrink_mem(delta: usize) {
    MEM_CURRENT.fetch_sub(delta, Ordering::Relaxed);
}

impl core::alloc::GlobalAlloc for Alloc {
    unsafe fn alloc(&self, layout: core::alloc::Layout) -> *mut u8 {
        // layout.size() may be 0; always allocate at least one data byte so
        // the header never overflows the block.
        let total = layout.size().max(1) + HDR;
        // 32-bit target: sizes must fit a u32 (our budget is a few MB).
        if total > u32::MAX as usize || layout.align() > 8 {
            return core::ptr::null_mut();
        }
        // SAFETY: GetProcessHeap/HeapAlloc are valid before any thread exists;
        // total fits a 32-bit size.
        let base = sys::HeapAlloc(sys::GetProcessHeap(), 0, total) as *mut u8;
        if base.is_null() {
            return core::ptr::null_mut();
        }
        // SAFETY: `base` is valid for `total >= HDR` bytes, 4-aligned for a u32.
        (base as *mut u32).write_volatile(total as u32);
        bump_mem(total);
        base.add(HDR)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, _layout: core::alloc::Layout) {
        // SAFETY: `ptr` came from our `alloc`; HDR bytes before it hold the size.
        let base = ptr.sub(HDR);
        let total = (base as *const u32).read_volatile() as usize;
        shrink_mem(total);
        // SAFETY: `base` is the original HeapAlloc block.
        let _ = sys::HeapFree(sys::GetProcessHeap(), 0, base as *mut c_void);
    }

    unsafe fn realloc(&self, ptr: *mut u8, _layout: core::alloc::Layout, new_size: usize) -> *mut u8 {
        let total = new_size.max(1) + HDR;
        if total > u32::MAX as usize {
            return core::ptr::null_mut();
        }
        // SAFETY: as in dealloc; the header holds the old block size.
        let base = ptr.sub(HDR);
        let old_total = (base as *const u32).read_volatile() as usize;
        // HeapReAlloc on the *block start* (not the user pointer) preserves
        // the old bytes in place, so the [header | data] layout is kept:
        // the data the caller sees is already where it should be.
        let nb = sys::HeapReAlloc(sys::GetProcessHeap(), 0, base as *mut c_void, total);
        if nb.is_null() {
            // HeapReAlloc freed the original block on failure. We cannot
            // honor the GlobalAlloc "old allocation stays valid" contract on
            // this OOM path; the app treats realloc OOM as fatal anyway.
            shrink_mem(old_total);
            return core::ptr::null_mut();
        }
        // SAFETY: `nb` is valid for `total >= HDR` bytes.
        (nb as *mut u32).write_volatile(total as u32);
        if total >= old_total {
            bump_mem(total - old_total);
        } else {
            shrink_mem(old_total - total);
        }
        nb.add(HDR)
    }
}

/// Backstop only: with `-Cpanic=immediate-abort` the compiler emits an
/// immediate `ud2` and never calls this. It must not format (no `core::fmt`
/// in the binary) and must terminate the process.
#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    // SAFETY: single-shot process termination.
    unsafe { sys::ExitProcess(99) }
}

/// Entry point. i686 stdcall decoration makes the symbol
/// `_WinMainCRTStartup`; build.rs passes `-Wl,-e,_WinMainCRTStartup`.
/// Must end in ExitProcess — never return (there is no CRT to return to).
#[unsafe(no_mangle)]
pub extern "C" fn WinMainCRTStartup() -> ! {
    // SAFETY: we are the process entry; kernel32/user32 are loaded.
    unsafe {
        let hinst = sys::GetModuleHandleA(core::ptr::null());
        let args = parse_command_line(sys::GetCommandLineA());
        let mut si: sys::STARTUPINFOA = core::mem::zeroed();
        sys::GetStartupInfoA(&mut si);
        let show = if si.dwFlags & sys::STARTF_USESHOWWINDOW != 0 {
            i32::from(si.wShowWindow)
        } else {
            sys::SW_SHOWDEFAULT
        };
        let result = app::app_main(hinst, args, show);
        sys::ExitProcess(result as u32);
    }
}

/// Strip the program name from the raw command line. The program name may be
/// quoted (`"C:\Program Files\w.exe" args`) and may contain spaces.
/// Returns the argument bytes without the trailing NUL.
///
/// SAFETY: `cmd` is the process command line, valid for the process lifetime.
unsafe fn parse_command_line(cmd: *const u8) -> &'static [u8] {
    let mut len = 0;
    while *cmd.add(len) != 0 {
        len += 1;
    }
    // SAFETY: len bytes above were NUL-terminated.
    let s = core::slice::from_raw_parts(cmd, len);
    let mut i = 0;
    match s.first() {
        Some(b'"') => {
            if let Some(q) = s.iter().skip(1).position(|&c| c == b'"') {
                i = q + 2;
            } else {
                i = s.len();
            }
        }
        Some(_) => match s.iter().position(|&c| c == b' ') {
            Some(sp) => i = sp + 1,
            None => i = s.len(),
        },
        None => i = 0,
    }
    while i < s.len() && s[i] == b' ' {
        i += 1;
    }
    &s[i..]
}
