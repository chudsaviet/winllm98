# PLAN.md — WinLLM98 implementation plan (Rust)

Read `CHECKPOINTS.md` first (it says where to resume), then `AGENTS.md`. Read
one step at a time with `tools/plan_section.sh <N>`. Do the steps in order. Each step lists **Files**,
**Interfaces** (implement exactly), **Details** and **Acceptance** (commands
that must pass). Tick the checkbox when a step is green.

- [ ] Step 0 — Toolchain, custom target, skeleton window, exe checker
- [ ] Step 1 — Core runtime: `rt` (Buf, numbers) + `utf8` + `cp1251`
- [ ] Step 2 — Core JSON: `jsonw` + `jsonr`
- [ ] Step 3 — Core protocol: `sse` + `http`
- [ ] Step 4 — Core conversation: `conv` (request builder, think splitter, save/load)
- [ ] Step 5 — Network worker + fake server + `/autotest` + `make e2e`
- [ ] Step 6 — Chat view control (layout, wrap, paint, scroll, streaming, CP1251)
- [ ] Step 7 — Main window: composer, Send/Stop, status line, menus, settings dialog
- [ ] Step 8 — Markdown subset + collapsible thinking
- [ ] Step 9 — Clipboard + context menu
- [ ] Step 10 — Chat persistence + sidebar
- [ ] Step 11 — Hardening, memory audit, README, Win98 VM checklist

---

## Architecture overview

```
 UI thread                                         worker thread (one per request)
 ┌──────────────────────────────────────────┐      ┌───────────────────────────────┐
 │ app.rs  main window, menus, composer,    │      │ net.rs                         │
 │         status line, autotest driver     │start │  connect (non-blocking+select)│
 │   │                                      ├─────►│  send request                  │
 │   ├─ chatview.rs draws Conv (UTF-8 →     │      │  recv loop (select 200 ms,     │
 │   │              CP1251 at draw time)    │      │   polls cancel flag)           │
 │   ├─ settings.rs INI + dialog            │      │  HttpResp → SseParser →        │
 │   └─ llmcore::conv messages, request JSON│◄─────┤  jsonr::parse → append to      │
 │                                          │Post  │  shared Bufs (CRITICAL_SECTION)│
 │  WM_NET_DATA: net::drain() → conv append │Msg   └───────────────────────────────┘
 │  WM_NET_DONE: finish / show error        │
 └──────────────────────────────────────────┘
```

