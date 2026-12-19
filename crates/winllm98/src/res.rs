//! Resource ids. Keep in sync with `crates/winllm98/res/resource.h`
//! (hand-synced; a comment in both files says so).
#![allow(dead_code)] // most ids are used only from step 5 onward

pub const IDR_MAINMENU: u32 = 101;
pub const IDR_MAINACCEL: u32 = 102;

// Menu commands.
pub const ID_FILE_NEW: u32 = 201;
pub const ID_FILE_EXIT: u32 = 202;
pub const ID_EDIT_COPY: u32 = 203;
pub const ID_SETTINGS_SERVER: u32 = 204;
pub const ID_HELP_ABOUT: u32 = 205;

// System resource ids (re-declared; values are fixed by Windows).
pub const IDI_APPLICATION: u32 = 32512;
pub const IDC_ARROW: u32 = 32512;
