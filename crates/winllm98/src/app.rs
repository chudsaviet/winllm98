//! Main window: class registration, window creation, message loop, menu.
//!
//! Step 0 is the skeleton only — the chat view, composer and network worker
//! are added in steps 5–7.

use crate::res;
use crate::sys;

/// Default window size: sized to fit well on a 1024×768 display (the design
/// target), clamped to the work area for smaller screens.
const DEF_W: i32 = 800;
const DEF_H: i32 = 600;

/// Runs the whole UI. Returns the process exit code.
pub fn app_main(hinst: sys::HINSTANCE, cmdline: &[u8], show: i32) -> i32 {
    // The command line is stored for later steps (e.g. `/autotest:` parsing);
    // the skeleton ignores it.
    let _ = cmdline;

    // SAFETY: class name bytes live for the whole program.
    unsafe { register_class(hinst) };
    let hwnd = unsafe { create_main_window(hinst) };
    if hwnd.is_null() {
        // SAFETY: static strings; error dialog before the window exists.
        unsafe {
            sys::MessageBoxA(
                core::ptr::null_mut(),
                b"Failed to create the main window.\0".as_ptr(),
                b"WinLLM98\0".as_ptr(),
                sys::MB_OK,
            );
        }
        return 1;
    }

    unsafe {
        sys::ShowWindow(hwnd, show);
        sys::UpdateWindow(hwnd);
    }

    // SAFETY: accelerator table comes from our own resources.
    let accel = unsafe { sys::LoadAcceleratorsA(hinst, res::IDR_MAINACCEL as *const u8) };

    let mut msg: sys::MSG = unsafe { core::mem::zeroed() };
    loop {
        // SAFETY: msg is a valid MSG; filter 0 = all messages.
        let r = unsafe { sys::GetMessageA(&mut msg, core::ptr::null_mut(), 0, 0) };
        if r <= 0 {
            break; // 0 = WM_QUIT, -1 = error
        }
        // Accelerators are translated before messages are dispatched.
        // SAFETY: msg is valid; accel may be null (no table) — allowed.
        if unsafe { sys::TranslateAcceleratorA(hwnd, accel, &mut msg) } == 0 {
            // SAFETY: msg valid.
            unsafe {
                sys::TranslateMessage(&msg);
                sys::DispatchMessageA(&msg);
            }
        }
    }
    msg.wparam as i32
}

/// SAFETY: `hinst` is the process instance handle; all pointer fields are
/// static or owned by the system.
unsafe fn register_class(hinst: sys::HINSTANCE) {
    // SAFETY: class name lives for the program.
    let class_name: &[u8] = b"WinLLM98Main\0";
    // SAFETY: 32512 = IDI_APPLICATION/IDC_ARROW, MAKEINTRESOURCE form.
    let icon = unsafe { sys::LoadIconA(core::ptr::null_mut(), res::IDI_APPLICATION as *const u8) };
    // SAFETY: 32512 = IDC_ARROW.
    let cursor = unsafe { sys::LoadCursorA(core::ptr::null_mut(), res::IDC_ARROW as *const u8) };
    // SAFETY: stock object needs no deletion.
    let bg = unsafe { sys::GetStockObject(sys::WHITE_BRUSH) };
    let wc = sys::WNDCLASSA {
        style: 0,
        lpfnWndProc: window_proc,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: icon,
        hCursor: cursor,
        hbrBackground: bg,
        lpszMenuName: res::IDR_MAINMENU as *const u8, // MAKEINTRESOURCE
        lpszClassName: class_name.as_ptr(),
    };
    // SAFETY: wc is fully initialized and only read during the call.
    let atom = unsafe { sys::RegisterClassA(&wc) };
    if atom == 0 {
        // Registration failed (class already registered or GDI out of
        // memory). The window below cannot be created; the caller reports.
        core::hint::black_box(atom);
    }
}

/// SAFETY: `hinst` is the process instance handle; resource ids are ours.
unsafe fn create_main_window(hinst: sys::HINSTANCE) -> sys::HWND {
    let mut wa = sys::RECT {
        left: 0,
        top: 0,
        right: 1024,
        bottom: 768,
    };
    // SAFETY: wa is a valid RECT; SPI_GETWORKAREA takes no extra params.
    unsafe { sys::SystemParametersInfoA(sys::SPI_GETWORKAREA, 0, &mut wa as *mut _ as *mut _, 0) };
    let ww = (wa.right - wa.left).max(DEF_W / 2);
    let wh = (wa.bottom - wa.top).max(DEF_H / 2);
    let w = DEF_W.min(ww);
    let h = DEF_H.min(wh);
    let x = wa.left + (ww - w) / 2;
    let y = wa.top + (wh - h) / 3; // a bit above center

    // SAFETY: static title bytes; resource id menu; null parent.
    unsafe {
        sys::CreateWindowExA(
        0,
        b"WinLLM98Main\0".as_ptr(),
        b"WinLLM98\0".as_ptr(),
        sys::WS_OVERLAPPEDWINDOW,
        x,
        y,
        w,
        h,
        core::ptr::null_mut(),
        // Null: the menu comes from the class (WNDCLASSA::lpszMenuName).
        // A resource id is not a valid HMENU here.
        core::ptr::null_mut(),
        hinst,
        core::ptr::null_mut(),
        )
    }
}

/// SAFETY: window procedure — all Win32 calls here take the window's own
/// handles and static strings.
unsafe extern "system" fn window_proc(
    hwnd: sys::HWND,
    msg: u32,
    wparam: sys::WPARAM,
    lparam: sys::LPARAM,
) -> sys::LRESULT {
    match msg {
        sys::WM_DESTROY => {
            // SAFETY: called on the UI thread that owns the message queue.
            unsafe { sys::PostQuitMessage(0) };
            0
        }
        // LOWORD(wparam) is the command id; ids are < 0x10000, so the cast is lossless.
        sys::WM_COMMAND => match (wparam & 0xFFFF) as u32 {
            res::ID_FILE_EXIT => {
                // SAFETY: hwnd is our live main window.
                unsafe { sys::DestroyWindow(hwnd) };
                0
            }
            res::ID_HELP_ABOUT => {
                // SAFETY: static strings; hwnd is valid for its lifetime.
                unsafe {
                    sys::MessageBoxA(
                        hwnd,
                        b"WinLLM98 0.1.0\nChat client for llama-server on Windows 98.\0".as_ptr(),
                        b"About WinLLM98\0".as_ptr(),
                        sys::MB_OK | sys::MB_ICONINFORMATION,
                    )
                };
                0
            }
            // ID_FILE_NEW, ID_EDIT_COPY, ID_SETTINGS_SERVER: later steps.
            _ => 0,
        },
        // SAFETY: forwards the message unchanged to the default procedure.
        _ => unsafe { sys::DefWindowProcA(hwnd, msg, wparam, lparam) },
    }
}