- Two crates: `llmcore` (pure, safe, host-tested logic) and `winllm98` (Win32 shell).
- All text in memory is UTF-8 (`&[u8]` / `Buf`). GDI draws with `ExtTextOutA`
  after converting ≤ 512-byte pieces to **CP1251** in a stack buffer, with
  `CYRILLIC_CHARSET` fonts (Windows' `RUSSIAN_CHARSET`, value 204).
- The worker coalesces tokens: it posts `WM_NET_DATA` only when no previous
  notification is still pending (`AtomicBool::swap`), so a slow P-II UI is never
  flooded.
- The chat view relayouts **only the message that changed** and repaints only
  the affected rectangle. A 50 ms UI timer throttles repaints while streaming.

## Visual design ("modern chat, 1998 edition")

- **Design target: a 1024×768 Win98 display.** The default window (800×600)
  must fit well on that desktop (work area ≈ 1024×728) and the layout is
  designed for that amount of screen space.
- **Minimum display: VGA 640×480, 16 colors** (Win98 SE minimum). At 640×480
  the window, composer, buttons, status line and every dialog must fit on screen
  (work area ≈ 640×452) and work; the column just gets narrower.
- **16-color fallback** (when `BITSPIXEL × PLANES < 8`): fills that are not one
  of the 16 VGA colors would be dithered, which makes text on them unreadable.
  So: user bubble → light gray `RGB(192,192,192)` fill; code block → white fill
  with the 1 px gray border; error → dark red text on white. Everything else
  (white, black, gray `RGB(128,128,128)`, dark red `RGB(128,0,0)`) is already
  a VGA color. Decide once per `WM_PAINT` (cheap) so a display-mode change
  just works.
- Window background: white `RGB(255,255,255)`.
- Content column: max 720 px wide, centered when the window is wider; margins 12 px.
- **User message**: right-aligned bubble, max 75 % of column width, fill sky blue
  `RGB(166,202,240)`, no border, `RoundRect` radius 10, padding 8 px.
- **Assistant message**: no bubble, full column width, small gray label
  "Assistant" above (gray `RGB(128,128,128)`, 8 pt). User bubble has no label.
- **Thinking**: a clickable gray line `[+] Thinking…` / `[+] Thought (1234 chars)`;
  when expanded (`[-]`), text in gray italic, indented 12 px.
- **Code block**: cream `RGB(255,251,240)` fill, 1 px gray `RGB(128,128,128)`
  border, `Courier New`, padding 6 px; long lines wrap (no horizontal scroll).
- **Error message**: dark red `RGB(128,0,0)` text on cream, prefix "Error: ".
- Message gap: 10 px. Fonts: body `Tahoma` (Windows falls back to MS Sans Serif),
  size from settings (default 9 pt); bold variant; code `Courier New`; label 8 pt.
  **Every font `CYRILLIC_CHARSET`** (see AGENTS "Encoding").
- Only these colors (all in the Windows 20-color static palette) or `GetSysColor`;
  in 16-color mode only the fallback above.
- Composer at the bottom: multi-line EDIT, 3 text lines high, `Send` button to its
  right (becomes `Stop` while generating). Status line under it, drawn by the main
  window: e.g. `Ready · 192.168.1.10:8080` / `Generating… 312 chars` /
  `Done · 4 tok/s` / `Error: connection refused`. (`·` and `…` exist in CP1251.)
- UI strings are English for now (ASCII); user/model text may be Cyrillic.
- Keyboard: **Enter** = send, **Shift+Enter** = newline, **Esc** = stop,
  **Ctrl+N** = new chat, **Ctrl+Shift+C** = copy last reply,
  **PgUp/PgDn** in the composer scroll the transcript.

---

## Step 0 — Toolchain, custom target, skeleton window, exe checker

**Files:** `Cargo.toml`, `rust-toolchain.toml`, `i486-win98-windows-gnu.json`,
`clippy.toml`, `Makefile`, `.gitignore`, `crates/llmcore/{Cargo.toml,src/lib.rs}`
(empty lib for now), `crates/winllm98/{Cargo.toml,build.rs}`,
`crates/winllm98/src/{main.rs,sys.rs,ui_cell.rs,app.rs,res.rs}`,
`crates/winllm98/res/{resource.h,winllm98.rc}`, `tools/check_exe.sh`,
`tools/lint.sh`, `tools/win98_imports.txt`.

**Details:**

1. **Check the toolchain:** `i686-w64-mingw32-gcc --version`, `wine --version`,
   `xvfb-run --help`, `rustup --version`, `cargo +nightly --version`,
   `rustup component list --toolchain nightly --installed` (must include
   `rust-src`, `clippy`). If anything is missing, ask the user to run the install
   commands from AGENTS.md. Do not continue without them.
2. **`rust-toolchain.toml`:** pin the exact nightly that is installed
   (`channel = "nightly-YYYY-MM-DD"` — take the date from `rustc +nightly -V`),
   `components = ["rust-src", "clippy"]`, `profile = "minimal"`.
3. **Custom target `i486-win98-windows-gnu.json`:** generate the base with
   `rustc -Z unstable-options --print target-spec-json --target i686-pc-windows-gnu`
   then edit:
   - `"llvm-target": "i486-pc-windows-gnu"`, `"cpu": "i486"`,
     `"features": "-mmx,-sse,-sse2,+soft-float"`, `"rustc-abi": "softfloat"`
     (no x87 code at all: the minimum CPU is a 486SX without an FPU, like
     the upstream `i686-unknown-uefi` soft-float setup), `"max-atomic-width": 32`
     (no `cmpxchg8b` on a 486); remove `"is-builtin"`
     (or set it false) and `"metadata"`.
   - `"panic-strategy": "abort"`, `"has-thread-local": false`.
   - `"linker": "i686-w64-mingw32-gcc"`.
   - Remove the C runtime: delete/empty `"pre-link-objects"`,
     `"post-link-objects"`, `"pre-link-objects-fallback"`,
     `"post-link-objects-fallback"`, `"crt-objects-fallback"`, `"late-link-args"`,
     `"late-link-args-dynamic"`, `"late-link-args-static"` (these pull `crt2.o`,
     `msvcrt`, `mingwex`, `mingw32`, `gcc_eh`). Keep `-m32` in `"pre-link-args"`.
   - Leave other fields as generated. If the nightly rejects a field, follow its
     error message; record any deviation in the progress log.
4. **Workspace `Cargo.toml`:** `members = ["crates/llmcore", "crates/winllm98"]`,
   `resolver = "3"`, edition 2024 for both crates, no `[dependencies]` except
   `winllm98 → llmcore` (path).
   ```toml
   [profile.release]
   opt-level = "z"
   lto = true
   codegen-units = 1
   panic = "abort"
   strip = true
   debug = false
   incremental = false
   overflow-checks = false

   [profile.release-sym]      # for size analysis only
   inherits = "release"
   strip = false

   [profile.dev]
   panic = "abort"
   ```
   `crates/winllm98/Cargo.toml`: `[[bin]] name = "winllm98"`, `test = false`,
   `bench = false`.
5. **`Makefile`:**
   ```make
   TARGET  := i486-win98-windows-gnu
   CARGO   ?= cargo
   ZFLAGS  := -Zbuild-std=core,alloc -Zbuild-std-features=compiler-builtins-mem
   PANIC   := -Zunstable-options -Cpanic=immediate-abort
   EXE     := build/winllm98.exe
   OBJDUMP ?= i686-w64-mingw32-objdump

   all: $(EXE)
   $(EXE): FORCE
   	RUSTFLAGS="$(PANIC)" $(CARGO) build -p winllm98 --release --target $(TARGET).json $(ZFLAGS)
   	mkdir -p build && cp target/$(TARGET)/release/winllm98.exe $@
   # Install the toolchain (Debian/Ubuntu). Run as your normal user; asks for sudo.
   setup:
   	bash tools/setup.sh
   test:
   	$(CARGO) test -p llmcore
   	$(CARGO) clippy -p llmcore --all-targets -- -D warnings
   	tools/lint.sh
   check: $(EXE)
   	OBJDUMP=$(OBJDUMP) tools/check_exe.sh $(EXE)
   e2e: $(EXE)
   	tools/e2e.sh
   size-report:
   	RUSTFLAGS="$(PANIC)" $(CARGO) build -p winllm98 --profile release-sym --target $(TARGET).json $(ZFLAGS)
   	i686-w64-mingw32-nm --size-sort -S target/$(TARGET)/release-sym/winllm98.exe | tail -40
   clean:
   	rm -rf build target
   FORCE:
   .PHONY: all setup test check e2e size-report clean FORCE
   ```
   (Cargo does the incremental work; `FORCE` just makes `make` always ask it.)
   If `-Cpanic=immediate-abort` is unknown to the pinned nightly, use
   `-Zbuild-std-features=compiler-builtins-mem,panic_immediate_abort` instead. If
   neither works, use plain `panic=abort` with a `#[panic_handler]` that ignores its
   argument and calls `ExitProcess(99)` — and record the size difference.
   `test`/`e2e` may be stubs printing "no tests yet" in step 0 (but `clippy` and
   `lint.sh` already run).
   Also add a `cargo clippy` run for the binary crate to `test`
   (`--target $(TARGET).json $(ZFLAGS) -- -D warnings`) once it builds cleanly.
6. **`build.rs`** (winllm98): run `i686-w64-mingw32-windres -O coff
   res/winllm98.rc -o $OUT_DIR/res.o` (fail the build with a clear message if
   windres is missing), `cargo:rerun-if-changed=res/winllm98.rc` and
   `res/resource.h`, and emit `cargo:rustc-link-arg-bins=` for each of:
   `$OUT_DIR/res.o`, `-nostdlib`, `-nostartfiles`, `-mwindows`,
   `-Wl,-e,_WinMainCRTStartup`, `-Wl,--subsystem,windows:4.0`,
   `-Wl,--major-os-version,4`, `-Wl,--minor-os-version,0`,
   `-Wl,--major-subsystem-version,4`, `-Wl,--minor-subsystem-version,0`,
   `-Wl,--gc-sections`, `-Wl,--disable-dynamicbase`, `-Wl,--disable-nxcompat`
   (drop just the last two if binutils < 2.36 rejects them), then
   `-lwsock32 -lgdi32 -luser32 -lkernel32` and finally `-lgcc` only if the link
   reports missing helpers that `compiler_builtins` does not provide.
7. **`main.rs`:** `#![no_std]`, `#![no_main]`, `extern crate alloc;`, modules.
   - `#[unsafe(no_mangle)] pub extern "C" fn WinMainCRTStartup() -> !`:
     `hInstance = GetModuleHandleA(null)`, command line from `GetCommandLineA()`
     (skip the program name, which may be quoted, and following spaces; pass as
     `&[u8]` without the NUL), `nCmdShow` from `GetStartupInfoA`
     (`STARTF_USESHOWWINDOW` ? `wShowWindow` : `SW_SHOWDEFAULT`), call
     `app::app_main(hinst, cmdline, show) -> i32`, then `ExitProcess(result)`.
   - `#[global_allocator]` over `HeapAlloc(GetProcessHeap(), 0, n)` /
     `HeapReAlloc` / `HeapFree`, with an 8-byte header storing the size (keeps the
     8-byte alignment HeapAlloc guarantees; return null for `align > 8`). Track
     current/peak bytes in `AtomicUsize`s (the worker allocates too); expose
     `pub fn mem_current() -> usize` and `pub fn mem_peak() -> usize`.
   - `#[panic_handler]` (required even with immediate abort): `ExitProcess(99)`.
     It must not touch the `PanicInfo`.
8. **`sys.rs`:** hand-written FFI for exactly the functions used so far, plus the
   types/constants needed (`HWND`, `HINSTANCE`, `WPARAM = usize`, `LPARAM = isize`,
   `LRESULT = isize`, `WNDCLASSA`, `MSG`, `RECT`, `POINT`, `STARTUPINFOA`, ...).
   `#[repr(C)]` + size assertions (32-bit): `MSG` 28, `RECT` 16, `POINT` 8,
   `WNDCLASSA` 40, `STARTUPINFOA` 68, `PAINTSTRUCT` 64. Later steps add
   `SCROLLINFO` 28, `TEXTMETRICA` 56, `LOGFONTA` 60, `SYSTEMTIME` 16,
   `WIN32_FIND_DATAA` 320, `CRITICAL_SECTION` 24, `WSADATA` 400, `sockaddr_in` 16,
   `timeval` 8, `fd_set` 260.
9. **`ui_cell.rs`:** `pub struct UiCell<T>(UnsafeCell<T>)` with
   `unsafe impl<T> Sync`, `const fn new(T)`, `unsafe fn get(&self) -> &mut T`
   (documented: UI thread only, never hold two references across a call that can
   re-enter the window procedure — copy out what you need, or keep borrows short).
10. **`app.rs`:** register class `WinLLM98Main` with `RegisterClassA`, create an
    800×600 overlapping window titled `WinLLM98` (sized to fit well on a 1024×768
    display; clamp initial size to the work area via `SystemParametersInfoA`
    `SPI_GETWORKAREA` on smaller screens), standard `GetMessageA` loop with
    `TranslateAcceleratorA`, `WM_DESTROY` → `PostQuitMessage(0)`. Menu from resource:
    `&File` → `&New chat\tCtrl+N`, separator, `E&xit`;
    `&Edit` → `&Copy last reply\tCtrl+Shift+C`;
    `&Settings` → `&Server…`; `&Help` → `&About` (MessageBoxA with name + version).
11. **`winllm98.rc` / `resource.h` / `res.rs`:** menu, accelerators,
    `VERSIONINFO` (0.1.0), `#pragma code_page(1251)` at the top, no icon file (use
    `IDI_APPLICATION`). Dialog fonts `"MS Sans Serif", 8`. `res.rs` repeats the
    numeric ids from `resource.h` as `pub const`s (keep them in sync by hand; a
    comment in both files says so).
12. **`tools/win98_imports.txt`:** copy Appendix A.
13. **`tools/check_exe.sh build/winllm98.exe`** (bash, uses `$OBJDUMP`, default
    `i686-w64-mingw32-objdump`). Fails (exit 1, explaining why) if:
    - any `DLL Name:` is not one of KERNEL32/USER32/GDI32/WSOCK32/COMDLG32
      (case-insensitive) — this also catches `msvcrt.dll` and `libgcc_s*.dll`;
    - any imported function (the name column after `DLL Name:` in `objdump -p`;
      report ordinal-only imports as failures too) is not listed as `DLL!Name` in
      the allowlist (case-insensitive on the DLL part);
    - `MajorSubsystemVersion` ≠ 4, or `MajorOSystemVersion` > 4, or `Subsystem`
      is not 2 (GUI);
    - `objdump -d` shows any instruction an i486/486SX lacks: any x87 mnemonic
      (`f*`, `wait`) or `%st`/`%mm`/`%xmm` register, or a P5+ opcode (`cmov*`,
      `cmpxchg8b`, `rdtsc`, `rdpmc`, `rdmsr`, `wrmsr`, `cpuid`, `sysenter`,
      `sysexit`). `ud2` is allowed (abort trap). Print the offending lines (max 10);
    - file size > 65536 bytes.
    On success prints `check_exe: OK (<size> bytes, <n> imports)`.
14. **`tools/lint.sh`:** fails (printing `file:line: reason`) if any file under
    `crates/*/src/` matches: `\bf32\b|\bf64\b`, `format!`, `write!`, `writeln!`,
    `print!`, `println!`, `eprintln!`, `dbg!`, `\{:\?\}`, `derive\(.*Debug`,
    `\.unwrap\(\)`, `\.expect\(`, `\bstd::`, `extern crate std`, `static mut`,
    `thread_local!`, `to_string\(`, `String\b`, `Box::new\(\[`. Also fails if
    `crates/llmcore/src/lib.rs` lacks `#![forbid(unsafe_code)]` or `#![no_std]`
    (allowed: `#![cfg_attr(not(test), no_std)]`), and if any `sys.rs`-style
    `extern "system"` block appears outside `crates/winllm98/src/sys.rs`.
15. **`clippy.toml`:** empty or minimal; in `llmcore/src/lib.rs` add
    `#![deny(clippy::float_arithmetic, clippy::indexing_slicing)]` — the latter
    pushes code toward `get()`; where indexing is provably in bounds, allow it
    locally with a one-line justification.

**Acceptance:**
```sh
make clean && make && make check && make test
xvfb-run -a wine build/winllm98.exe &  sleep 5; kill %1   # must start without error dialogs
```
Optionally `WINEDEBUG=-all` to quiet Wine. Record the EXE size and the pinned
nightly in the progress log.

---

## Step 1 — Core runtime: `rt` + `utf8` + `cp1251`

**Files:** `crates/llmcore/src/{lib.rs,rt.rs,utf8.rs,cp1251.rs}`,
`crates/llmcore/tests/{rt.rs,utf8.rs,cp1251.rs}`.

**Interfaces:**

```rust
// lib.rs
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;
pub mod rt; pub mod utf8; pub mod cp1251; // later: jsonw, jsonr, sse, http, conv, md
```

```rust
// rt.rs
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct NoMem;
pub type R<T> = Result<T, NoMem>;

/// Growable byte buffer. Invariant: when capacity > 0 there is always a 0 byte
/// right after the content (not counted in len), so `as_ptr()` is a C string.
pub struct Buf { /* Vec<u8> */ }
impl Buf {
    pub const fn new() -> Buf;                     // no allocation
    pub fn len(&self) -> usize;
    pub fn is_empty(&self) -> bool;
    pub fn as_bytes(&self) -> &[u8];
    pub fn as_ptr(&self) -> *const u8;             // NUL-terminated; points to a static b"\0" when empty/unallocated
    pub fn reserve(&mut self, extra: usize) -> R<()>; // fallible; doubles (min 64)
    pub fn put(&mut self, s: &[u8]) -> R<()>;
    pub fn putc(&mut self, c: u8) -> R<()>;
    pub fn put_int(&mut self, v: i32) -> R<()>;
    pub fn truncate(&mut self, len: usize);        // keeps memory
    pub fn clear(&mut self);                       // len = 0, keeps memory
    pub fn free(&mut self);                        // releases memory
    pub fn take(&mut self) -> Buf;                 // moves content out, leaves empty
}

pub fn find(hay: &[u8], needle: &[u8]) -> Option<usize>;
pub fn ieq(a: &[u8], b: &[u8]) -> bool;            // ASCII case-insensitive, equal length
pub fn fmt_int(out: &mut [u8; 12], v: i32) -> &[u8];  // decimal, handles i32::MIN
pub fn parse_int(s: &[u8]) -> Option<(i32, usize)>;   // optional '-' + digits; (value, consumed); None if no digit; saturates
pub fn fixed2_to_x100(s: &[u8]) -> Option<i32>;   // "0.7"->70, "1"->100, "1.25"->125, "0.705"->70, "abc"->None
pub fn x100_to_fixed2(out: &mut [u8; 16], v: i32) -> &[u8]; // 70->"0.70", 125->"1.25", 0->"0.00"
pub fn trim(s: &[u8]) -> &[u8];                    // ASCII whitespace both ends
```

```rust
// utf8.rs
pub fn decode(s: &[u8], pos: &mut usize) -> u32;   // code point, advances; invalid/truncated/overlong/surrogate -> 0xFFFD, advance 1
pub fn encode(cp: u32, out: &mut [u8; 4]) -> usize; // 1..4; invalid cp -> encodes U+FFFD
pub fn skip_chars(s: &[u8], n: usize) -> usize;    // byte offset after n code points (as decode counts them)
pub fn prev_boundary(s: &[u8], pos: usize) -> usize; // largest i <= pos that is not a continuation byte
pub fn char_count(s: &[u8]) -> usize;              // code points, as decode counts them
```

```rust
// cp1251.rs — Windows-1251 (Cyrillic: Russian, Ukrainian, Belarusian)
pub const UNMAPPED: u8 = b'?';
pub fn decode_byte(b: u8) -> u32;                  // 0x00..0x7F identity; 0x98 (undefined) -> 0xFFFD
pub fn encode_char(cp: u32) -> u8;                 // UNMAPPED if not representable
/// Converts UTF-8 to CP1251, one output byte per code point. Stops when `out` is
/// full or input ends; never splits a code point. Returns (bytes written, input bytes consumed).
pub fn from_utf8(s: &[u8], out: &mut [u8]) -> (usize, usize);
pub fn to_utf8(s: &[u8], out: &mut Buf) -> R<()>;  // CP1251 bytes -> UTF-8 (appends)
```

**Details:**
- `cp1251` table: `const HIGH: [u16; 128]` for bytes 0x80–0xFF. Generate it with
  Python (`bytes([b]).decode('cp1251')` for each b, 0x98 → 0xFFFD) and paste it as
  a const array; do not type it by hand. `encode_char` fast paths: ASCII;
  U+0410–U+044F → 0xC0–0xFF (arithmetic); otherwise a linear scan of `HIGH`
  (only for the ~64 other characters). No allocation, no lookup tables bigger
  than 256 bytes.
- Tests are integration tests (`tests/*.rs`, std allowed). `cargo test` runs with
  overflow checks and panics enabled — a panic anywhere is a bug.

**Test cases (minimum):** `parse_int` on `""`, `"-"`, `"42abc"`, `"-7"`,
`"99999999999"` (saturates); fixed2 cases listed above; `Buf` growth from empty
to 100 KB by `putc` with the NUL invariant checked at the end; `fmt_int(i32::MIN)`;
utf8 round-trips of `"héllo"`, `"€"`, `"日本"`, `"😀"`; invalid bytes `\xC3`,
`\xFF`, overlong `\xC0\xAF`, encoded surrogate `\xED\xA0\x80`; `prev_boundary`
inside a 3-byte sequence. **cp1251:** all 255 non-undefined bytes round-trip
`decode_byte` ↔ `encode_char`; compare `from_utf8` against a table generated at
test time from Python-verified expectations for `"Привет, мир!"`,
Ukrainian `"Ґанок, Єва, Іван, Їжак"` (ґ є і ї), Belarusian `"Ўладзімір і ўсё"`
(ў і ё), `"«цитата» — №1 … •"`, `"€"`; `"日本😀"` → `"??"`; invalid UTF-8 → `?`;
`from_utf8` with a 3-byte `out` stops at a code-point boundary and reports
consumed bytes correctly; `to_utf8(from_utf8(x)) == x` for all-CP1251 text.

**Acceptance:** `make test` passes; `make && make check` still pass.

---

## Step 2 — Core JSON: `jsonw` + `jsonr`

**Files:** `crates/llmcore/src/{jsonw.rs,jsonr.rs}`, `crates/llmcore/tests/json.rs`.

**Interfaces:**

```rust
// jsonw.rs
pub fn string(b: &mut Buf, utf8: &[u8]) -> R<()>;
// Appends "..." with escapes: " \\ and all bytes < 0x20 (\n \r \t \b \f, else \u00XX).
// Bytes >= 0x80 are copied as-is (Cyrillic stays raw UTF-8: valid JSON, half the size of \u escapes).
```

```rust
// jsonr.rs
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum JErr { Malformed, TooDeep }

pub struct Delta<'a> {
    pub content: Option<&'a [u8]>,    // choices[0].delta.content OR choices[0].message.content
    pub reasoning: Option<&'a [u8]>,  // choices[0].delta.reasoning_content (or .message.)
    pub finish: Option<&'a [u8]>,     // choices[0].finish_reason (string; null -> None)
    pub error: Option<&'a [u8]>,      // error.message, or "error" when it is a plain string
    pub model_id: Option<&'a [u8]>,   // data[0].id (GET /v1/models)
    pub tps: i32,                     // integer part of timings.predicted_per_second, -1 if absent
    pub completion_tokens: i32,       // usage.completion_tokens or timings.predicted_n, -1 if absent
}

pub fn parse(json: &mut [u8]) -> Result<Delta<'_>, JErr>;
// Parses one JSON document in place: strings of interest are unescaped in place
// and the returned slices point into `json`. All other keys/values are skipped.
// Nesting deeper than 16 -> TooDeep. No allocation.
```

**Details:** recursive-descent (or explicit-stack) parser with a path stack (max
depth 16, fixed array) of `{key range | array index}`. Record target hits as
index ranges while mutating; convert to slices only at the end (keeps the borrow
checker happy without `unsafe`). `\uXXXX` → UTF-8 via `utf8::encode`; combine
surrogate pairs; lone surrogates → U+FFFD. Numbers: keep only the integer part
(digits before `.`/`e`), saturating. Literals `true/false/null`. Recursion, if
used, must be bounded by the depth limit (stack frames stay small).

**Test cases:** real llama-server chunks, e.g.
```json
{"choices":[{"finish_reason":null,"index":0,"delta":{"content":"Hel\"lo\n"}}],"created":1,"id":"x","model":"m","object":"chat.completion.chunk"}
{"choices":[{"index":0,"delta":{"reasoning_content":"hmm"}}]}
{"choices":[{"finish_reason":"stop","index":0,"delta":{}}],"timings":{"predicted_n":12,"predicted_per_second":4.73}}
{"error":{"code":500,"message":"context overflow","type":"server_error"}}
{"object":"list","data":[{"id":"qwen2.5-7b.gguf","object":"model"}]}
```
plus: raw UTF-8 Cyrillic content `"Привет"` passes through unchanged;
`"\u041f\u0440\u0438"` → `"При"`; `"\u00e9"` → `é`; `"\ud83d\ude00"` → 4-byte
UTF-8; `choices[1]` content ignored; nested arrays/objects inside skipped values;
truncated input → `Malformed` (test **every** prefix of each sample: must return,
never panic); depth 20 → `TooDeep`. `jsonw::string` on control chars and `"\\`
combinations; round-trip `jsonw::string` → `parse` of a
`{"choices":[{"delta":{"content":...}}]}` wrapper, including Cyrillic.

**Acceptance:** `make test && make && make check`.

---

## Step 3 — Core protocol: `sse` + `http`

**Files:** `crates/llmcore/src/{sse.rs,http.rs}`, `crates/llmcore/tests/{sse.rs,http.rs}`.

**Interfaces:**

```rust
// sse.rs
pub const MAX_LINE: usize = 16384;
pub struct SseParser { /* line: Vec<u8> with fixed capacity MAX_LINE, overflow flag */ }
impl SseParser {
    pub fn new() -> R<SseParser>;   // reserves MAX_LINE on the heap (never on the stack)
    pub fn reset(&mut self);
    pub fn feed(&mut self, bytes: &[u8], on_data: &mut dyn FnMut(&mut [u8]));
}
// Splits on \n (strips trailing \r). Lines starting with "data:" call on_data with the
// rest (one leading space removed), mutable so jsonr can parse in place. Comment lines
// (":"), "event:", "id:", blank lines are ignored. A line longer than MAX_LINE is
// dropped entirely (overflow until the next \n). "[DONE]" is passed like any payload.
```

```rust
// http.rs
pub fn build_request(b: &mut Buf, method: &[u8], host: &[u8], port: u16, path: &[u8],
                     api_key: &[u8], body_len: Option<usize>) -> R<()>;
/* "POST /v1/chat/completions HTTP/1.1\r\nHost: h:p\r\nUser-Agent: WinLLM98/0.1\r\n
   Accept: text/event-stream\r\nContent-Type: application/json; charset=utf-8\r\n
   Content-Length: N\r\nConnection: close\r\n[Authorization: Bearer KEY\r\n]\r\n"
   For GET (body_len None) omit Content-Type and Content-Length, Accept: application/json.
   Empty api_key -> no Authorization header. */

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Feed { More, Done, Proto }

pub struct HttpResp {
    pub status: u16,               // 0 until status line parsed
    pub chunked: bool,
    pub content_length: Option<u32>,
    /* private: state, remaining, line: [u8; 512], line_len */
}
impl HttpResp {
    pub const fn new() -> HttpResp;
    pub fn feed(&mut self, p: &[u8], on_body: &mut dyn FnMut(&[u8])) -> Feed;
    pub fn eof(&mut self) -> Feed;  // on connection close: Done if body complete or close-delimited, else Proto
}
```

**Details:** headers: case-insensitive names, ignore unknown ones, header line
> 511 bytes is skipped (not an error). Chunked: hex size, optional `;ext`, CRLF,
data, CRLF; size 0 → skip trailers until blank line → `Done`. Body bytes are
delivered to `on_body` as they arrive (never buffered whole). Chunk sizes larger
than `u32` → `Proto` (no overflow).

**Test cases:** feed a full chunked SSE response (a captured-looking llama-server
response with 3 deltas incl. one Cyrillic + `[DONE]`) **one byte at a time**, in
one piece, and split at every possible position into two pieces — the delivered
SSE payloads must be identical in all cases. Content-Length body; close-delimited
body + `eof`; status 500 with JSON body; malformed chunk size → `Proto`; huge
chunk size `FFFFFFFFFF` → `Proto`; uppercase `TRANSFER-ENCODING: CHUNKED`; chunk
extension `1a;foo=bar`. SSE: CRLF and LF lines, `data:x` without space, comment
lines, overflow line followed by a normal line (normal line must still arrive).
`build_request` with and without api key, exact byte comparison. A small
deterministic pseudo-random test (LCG, fixed seed, 10 000 iterations) feeding
random byte soup into `HttpResp`, `SseParser` and `jsonr::parse` must never panic.

**Acceptance:** `make test && make && make check`.

---

## Step 4 — Core conversation: `conv`

**Files:** `crates/llmcore/src/conv.rs`, `crates/llmcore/tests/conv.rs`.

**Interfaces:**

```rust
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Role { System, User, Assistant, Error }

pub struct Msg {
    pub role: Role,
    pub text: Buf,          // UTF-8 visible content
    pub think: Buf,         // UTF-8 reasoning; assistant only
    pub think_open: bool,   // UI: thinking section expanded
    /* private: think-splitter state, pending tag bytes [u8; 12] + len */
}

pub struct Conv { /* msgs: Vec<Msg> */ }

pub struct ReqOpts<'a> {
    pub model: &'a [u8],          // empty -> omit "model"
    pub system_prompt: &'a [u8],  // empty -> no system message
    pub temperature_x100: i32,    // < 0 -> omit
    pub max_tokens: i32,          // <= 0 -> omit
    pub history_chars: usize,     // budget for history text (bytes), e.g. 16000
}

impl Conv {
    pub const fn new() -> Conv;
    pub fn clear(&mut self);                                  // frees everything
    pub fn len(&self) -> usize;
    pub fn msg(&self, i: usize) -> Option<&Msg>;
    pub fn msg_mut(&mut self, i: usize) -> Option<&mut Msg>;
    pub fn add(&mut self, role: Role, text: &[u8]) -> R<usize>;   // index
    pub fn remove_last(&mut self);
    pub fn append(&mut self, i: usize, text: &[u8]) -> R<()>;     // raw append to text
    pub fn append_think(&mut self, i: usize, text: &[u8]) -> R<()>;
    pub fn append_stream(&mut self, i: usize, text: &[u8]) -> R<()>;
    /* Like append, but text between <think> and </think> goes to think instead.
       Tags may be split across calls (keep up to 11 pending bytes).
       A leading "\n" right after </think> is dropped. */
    pub fn finish_stream(&mut self, i: usize) -> R<()>;          // flush pending as plain text
    pub fn build_request(&self, o: &ReqOpts, out: &mut Buf) -> R<()>;
    pub fn title<'a>(&self, out: &'a mut [u8]) -> &'a [u8];       // first user msg, first line, UTF-8-safe cut
    pub fn save(&self, out: &mut Buf) -> R<()>;
    pub fn load(&mut self, data: &[u8]) -> Result<(), LoadErr>;  // replaces contents
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LoadErr { BadFormat, NoMem }
```
Out-of-range indices are no-ops returning `Ok(())` (never panic). The `msgs`
vector grows only via `try_reserve`.

**Details:**
- Request body:
  `{"model":"…","messages":[…],"stream":true,"cache_prompt":true,"temperature":0.70,"max_tokens":1024}`
  (`cache_prompt` is a llama.cpp extension that makes follow-up turns much faster).
  Temperature written with `rt::x100_to_fixed2`. Text is sent as raw UTF-8.
- History selection: walk messages from newest to oldest summing `text.len()`,
  skipping `Error`, `System` and assistant messages with empty text; stop when
  adding the next one would exceed `history_chars`, but always include the newest
  user message (even if alone it exceeds the budget). Emit them in chronological
  order after the system prompt. Never send `think`. (Note: Cyrillic is 2 bytes
  per letter in UTF-8, so the byte budget holds about half as many letters —
  intended, it roughly tracks token cost.)
- Save format (UTF-8 text, LF):
  ```
  WINLLM98 1
  @user
  line…
  @assistant
  line…
  @think
  reasoning lines… (belongs to the preceding @assistant)
  ```
  A content line that starts with `@` is written with an extra `@` prefix
  (`@@foo`) and unescaped on load. `Error` messages are not saved.

**Test cases:** build request with 0/1/many messages and check exact JSON (one
with Cyrillic text); history budget trimming (oldest dropped, newest user kept);
think splitter with `<think>abc</think>\nHello` fed whole, byte-by-byte, and split
inside `</thi|nk>`; text containing `<thin` that is not a tag ends up in text after
finish; save → load → save round-trip identical incl. lines starting with `@` and
Ukrainian/Belarusian text; `title` cutting inside a 2-byte Cyrillic char (must not
leave half a character); `load` on every prefix of a saved file never panics;
`remove_last`; out-of-range indices.

**Acceptance:** `make test && make && make check`.

---

## Step 5 — Network worker, fake server, `/autotest`, `make e2e`

**Files:** `crates/winllm98/src/{net.rs,settings.rs,log.rs}` (settings: load/save
only, dialog comes in step 7), update `app.rs`, `sys.rs`, `ui_cell.rs` (add
`CritSec`), `tools/fake_llama.py`, `tools/e2e.sh`, `tools/win98_imports.txt`
only if needed (allowed functions only).

**Interfaces:**

```rust
// settings.rs — all strings stored UTF-8, fixed-size, no allocation
pub struct Settings {
    pub host: FixedStr<128>, pub port: u16, pub api_key: FixedStr<128>,
    pub model: FixedStr<64>, pub system_prompt: FixedStr<2048>,
    pub temperature_x100: i32, pub max_tokens: i32, pub history_chars: i32,
    pub font_pt: i32, pub sidebar: bool, pub debug: bool,
}
pub struct FixedStr<const N: usize> { /* [u8; N], len; always NUL-terminated */ }
pub static SETTINGS: UiCell<Settings>;
pub fn load();   // from winllm98.ini next to the EXE (GetModuleFileNameA)
pub fn save();
/* INI section [server]: host=192.168.1.10 port=8080 api_key= model=
   [chat]: system_prompt=You are a helpful assistant. temperature=0.70 max_tokens=1024
   history_chars=16000  [ui]: font_pt=9 sidebar=1 debug=0
   Values are UTF-8 bytes (Get/WritePrivateProfileStringA treat them as opaque
   bytes). system_prompt is stored with "\n" escaped as the two characters \n
   (and "\" as \\). */
```

```rust
// net.rs
pub const WM_NET_DATA: u32 = WM_APP + 1;  // wParam = request id
pub const WM_NET_DONE: u32 = WM_APP + 2;  // wParam = request id, lParam = NetErr code

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NetErr { Resolve, Connect, Send, Recv, Timeout, Http, Proto, Cancelled, NoMem }
impl NetErr { pub fn code(self) -> i32; }  // -1 .. -9 in the order above; NET_OK = 0

pub fn init() -> Result<(), NetErr>;   // WSAStartup(MAKEWORD(1,1)), InitializeCriticalSection
pub fn shutdown();                     // cancels, waits for worker (max 2 s), WSACleanup
pub struct Target<'a> { pub host: &'a [u8], pub port: u16, pub api_key: &'a [u8] }
pub fn start_chat(notify: HWND, t: &Target, body: Buf) -> Result<u32, NetErr>; // takes ownership; id > 0
pub fn cancel();
pub fn busy() -> bool;
pub fn drain(on_text: &mut dyn FnMut(bool /*is_think*/, &[u8]));  // UI thread
pub fn error_text() -> &'static [u8];  // UTF-8, valid after WM_NET_DONE until next start
pub fn tps() -> i32;                   // -1 if unknown
pub fn get_model(t: &Target, out: &mut [u8], timeout_ms: u32) -> Result<usize, NetErr>; // blocking GET /v1/models
```

**Worker details:**
- `start_chat` copies host/port/api_key into a heap-allocated job struct **on
  the UI thread**, so the worker never reads `SETTINGS`. The job is passed to
  `CreateThread` as a raw pointer (`Box::into_raw` after a fallible allocation;
  the worker reconstructs and drops it). The thread proc is
  `unsafe extern "system" fn(*mut c_void) -> u32`.
- Resolve: `inet_addr`, else `gethostbyname`.
- Connect: non-blocking (`ioctlsocket FIONBIO`) + `select` for writability in
  200 ms slices up to 5 s, checking the cancel flag. A dial-up link is assumed
  to be **already connected**: we never wait for (or trigger) dialing, so no
  extra connect time is budgeted for it. The socket stays non-blocking for the rest of the request.
- Send header (built with `http::build_request`) then body: `select` for
  writability in 200 ms slices, `send` what fits, loop on partial sends, check
  the cancel flag every slice. Timeout only when **no byte** was sent for 60 s —
  a 200 KB chat history takes over a minute at 28.8k, so a total send timeout
  would be wrong.
- Receive: `select` 200 ms slices; idle timeout 120 s, but first-byte timeout
  600 s (prompt processing on a big model is slow). `recv` into a 4 KB buffer
  owned by the job (heap) → `HttpResp::feed`. Status ≠ 200: collect up to 2 KB of
  body, then `jsonr::parse` it for `error`, result `NetErr::Http`, error text
  `"HTTP 500: <message>"`.
- Status 200: body → `SseParser::feed` → each payload: `[DONE]` → finish; else
  `jsonr::parse`; content / reasoning appended to two shared `Buf`s under the
  `CritSec`; `error` in a stream chunk → `NetErr::Http`; remember `tps` (AtomicI32).
- Notify: `if !POSTED.swap(true) { PostMessageA(WM_NET_DATA) }`. `drain` clears
  `POSTED` *before* taking the data, then under the lock **swaps** the shared
  `Buf`s with two UI-owned spare `Buf`s (no copying, no allocation), releases
  the lock, calls `on_text`, and clears the spares for reuse.
- Error texts (built with `Buf` + `rt::fmt_int`): `"Cannot resolve host 'x'"`,
  `"Cannot connect to x:p (WSA 10061)"`, `"Timed out waiting for server"`,
  `"Connection closed unexpectedly"`, …
- The worker frees the body and job, closes the socket and posts `WM_NET_DONE`
  exactly once on every path (structure the worker as `run() -> Result<(), NetErr>`
  plus one place that cleans up and posts).

**log.rs:** `open(path)`, `write(parts: &[&[u8]])` (appends the parts + `\r\n` to
the file; no-op if not open; no formatting machinery), `close()`. Used when
`debug=1` and by autotest. Text is written as UTF-8.

**`/autotest:<prompt>` mode** (in `app.rs`): if the command line starts with
`/autotest:`, then after creating the window: add the user message (the prompt
bytes are CP1251 from the command line → `cp1251::to_utf8`), start the request,
and set a 90 s safety timer. On `WM_NET_DONE` write `autotest.log` (UTF-8) next
to the EXE:
```
USER: <prompt>
THINK: <reasoning, newlines as \n>
ASSISTANT: <reply, newlines as \n>
RESULT: <NET code> <error text>
TPS: <n>
HEAP_PEAK: <bytes>
```
then `DestroyWindow` and exit with code `0` (OK), `2` (Http), `3` (other network
errors), `4` (safety timeout). Until step 6 exists, "add the message" means just
`conv.add`; from step 6 on the chat view must also be updated and painted (so
e2e exercises the paint and CP1251 conversion code).

**`tools/fake_llama.py`** (Python 3 stdlib only, `ThreadingHTTPServer`,
`protocol_version = "HTTP/1.1"`, port from argv, default 8099):
- `GET /v1/models` → `{"object":"list","data":[{"id":"fake-model","object":"model"}]}`.
- `POST /v1/chat/completions`: parse the JSON body as UTF-8 (400 if invalid or
  `stream` is not true); print it to stdout. Mode chosen by the **last user message**:
  - contains `ERROR500` → status 500, body `{"error":{"code":500,"message":"fake failure","type":"server_error"}}`
  - contains `THINK` → first stream `reasoning_content` deltas "Let me think." then content
  - contains `TAGTHINK` → content deltas `<think>pondering</think>\nAnswer.`
  - contains `CYRILLIC` → content deltas (raw UTF-8, `ensure_ascii=False`)
    `"Привет! Ґанок, Єва, Їжак. Ўсё добра. «Цитата» — №1…"` followed by the same
    sentence once more with `ensure_ascii=True` (`\u041f…` escapes), plus `日本😀`
    at the end — split so that **some SSE events end in the middle of a 2-byte
    Cyrillic character** across HTTP chunks.
  - contains `LONG` → ~200 KB of markdown (paragraphs, bullets, code fences;
    about a quarter of the paragraphs in Russian)
  - contains `SLOW` → 300 ms sleep between deltas
  - contains `DROP` → send 3 deltas then close the socket without the final chunk
  - default → reply `You said: <text>` + a short fenced code block, word by word.
- Responses use `Transfer-Encoding: chunked` and deliberately split each SSE event
  across **two** HTTP chunks at an arbitrary byte (tests the parsers). End with a
  chunk carrying `finish_reason:"stop"` and `"timings":{"predicted_per_second":7.5}`,
  then `data: [DONE]`, then the zero chunk.

**`tools/e2e.sh`** (called by `make e2e`): build first; create `build/e2e/`,
copy the EXE there, write `build/e2e/winllm98.ini` (host 127.0.0.1, port 8099);
start `fake_llama.py` in the background (kill it on exit with a `trap`); use
`WINEPREFIX=$PWD/build/wineprefix WINEDEBUG=-all`; for each case run
`xvfb-run -a wine build/e2e/winllm98.exe "/autotest:<prompt>"` with `timeout 120`,
then check exit code and grep `autotest.log` (as UTF-8: `LC_ALL=C.UTF-8 grep -F`):

| prompt | exit | log must contain |
|---|---|---|
| `hello` | 0 | `ASSISTANT: You said: hello` and `TPS: 7` |
| `THINK hi` | 0 | `THINK: Let me think.` |
| `TAGTHINK` | 0 | `THINK: pondering` and `ASSISTANT: Answer.` |
| `CYRILLIC` | 0 | `Привет! Ґанок, Єва, Їжак. Ўсё добра.` **twice** (raw and `\u`-escaped deltas decode identically) and `日本😀` (log keeps UTF-8 even though the screen shows `??`) |
| `ERROR500` | 2 | `fake failure` |
| `DROP` | 3 | `RESULT: -7` or `RESULT: -4` |
| `LONG` | 0 | `HEAP_PEAK:` (value < 1500000 — check numerically) |
| (server port 1, nothing listening) | 3 | `Cannot connect` |

Print `e2e: N/N passed`; exit non-zero on any failure.

**Acceptance:** `make test && make && make check && make e2e`.

---

## Step 6 — Chat view control

**Files:** `crates/winllm98/src/chatview.rs`, update `app.rs`, `sys.rs`.

**Interfaces:**

```rust
pub fn create(parent: HWND, id: i32, conv: *mut Conv) -> HWND;  // class "WinLLM98Chat", WS_CHILD|WS_VSCROLL
pub fn set_font_pt(h: HWND, pt: i32);       // recreate fonts, relayout all
pub fn reset(h: HWND);                      // conv was cleared/loaded: drop layouts, relayout, scroll to bottom
pub fn message_added(h: HWND, idx: usize);
pub fn message_changed(h: HWND, idx: usize); // text/think grew: relayout idx only, keep bottom pinned if it was
pub fn scroll_page(h: HWND, dir: i32);      // -1 up, +1 down
pub fn hit_message(h: HWND, x: i32, y: i32) -> Option<usize>;
```
(`conv` is owned by `app.rs` in a `UiCell`; the chat view only reads it on the
UI thread. Document this at the `create` call.)

**Details:**
- Private state in a heap struct (fallible `Box`-like allocation via
  `alloc::alloc` + check, or a `Vec` of one) whose pointer is stored with
  `SetWindowLongA(GWL_USERDATA)`; freed on `WM_NCDESTROY`.
- Per message a layout record kept in a `Vec` parallel to the conversation:
  `{ y: i32, height: i32, width_used: i32, lines: Vec<Line> }` with
  `#[repr(C)] struct Line { off: u32, len: u16, kind: u8, style: u8, x: i16, y: i16 }`
  (12 bytes; `kind`: label / body / think-header / think / error; `off`/`len` are
  UTF-8 byte offsets into the text or think buffer). Total document height = sum
  of heights + gaps. All `Vec` growth via `try_reserve`; on failure stop laying
  out that message and show what fits.
- **Fonts:** `CreateFontA(..., CYRILLIC_CHARSET, OUT_DEFAULT_PRECIS,
  CLIP_DEFAULT_PRECIS, DEFAULT_QUALITY, DEFAULT_PITCH|FF_SWISS, b"Tahoma\0")`
  (and `FF_MODERN` `b"Courier New\0"` for code). Height = `-MulDiv(pt,
  GetDeviceCaps(LOGPIXELSY), 72)` computed with integer math (no `MulDiv` import
  needed: `-(pt * dpi + 36) / 72`).
- **Wrapping (CP1251):** convert up to 512 code points at a time with
  `cp1251::from_utf8` into a stack `[u8; 512]` (it reports the UTF-8 bytes
  consumed), use `GetTextExtentExPointA` to find how many bytes fit, then back up
  to the last space (or break mid-word if a single word is wider than the line).
  Explicit `\n` always breaks. Because CP1251 is one byte per code point, mapping
  back is `utf8::skip_chars(src, n)` — no tables needed. Unmappable characters
  are measured and drawn as `?`.
- Layout uses a memory DC (`CreateCompatibleDC(null)`) with the fonts selected;
  layout records are recomputed when width changes (`WM_SIZE`) — all messages —
  or when one message changes — only that message, and only from its last
  complete line onwards if it is the last message (optimization: keep earlier lines).
- **Painting:** handle `WM_ERASEBKGND` by returning 1. In `WM_PAINT` create a
  memory DC + compatible bitmap the size of `rcPaint` only, draw everything that
  intersects it (skip messages entirely outside), `BitBlt`, delete. If the bitmap
  can't be created, draw directly. Draw each line by converting its UTF-8 range
  with `cp1251::from_utf8` into a stack buffer and calling `ExtTextOutA`.
  RAII guard types restore selected objects and delete GDI objects on drop.
- **Scrolling:** pixel-based `SetScrollInfo`; `WM_VSCROLL` (line = 1 text line
  height, page = client height), `WM_MOUSEWHEEL` (`0x020A`, 3 lines per notch),
  `ScrollWindowEx` + `SW_INVALIDATE`. "Pinned to bottom" = scroll pos within 4 px
  of the end; when pinned and content grows, stay at the bottom.
- Streaming: `message_changed` only marks the message dirty; a 50 ms `SetTimer`
  in the chat view does the relayout + invalidate when something is dirty (kills
  itself when idle).
- Colors/fonts/geometry from "Visual design" above. No markdown yet (raw text).

**Acceptance:** `make test && make && make check && make e2e`, plus a visual
check: run under `wine` on a desktop if one is available, or take a screenshot
under Xvfb (`xvfb-run -a -s "-screen 0 800x600x16" sh -c 'wine build/e2e/winllm98.exe "/autotest:SLOW CYRILLIC" & sleep 6; import -window root build/shot.png'`
if ImageMagick is installed). Look at the screenshot (read the PNG) and confirm
that Cyrillic letters including Ґ Є Ї Ў render correctly (not `Ð¿Ñ€…` and not
`ïðèâåò`), and `日本😀` shows as `???`-style placeholders. Describe it in the
progress log.

---

## Step 7 — Main window: composer, Send/Stop, status, menus, settings dialog

**Files:** update `app.rs`, `settings.rs`, `sys.rs`, `res/winllm98.rc`,
`res/resource.h`, `res.rs`.

**Details:**
- Layout on `WM_SIZE`: chat view fills the top; composer row at the bottom
  (EDIT 3 lines high + 8 px margins, `Send` button 72 px wide); status line 18 px
  under it, drawn in `WM_PAINT` of the main window (`DrawTextA`, `COLOR_BTNFACE`
  background, sunken edge via two lines). Minimum window size 400×300
  (`WM_GETMINMAXINFO`).
- Composer EDIT: `ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN | WS_VSCROLL`,
  `EM_LIMITTEXT` 16000, font: the body font (`CYRILLIC_CHARSET`) via `WM_SETFONT`
  so Cyrillic typed with a Russian/Ukrainian/Belarusian layout displays correctly.
  Subclass it (`SetWindowLongA(GWL_WNDPROC)`, old proc stored in a `UiCell`, called
  with `CallWindowProcA`): Enter without Shift → send; Esc → stop; PgUp/PgDn →
  `chatview::scroll_page`. Swallow the matching `WM_CHAR` so no beep / stray
  newline happens.
- Send: if busy → ignored. Read text (`GetWindowTextLengthA` + `GetWindowTextA`
  into a fallibly allocated buffer), trim; empty → ignore. Convert
  **CP1251 → UTF-8** with `cp1251::to_utf8`. `conv.add(User)`,
  `conv.add(Assistant, b"")`, `message_added` ×2, build request,
  `net::start_chat`. Clear the composer, button text → `Stop`, status `Generating…`.
- `WM_NET_DATA` → `net::drain` → `conv.append_stream` / `conv.append_think` →
  `message_changed`; status shows `Generating… <n> chars` (`utf8::char_count`
  of the reply, so Cyrillic counts letters, not bytes).
- `WM_NET_DONE` → `conv.finish_stream`; on error: if the assistant message is
  empty remove it (`conv.remove_last`) and add an `Error` message with
  `net::error_text()`; on cancel keep the partial text unchanged and set status
  `Stopped`. Button back to `Send`, status `Done · N tok/s` when tps known.
- Ctrl+N / File→New chat: refuse while busy (status hint), else `conv.clear`, `chatview::reset`.
- Settings→Server… opens the `IDD_SETTINGS` dialog (`DialogBoxParamA`, dialog
  proc `unsafe extern "system" fn`): Host, Port, API key, Model (blank = server
  default), System prompt (multi-line EDIT, `\r\n` ↔ `\n`, **UTF-8 ↔ CP1251**
  conversion on fill/read, `CYRILLIC_CHARSET` font set in `WM_INITDIALOG`),
  Temperature (text, `rt::fixed2_to_x100`, clamp 0–2.00), Max tokens (1–32768),
  History chars (1000–200000), Font size (combo 8/9/10/12), buttons
  `Test connection` (calls `net::get_model` with 5 s timeout, wait cursor, then
  `MessageBoxA` "Connected. Model: …" or the error text — both converted UTF-8 →
  CP1251), OK, Cancel. Invalid values → `MessageBoxA` and keep the dialog open.
  OK → `settings::save`, `chatview::set_font_pt`, update status.
- Default system prompt stays English (`You are a helpful assistant.`); users may
  write it in Russian/Ukrainian/Belarusian — it round-trips through the INI as UTF-8.
- On startup: `settings::load`; first run (no INI) → write defaults and open the
  settings dialog once. Window title `WinLLM98 — <conv title or "New chat">`
  (UTF-8 → CP1251; `—` is 0x97 in CP1251).
- Help→About: `"WinLLM98 0.1\nA tiny chat client for llama.cpp\nHeap: <current> bytes"`.

**Acceptance:** `make test && make && make check && make e2e`; manually (Wine
desktop or Xvfb screenshot) verify Enter/Shift+Enter behaviour, Stop with a
`SLOW` prompt, and that a Cyrillic prompt typed or pasted into the composer
(Wine: `xdotool type` may not work for Cyrillic — paste via `xclip` if needed, or
skip and note it) is sent as correct UTF-8 (check `fake_llama.py` stdout).
Record EXE size.

---

## Step 8 — Markdown subset + collapsible thinking

**Files:** `crates/llmcore/src/md.rs`, `crates/llmcore/tests/md.rs`, update `chatview.rs`.

**Interfaces:**

```rust
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MdKind { Text, Code, Fence, Heading(u8), Bullet, Numbered, Quote, Rule }
pub const MDS_BOLD: u8 = 1; pub const MDS_ICODE: u8 = 2; pub const MDS_ITALIC: u8 = 4;
pub struct MdState { pub in_code: bool }
pub fn line(st: &mut MdState, line: &[u8]) -> (MdKind, usize /*content_off*/);
/* Classifies one source line. ``` toggles in_code and returns Fence (fence lines
   are not drawn). Inside code: Code. "# " .. "###### " -> Heading(level),
   "- " "* " "+ " -> Bullet, "1. " -> Numbered, "> " -> Quote,
   "---"/"***" alone -> Rule. content_off = offset where visible text starts. */
#[derive(Clone, Copy)]
pub struct Span { pub off: u32, pub len: u32, pub style: u8 }
pub fn spans(s: &[u8], start_style: u8, out: &mut [Span]) -> (usize /*count*/, u8 /*end_style*/);
/* Splits text into styled runs, removing ** _ ` markers. Treat markers as toggles
   (unmatched markers just toggle; acceptable). Never splits a UTF-8 sequence. */
```

**Details:**
- Layout per source line: get kind, then wrap the line's spans (measure each span
  with its font: normal, bold, italic, code — all `RUSSIAN_CHARSET`). `Line`
  stores the style at its start so painting can re-run `md::spans` on the line's
  byte range. `spans` output buffer: stack `[Span; 64]`; lines with more spans are
  processed in pieces.
- `_` inside a word (e.g. `snake_case`) is not an italic marker: require a
  non-alphanumeric ASCII byte (or start/end) on the outer side. Bytes ≥ 0x80
  (Cyrillic) count as alphanumeric for this rule.
- Rendering: headings bold (H1/H2 at +2 pt — create at most one extra font);
  bullets drawn as `•` (U+2022 = 0x95 in CP1251, present in Win98 Tahoma/Arial)
  with hanging indent; numbered lists keep their number; quote = gray bar + gray
  text; rule = 1 px gray line; code lines grouped into one cream box with
  `Courier New`; inline code in `Courier New` on cream.
- Only assistant messages get markdown; user messages are drawn raw.
- Thinking header `[+] Thinking…` while streaming with no content yet, then
  `[+] Thought (<n> chars)` (`n` = `utf8::char_count`). Click on the header
  (`WM_LBUTTONDOWN` + `hit_message` + line kind check) toggles `think_open` and
  relayouts that message. Cursor `IDC_HAND` doesn't exist on Win98 — use `IDC_ARROW`.

**Test cases:** every `line` kind; fences toggling; `spans` for `a **b** c`,
`` `x` ``, `**unterminated`, `_it_`, `snake_case` (no italic), `**жирный**`,
`_курсив_`, bold continuing across lines via `start_style`; `out` too small
(returns partial count, no panic); random byte soup never panics.

**Acceptance:** `make test && make && make check && make e2e` (LONG case renders
markdown; heap peak still < 1.5 MB). EXE still ≤ 64 KB.

---

## Step 9 — Clipboard + context menu

**Details:** right-click on a message → popup menu with `Copy message` and
`Copy whole chat` (messages separated by `You:` / `Assistant:` headers).
Edit→Copy last reply (Ctrl+Shift+C) copies the newest assistant message.
Clipboard: UTF-8 → **CP1251** (`cp1251::from_utf8` in a loop), `\n` → `\r\n`,
`GlobalAlloc(GMEM_MOVEABLE)` sized exactly (count first), `SetClipboardData(CF_TEXT)`,
**plus** `SetClipboardData(CF_LOCALE)` with a `GlobalAlloc`'d LCID `0x0419`
(Russian) so other programs interpret the bytes as CP1251 even on a non-Russian
system. Never `CF_UNICODETEXT`. If `SetClipboardData` fails, `GlobalFree` the handle.

**Acceptance:** `make test && make && make check && make e2e`. Under Wine, verify
with `xclip -o -selection clipboard` after a scripted copy if feasible (optional;
note the result).

---

## Step 10 — Chat persistence + sidebar

**Details:**
- Folder `chats\` next to the EXE (`CreateDirectoryA`). After every completed
  reply (WM_NET_DONE with OK or cancel) save the conversation with `conv.save`
  (UTF-8) to `chats\YYYYMMDD-HHMMSS.txt` (name fixed at the first save of a
  conversation, from `GetLocalTime`). File names stay ASCII.
- Sidebar (toggle with View→Sidebar, persisted as `sidebar=`): 170 px wide on the
  left: `New chat` button + `LISTBOX` (`LBS_NOTIFY`, `RUSSIAN_CHARSET` font)
  listing saved chats newest first (`FindFirstFileA("chats\\*.txt")`, sort names
  descending, display the title read from the file's first `@user` block — read
  only the first 2 KB — converted UTF-8 → CP1251). Selecting an item loads it
  (refuse while busy). Right-click / Delete key on an item → confirm → `DeleteFileA`.
- Keep the list small: store only file name + title (≤ 48 bytes, UTF-8-safe cut)
  per item in a fixed-capacity array; list at most the newest 200 chats.
- Extend autotest: after success, the chat file must exist in `build/e2e/chats/`;
  add e2e checks that a `.txt` file containing `@assistant` exists, and that the
  `CYRILLIC` case's file contains the UTF-8 sentence `Ўсё добра`.

**Acceptance:** `make test && make && make check && make e2e`.

---

## Step 11 — Hardening, memory audit, README, Win98 VM checklist

**Details:**
1. Audit every `Create*`/`Select*`/`Get*DC` for a matching release (prefer RAII
   guards); every allocation path for failure handling: add a test-only INI
   option `debug_failalloc=N` (global allocator returns null on the N-th
   allocation) and run e2e with a few values — the app must show an error, not
   crash. Remember: a failed *infallible* `alloc` call (a `Vec::push` without
   reservation) aborts — those are the bugs this finds.
2. Review every remaining `unsafe` block's `// SAFETY:` comment, and grep for
   `as usize`/`as u16`/`as i16` casts on values that can be negative or large.
3. Long-chat test: e2e runs 5 consecutive `LONG` prompts in one process
   (`/autotest:` accepts multiple prompts separated by `||`) — `HEAP_PEAK` < 4 MB.
4. Size pass: `make size-report`, remove dead code and accidental generic
   bloat (look for duplicated monomorphizations, `core::fmt` symbols — there must
   be none); confirm ≤ 64 KB (goal 48 KB). Report the final size and import count.
5. `README.md`: what it is, screenshot description, build steps (rustup nightly,
   MinGW, `make`), running `llama-server --host 0.0.0.0 --port 8080 -m model.gguf`,
   INI reference, keyboard shortcuts, language support (Russian/Ukrainian/
   Belarusian via CP1251; how to enable Cyrillic on an English Win98 —
   "Multilanguage Support" in Add/Remove Programs → Windows Setup, plus a keyboard
   layout in Control Panel → Keyboard), known limitations (no TLS, CP1251 only —
   other scripts and emoji show as `?`).
6. Add the **manual Win98 test checklist** below to README and ask the user to
   run it (agents cannot run a real Win98).

**Manual Win98 checklist (for the human):**
- VM: 86Box/PCem — **minimum machine**: 486DX-66, 24 MB RAM, VGA 640×480×16
  colors; comfort: Pentium MMX 233 or Pentium II 300, 32 MB RAM — or
  `qemu-system-i386 -cpu pentium2 -m 32 -vga cirrus -hda win98.img`. With QEMU
  user networking, the Linux host is `10.0.2.2` → run llama-server with
  `--host 0.0.0.0`. Transfer the EXE on an ISO: `genisoimage -o w.iso build/winllm98.exe`.
- [ ] Starts on Win98 SE without "requires a newer version of Windows", missing-DLL
      or "illegal operation" errors
- [ ] 1024×768 at 256 colors: readable, bubbles visible
- [ ] 640×480 at 16 colors (minimum): window, dialogs, composer fit; all text readable
- [ ] Minimum machine (486DX-66, 24 MB): starts, streams, scrolls without swapping storms
- [ ] Over Dial-Up Networking (PPP, or a throttled link ≈ 28.8k): long chat sends, streams, Stop works
- [ ] Settings → Test connection shows the model name
- [ ] Streaming is smooth, UI responsive (move/resize window while generating)
- [ ] Stop works mid-stream; Esc works
- [ ] Kill llama-server mid-stream → error message, app keeps working
- [ ] Wrong host → error within ~5 s, no hang
- [ ] 30-turn conversation: scrolling stays fast; System Monitor memory stays flat-ish
- [ ] Russian Win98 (or English + Multilanguage Support): a reply in Russian,
      Ukrainian (Ґ Є І Ї) and Belarusian (Ў) renders correctly in the chat, title
      bar and sidebar
- [ ] Typing Cyrillic in the composer with RU/UK/BE keyboard layout works and the
      model receives the right text
- [ ] Copy reply → paste in Notepad and WordPad (CRLF, Cyrillic intact)
- [ ] Close and reopen: chats listed in sidebar (Cyrillic titles) and load correctly

**Acceptance:** all automated checks green; README written; checklist handed to user.

---

## Appendix A — `tools/win98_imports.txt` (initial allowlist)

All of these exist on Windows 98 (most since Windows 95). Format `DLL!Function`,
one per line. Atomics compile to `lock`-prefixed instructions, so the
`Interlocked*` imports are normally unused; they stay allowed.

```
KERNEL32!CloseHandle
KERNEL32!CreateDirectoryA
KERNEL32!CreateFileA
KERNEL32!CreateThread
KERNEL32!DeleteCriticalSection
KERNEL32!DeleteFileA
KERNEL32!EnterCriticalSection
KERNEL32!ExitProcess
KERNEL32!FindClose
KERNEL32!FindFirstFileA
KERNEL32!FindNextFileA
KERNEL32!GetCommandLineA
KERNEL32!GetFileSize
KERNEL32!GetLastError
KERNEL32!GetLocalTime
KERNEL32!GetModuleFileNameA
KERNEL32!GetModuleHandleA
KERNEL32!GetPrivateProfileIntA
KERNEL32!GetPrivateProfileStringA
KERNEL32!GetProcessHeap
KERNEL32!GetStartupInfoA
KERNEL32!GetTickCount
KERNEL32!GlobalAlloc
KERNEL32!GlobalFree
KERNEL32!GlobalLock
KERNEL32!GlobalUnlock
KERNEL32!HeapAlloc
KERNEL32!HeapFree
KERNEL32!HeapReAlloc
KERNEL32!InitializeCriticalSection
KERNEL32!InterlockedDecrement
KERNEL32!InterlockedExchange
KERNEL32!InterlockedIncrement
KERNEL32!LeaveCriticalSection
KERNEL32!ReadFile
KERNEL32!SetFilePointer
KERNEL32!Sleep
KERNEL32!WaitForSingleObject
KERNEL32!WriteFile
KERNEL32!WritePrivateProfileStringA
KERNEL32!lstrlenA
USER32!AppendMenuA
USER32!BeginPaint
USER32!CallWindowProcA
USER32!CheckMenuItem
USER32!ClientToScreen
USER32!CloseClipboard
USER32!CreatePopupMenu
USER32!CreateWindowExA
USER32!DefWindowProcA
USER32!DestroyMenu
USER32!DestroyWindow
USER32!DialogBoxParamA
USER32!DispatchMessageA
USER32!DrawTextA
USER32!EmptyClipboard
USER32!EnableMenuItem
USER32!EnableWindow
USER32!EndDialog
USER32!EndPaint
USER32!FillRect
USER32!FrameRect
USER32!GetClientRect
USER32!GetCursorPos
USER32!GetDC
USER32!GetDlgItem
USER32!GetDlgItemInt
USER32!GetDlgItemTextA
USER32!GetFocus
USER32!GetKeyState
USER32!GetMenu
USER32!GetMessageA
USER32!GetParent
USER32!GetScrollInfo
USER32!GetSysColor
USER32!GetSysColorBrush
USER32!GetWindowLongA
USER32!GetWindowRect
USER32!GetWindowTextA
USER32!GetWindowTextLengthA
USER32!InvalidateRect
USER32!IsDialogMessageA
USER32!KillTimer
USER32!LoadAcceleratorsA
USER32!LoadCursorA
USER32!LoadIconA
USER32!LoadMenuA
USER32!MessageBoxA
USER32!MoveWindow
USER32!OpenClipboard
USER32!PostMessageA
USER32!PostQuitMessage
USER32!RegisterClassA
USER32!ReleaseCapture
USER32!ReleaseDC
USER32!ScreenToClient
USER32!ScrollWindowEx
USER32!SendDlgItemMessageA
USER32!SendMessageA
USER32!SetCapture
USER32!SetClipboardData
USER32!SetCursor
USER32!SetDlgItemInt
USER32!SetDlgItemTextA
USER32!SetFocus
USER32!SetScrollInfo
USER32!SetTimer
USER32!SetWindowLongA
USER32!SetWindowPos
USER32!SetWindowTextA
USER32!ShowWindow
USER32!SystemParametersInfoA
USER32!TrackPopupMenu
USER32!TranslateAcceleratorA
USER32!TranslateMessage
USER32!UpdateWindow
GDI32!BitBlt
GDI32!CreateCompatibleBitmap
GDI32!CreateCompatibleDC
GDI32!CreateFontA
GDI32!CreateFontIndirectA
GDI32!CreatePen
GDI32!CreateSolidBrush
GDI32!DeleteDC
GDI32!DeleteObject
GDI32!ExtTextOutA
GDI32!GetDeviceCaps
GDI32!GetStockObject
GDI32!GetTextExtentExPointA
GDI32!GetTextExtentPoint32A
GDI32!GetTextMetricsA
GDI32!LineTo
GDI32!MoveToEx
GDI32!Rectangle
GDI32!RoundRect
GDI32!SelectObject
GDI32!SetBkColor
GDI32!SetBkMode
GDI32!SetTextColor
GDI32!TextOutA
WSOCK32!WSACleanup
WSOCK32!WSAGetLastError
WSOCK32!WSAStartup
WSOCK32!closesocket
WSOCK32!connect
WSOCK32!gethostbyname
WSOCK32!htons
WSOCK32!inet_addr
WSOCK32!ioctlsocket
WSOCK32!recv
WSOCK32!select
WSOCK32!send
WSOCK32!setsockopt
WSOCK32!shutdown
WSOCK32!socket
```

Explicitly forbidden (do not add): anything from `ws2_32`, `msvcrt`, `ucrtbase`,
`api-ms-win-*`, `uxtheme`, `gdiplus`, `shlwapi`, `comctl32` (not needed), every
`...W` function (`ExtTextOutW`, `CreateFontIndirectW`, `DrawTextW`, `MessageBoxW`,
...), `MultiByteToWideChar`/`WideCharToMultiByte` (we use our own CP1251 table),
`GetTickCount64`, `getaddrinfo`, `SetWindowLongPtrA`, `GetFileSizeEx`,
`SetFilePointerEx`, `InitializeCriticalSectionAndSpinCount`, `AttachConsole`,
`GetModuleHandleExA`, `AddVectoredExceptionHandler`, `SetThreadStackGuarantee`,
`TlsAlloc`-family (no TLS), `__WSAFDIsSet` (scan `fd_set` ourselves).

---

## Open questions
(Agents: write blockers here — problem, what you tried, exact error output.)

## Progress log
(Agents: one line per finished step — `YYYY-MM-DD stepN exe=<bytes> notes`.)
