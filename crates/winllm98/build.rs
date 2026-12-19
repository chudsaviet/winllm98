//! Compiles the .rc with windres and emits the Win98-specific linker args.
//! Runs on the host at build time (std is fine here; hard rules apply to src/).

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let out_dir = env::var("OUT_DIR").expect("OUT_DIR set by cargo");
    let res = PathBuf::from(&out_dir).join("res.o");
    println!("cargo:rerun-if-changed=res/winllm98.rc");
    println!("cargo:rerun-if-changed=res/resource.h");

    let status = Command::new("i686-w64-mingw32-windres")
        .args(["-O", "coff", "res/winllm98.rc", "-o"])
        .arg(&res)
        .status()
        .expect("run i686-w64-mingw32-windres (install binutils-mingw-w64-i686)");
    assert!(
        status.success(),
        "windres failed on res/winllm98.rc (exit {:?})",
        status.code()
    );

    // Order matters: the resource object first, then the flags, then the DLLs.
    let res_path = res.as_os_str().to_str().expect("OUT_DIR is UTF-8 on all hosts we support");
    for arg in [
        res_path,
        "-nostdlib",
        "-nostartfiles",
        "-mwindows",
        "-Wl,-e,_WinMainCRTStartup",
        "-Wl,--subsystem,windows:4.0",
        "-Wl,--major-os-version,4",
        "-Wl,--minor-os-version,0",
        "-Wl,--major-subsystem-version,4",
        "-Wl,--minor-subsystem-version,0",
        "-Wl,--gc-sections",
        "-Wl,--disable-dynamicbase",
        "-Wl,--disable-nxcompat",
        "-lwsock32",
        "-lgdi32",
        "-luser32",
        "-lkernel32",
        // -lgcc is deliberately not linked: compiler_builtins (feature
        // compiler-builtins-mem) provides memcpy/memset/memmove/memcmp,
        // 64-bit division and ___chkstk_ms. Add it back only if the link
        // reports a helper it does not.
    ] {
        println!("cargo:rustc-link-arg-bins={arg}");
    }
}
