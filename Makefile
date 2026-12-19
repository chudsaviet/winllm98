TARGET  := i486-win98-windows-gnu
CARGO   ?= cargo
ZFLAGS  := -Zbuild-std=core,alloc -Zbuild-std-features=compiler-builtins-mem
PANIC   := -Zunstable-options -Cpanic=immediate-abort -Cforce-unwind-tables=no
EXE     := build/winllm98.exe
OBJDUMP ?= i686-w64-mingw32-objdump

all: $(EXE)
$(EXE): FORCE
	RUSTFLAGS="$(PANIC)" $(CARGO) build -p winllm98 --release --target $(TARGET).json $(ZFLAGS)
	mkdir -p build && cp target/$(TARGET)/release/winllm98.exe $@
# Install the toolchain (Debian/Ubuntu). Run as your normal user; asks for sudo.
setup:
	bash tools/setup.sh
# Pin rust-toolchain.toml to the newest nightly that has rust-src + clippy.
update-rust-nightly:
	bash tools/update_nightly.sh
test:
	$(CARGO) test -p llmcore
	$(CARGO) clippy -p llmcore --all-targets -- -D warnings
	RUSTFLAGS="$(PANIC)" $(CARGO) clippy -p winllm98 --target $(TARGET).json $(ZFLAGS) -- -D warnings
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
.PHONY: all setup update-rust-nightly test check e2e size-report clean FORCE
