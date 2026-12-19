//! WinLLM98 entry point, global allocator and memory accounting.
//!
//! `#![no_main]`: we provide `_WinMainCRTStartup` ourselves (no CRT on the
//! link line) and the target uses `-Cpanic=immediate-abort`, so panics are an
//! abort and the `#[panic_handler]` below is only a backstop.

#![no_std]
#![no_main]
// Project convention (AGENTS.md) is `b"...\0"` for Win32 C strings, not
// `c""` literals (platform-dependent c_char width, explicit NUL bytes).
#![allow(clippy::manual_c_str_literals)]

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

// SAFETY: blocks come from the process heap (8-byte aligned; larger
// alignments are refused with null) and every pointer handed out is
// `block + HDR`, which dealloc/realloc undo before calling HeapFree/HeapReAlloc.
unsafe impl core::alloc::GlobalAlloc for Alloc {
    unsafe fn alloc(&self, layout: core::alloc::Layout) -> *mut u8 {
        // layout.size() may be 0; always allocate at least one data byte so
        // the header never overflows the block.
        let total = layout.size().max(1).saturating_add(HDR);
        // 32-bit target: sizes must fit a u32 (our budget is a few MB).
        if total > u32::MAX as usize || layout.align() > 8 {
            return core::ptr::null_mut();
        }
        // SAFETY: GetProcessHeap/HeapAlloc are thread-safe; total fits a
        // 32-bit size.
        let base = unsafe { sys::HeapAlloc(sys::GetProcessHeap(), 0, total) } as *mut u8;
        if base.is_null() {
            return core::ptr::null_mut();
        }
        // SAFETY: `base` is valid for `total >= HDR` bytes, 8-aligned.
        unsafe { (base as *mut u32).write_volatile(total as u32) };
        bump_mem(total);
        // SAFETY: HDR < total, so the result stays inside the block.
        unsafe { base.add(HDR) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, _layout: core::alloc::Layout) {
        // SAFETY: `ptr` came from our `alloc`/`realloc`, so HDR bytes before it
        // are the block start, which holds the block size.
        let base = unsafe { ptr.sub(HDR) };
        let total = unsafe { (base as *const u32).read_volatile() } as usize;
        shrink_mem(total);
        // SAFETY: `base` is the original HeapAlloc block.
        let _ = unsafe { sys::HeapFree(sys::GetProcessHeap(), 0, base as *mut c_void) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, _layout: core::alloc::Layout, new_size: usize) -> *mut u8 {
        let total = new_size.max(1).saturating_add(HDR);
        if total > u32::MAX as usize {
            return core::ptr::null_mut();
        }
        // SAFETY: as in dealloc; the header holds the old block size.
        let base = unsafe { ptr.sub(HDR) };
        let old_total = unsafe { (base as *const u32).read_volatile() } as usize;
        // HeapReAlloc on the *block start* (not the user pointer) keeps the
        // [header | data] layout, so the caller's data is already in place.
        // SAFETY: `base` is a live HeapAlloc block of the process heap.
        let nb = unsafe { sys::HeapReAlloc(sys::GetProcessHeap(), 0, base as *mut c_void, total) }
            as *mut u8;
        if nb.is_null() {
            // HeapReAlloc leaves the original block valid on failure, which
            // matches the GlobalAlloc contract: the caller keeps `ptr`.
            return core::ptr::null_mut();
        }
        // SAFETY: `nb` is valid for `total >= HDR` bytes, 8-aligned.
        unsafe { (nb as *mut u32).write_volatile(total as u32) };
        if total >= old_total {
            bump_mem(total - old_total);
        } else {
            shrink_mem(old_total - total);
        }
        // SAFETY: HDR < total, so the result stays inside the block.
        unsafe { nb.add(HDR) }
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
/// # Safety
///
/// `cmd` is the process command line: NUL-terminated and valid for the
/// whole process lifetime.
unsafe fn parse_command_line(cmd: *const u8) -> &'static [u8] {
    let mut len = 0;
    // SAFETY: the string is NUL-terminated, so every read up to the NUL is valid.
    while unsafe { *cmd.add(len) } != 0 {
        len += 1;
    }
    // SAFETY: the `len` bytes before the NUL were just read; they live forever.
    let s = unsafe { core::slice::from_raw_parts(cmd, len) };
    let rest = match s.split_first() {
        // Quoted program name: skip past the closing quote (or to the end).
        Some((b'"', tail)) => match tail.iter().position(|&c| c == b'"') {
            Some(q) => tail.get(q + 1..).unwrap_or(&[]),
            None => &[],
        },
        _ => match s.iter().position(|&c| c == b' ') {
            Some(sp) => s.get(sp..).unwrap_or(&[]),
            None => &[],
        },
    };
    let skip = rest.iter().take_while(|&&c| c == b' ').count();
    rest.get(skip..).unwrap_or(&[])
}
