//! Hand-written Win32 FFI (ANSI APIs only).
//!
//! Every function declared here must exist on Windows 98 and must be listed
//! in `tools/win98_imports.txt` (`make check` enforces that). Only `...A`
//! functions — never `...W`.
#![allow(non_snake_case, non_camel_case_types)]
// Declarations for later steps (net, settings, files) land here as needed.
#![allow(dead_code)]
// Win32 type names keep their Windows spelling (MSG, HWND, WPARAM, ...).
#![allow(clippy::upper_case_acronyms)]

use core::ffi::c_void;

// ------------------------------------------------------------------ types

pub type HWND = *mut c_void;
pub type HINSTANCE = *mut c_void;
pub type HMODULE = *mut c_void;
pub type HANDLE = *mut c_void;
pub type HGDIOBJ = *mut c_void;
pub type HBRUSH = HGDIOBJ;
pub type HICON = HGDIOBJ;
pub type HCURSOR = HGDIOBJ;
pub type HMENU = *mut c_void;
pub type HACCEL = *mut c_void;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;
pub type WNDPROC =
    unsafe extern "system" fn(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: u32,
    pub wparam: WPARAM,
    pub lparam: LPARAM,
    pub time: u32,
    pub pt: POINT,
}

#[repr(C)]
pub struct WNDCLASSA {
    pub style: u32,
    pub lpfnWndProc: WNDPROC,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HINSTANCE,
    pub hIcon: HICON,
    pub hCursor: HCURSOR,
    pub hbrBackground: HBRUSH,
    /// Menu: resource id (MAKEINTRESOURCE) or name bytes.
    pub lpszMenuName: *const u8,
    pub lpszClassName: *const u8,
}

/// Exactly matches the Win32 (Win98) `STARTUPINFOA` — 68 bytes on 32-bit.
/// The dwX..dwFillAttribute fields are the old Win16 STARTUP layout; keep
/// them all, in this order, or `GetStartupInfoA` writes past the struct.
#[repr(C)]
pub struct STARTUPINFOA {
    pub cb: u32,
    pub lpReserved: *mut c_void,
    pub lpDesktop: *mut c_void,
    pub lpTitle: *mut c_void,
    pub dwX: u32,
    pub dwY: u32,
    pub dwXSize: u32,
    pub dwYSize: u32,
    pub dwXCountChars: u32,
    pub dwYCountChars: u32,
    pub dwFillAttribute: u32,
    pub dwFlags: u32,
    pub wShowWindow: i16,
    pub cbReserved2: u16,
    pub lpReserved2: *mut u8,
    pub hStdInput: HANDLE,
    pub hStdOutput: HANDLE,
    pub hStdError: HANDLE,
}

// Compile-time 32-bit size assertions (AGENTS.md hard rule 7).
const _: () = assert!(core::mem::size_of::<POINT>() == 8);
const _: () = assert!(core::mem::size_of::<RECT>() == 16);
const _: () = assert!(core::mem::size_of::<MSG>() == 28);
const _: () = assert!(core::mem::size_of::<WNDCLASSA>() == 40);
const _: () = assert!(core::mem::size_of::<STARTUPINFOA>() == 68);

// --------------------------------------------------------------- constants

pub const SW_SHOW: i32 = 5;
pub const SW_SHOWDEFAULT: i32 = 10;

pub const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;

pub const WM_DESTROY: u32 = 2;
pub const WM_COMMAND: u32 = 0x0111;

pub const MB_OK: u32 = 0x0000;
pub const MB_ICONINFORMATION: u32 = 0x0040;

pub const WHITE_BRUSH: i32 = 5;

pub const STARTF_USESHOWWINDOW: u32 = 0x0000_0001;

pub const SPI_GETWORKAREA: u32 = 0x0030;

// ---------------------------------------------------------------- functions

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn GetModuleHandleA(name: *const u8) -> HMODULE;
    pub fn GetCommandLineA() -> *const u8;
    pub fn GetStartupInfoA(lpstartupinfo: *mut STARTUPINFOA);
    pub fn ExitProcess(exitcode: u32) -> !;
    pub fn GetProcessHeap() -> HANDLE;
    pub fn HeapAlloc(
        hheap: HANDLE,
        fmem: u32,
        dwbytes: usize,
    ) -> *mut c_void;
    pub fn HeapReAlloc(
        hheap: HANDLE,
        fmem: u32,
        lpmem: *mut c_void,
        dwbytes: usize,
    ) -> *mut c_void;
    pub fn HeapFree(hheap: HANDLE, fmem: u32, lpmem: *mut c_void) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    pub fn RegisterClassA(lpwcx: *const WNDCLASSA) -> u16;
    pub fn CreateWindowExA(
        dwexstyle: u32,
        lpclassname: *const u8,
        lpwindowname: *const u8,
        dwstyle: u32,
        x: i32,
        y: i32,
        nwidth: i32,
        nheight: i32,
        hwparent: HWND,
        hmenu: HMENU,
        hinstance: HINSTANCE,
        lpparam: *mut c_void,
    ) -> HWND;
    pub fn GetMessageA(lpmsg: *mut MSG, hwnd: HWND, minmsgfilter: u32, maxmsgfilter: u32) -> i32;
    pub fn TranslateMessage(lpmsg: *const MSG) -> i32;
    pub fn DispatchMessageA(lpmsg: *const MSG) -> LRESULT;
    pub fn PostQuitMessage(exitcode: i32);
    pub fn DefWindowProcA(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
    pub fn TranslateAcceleratorA(hwnd: HWND, hacceltable: HACCEL, lpmsg: *mut MSG) -> i32;
    pub fn LoadAcceleratorsA(hinstance: HINSTANCE, lpszname: *const u8) -> HACCEL;
    pub fn MessageBoxA(
        hwnd: HWND,
        lpTEXT: *const u8,
        lpcaption: *const u8,
        utype: u32,
    ) -> i32;
    pub fn ShowWindow(hwnd: HWND, ncmdshow: i32) -> i32;
    pub fn UpdateWindow(hwnd: HWND) -> i32;
    /// `name` is a MAKEINTRESOURCE id (e.g. IDI_APPLICATION) or name bytes.
    pub fn LoadIconA(hinstance: HINSTANCE, name: *const u8) -> HICON;
    /// `name` is a MAKEINTRESOURCE id (e.g. IDC_ARROW) or name bytes.
    pub fn LoadCursorA(hinstance: HINSTANCE, name: *const u8) -> HCURSOR;
    pub fn DestroyWindow(hwnd: HWND) -> i32;
    pub fn SystemParametersInfoA(
        uaction: u32,
        uparam: u32,
        pvparam: *mut c_void,
        fwininif: u32,
    ) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    pub fn GetStockObject(objid: i32) -> HGDIOBJ;
}
