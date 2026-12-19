//! WinLLM98 core: portable, allocation-disciplined logic for the chat client.
//!
//! Pure: `no_std`, no `unsafe`, no Win32. All text is UTF-8 `&[u8]` / `Buf`
//! and is never validated. Growth is fallible (`Result<_, NoMem>`).

#![no_std]
#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic, clippy::indexing_slicing)]

extern crate alloc;
