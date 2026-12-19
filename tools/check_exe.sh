#!/usr/bin/env bash
# check_exe.sh — verify a built EXE is safe for Windows 98 on an i486.
#
# Checks (any failure => exit 1 with the reason printed):
#   1. imported DLLs are only KERNEL32/USER32/GDI32/WSOCK32/COMDLG32
#      (this also catches msvcrt.dll, libgcc_s*.dll, ucrtbase, ...);
#   2. every imported function is listed in tools/win98_imports.txt as
#      DLL!Name (DLL part case-insensitive, name exact). Wine implements
#      newer APIs, so this allowlist is the only safety net against
#      functions that do not exist on Win98. Ordinal-only imports fail.
#   3. PE header: Subsystem == 2 (Windows GUI), MajorSubsystemVersion == 4,
#      MajorOSystemVersion <= 4 — otherwise Win98 refuses to start the EXE.
#   4. disassembly: only i486 integer instructions — no x87 (486SX has no
#      FPU), no MMX/SSE registers, no cmov/cmpxchg8b/rdtsc/cpuid/... (P5+).
#   5. file size <= 65536 bytes (64 KB stripped).
#
# Usage: OBJDUMP=i686-w64-mingw32-objdump tools/check_exe.sh build/winllm98.exe

set -u

OBJDUMP=${OBJDUMP:-i686-w64-mingw32-objdump}
EXE=${1:-build/winllm98.exe}
ALLOW=tools/win98_imports.txt

die() { echo "check_exe: FAIL: $*" >&2; exit 1; }

[ -f "$EXE" ] || die "no such file: $EXE (run make first)"
[ -f "$ALLOW" ] || die "no such file: $ALLOW"
command -v "$OBJDUMP" >/dev/null 2>&1 || die "objdump not found: $OBJDUMP"

TMP=$(mktemp -d) || die "mktemp failed"
trap 'rm -rf "$TMP"' EXIT

"$OBJDUMP" -p "$EXE" > "$TMP/pe" || die "objdump -p failed on $EXE"
"$OBJDUMP" -d --no-show-raw-insn "$EXE" > "$TMP/dis" \
    || "$OBJDUMP" -d "$EXE" > "$TMP/dis" || die "objdump -d failed on $EXE"

# ------------------------------------------------------------------ 1. DLLs
bad=0
while IFS= read -r dll; do
    d=$(printf '%s' "$dll" | tr '[:lower:]' '[:upper:]')
    case "$d" in
    KERNEL32.DLL | USER32.DLL | GDI32.DLL | WSOCK32.DLL | COMDLG32.DLL) ;;
    *)
        echo "check_exe: FAIL: DLL not allowed on Win98: $dll" >&2
        bad=1
        ;;
    esac
done < <(grep -E '^[[:space:]]*DLL Name:' "$TMP/pe" | sed 's/.*DLL Name:[[:space:]]*//')
[ "$bad" -eq 0 ] || exit 1

# ----------------------------------------------------------------- 2. imports
# Import thunks in objdump -p:
#   DLL Name: KERNEL32.dll
#   000030b8  <none>  0171  ExitProcess        <- name import ($2 = <none>)
#   000030bc  0012  0000  <none>               <- ordinal import ($2 = hex)
awk '
    /^The Import Tables/ { inimp = 1; next }
    inimp && /^[A-Z]/   { inimp = 0 }
    inimp && /DLL Name:/ {
        dll = $NF; sub(/\.dll$/, "", dll); next
    }
    inimp && /<none>/ {
        if ($2 != "<none>") { print "ORDINAL\t" dll; next }
        print dll "\t" $4
    }
' "$TMP/pe" > "$TMP/imports"

if grep -q '^ORDINAL' "$TMP/imports"; then
    die "ordinal-only import(s) found (name imports only, see $TMP/imports)"
fi

awk -F '\t' '
    NR == FNR {
        # allowlist lines: DLL!Name (skip blank lines)
        if ($0 !~ /^[[:space:]]*$/) {
            n = index($0, "!")
            key = toupper(substr($0, 1, n - 1)) "\t" substr($0, n + 1)
            seen[key] = 1
        }
        next
    }
    {
        key = toupper($1) "\t" $2   # DLL case-insensitive, name exact
        if (!(key in seen)) {
            print "check_exe: FAIL: import not in tools/win98_imports.txt: " $1 "!" $2 > "/dev/stderr"
            bad = 1
        }
    }
    END { exit bad }
' "$ALLOW" "$TMP/imports" || exit 1

# ------------------------------------------------------------- 3. PE header
# Values are hex; normalize to decimal (Subsystem prints as 00000002).
getpe() { sed -n "s/^[[:space:]]*$1[[:space:]]\{1,\}\([0-9a-fA-F]*\).*/\1/p" "$TMP/pe" | head -1; }
subsys=$(getpe Subsystem)
msv=$(getpe MajorSubsystemVersion)
mos=$(getpe MajorOSystemVersion)
[ -n "$subsys" ] && [ -n "$msv" ] && [ -n "$mos" ] \
    || die "PE header fields missing from objdump output (not a PE?)"
subsys=$((16#$subsys)); msv=$((16#$msv)); mos=$((16#$mos))
[ "$subsys" -eq 2 ] || die "PE Subsystem is $subsys, expected 2 (Windows GUI)"
[ "$msv" -eq 4 ] || die "PE MajorSubsystemVersion is $msv, expected 4 (Win9x)"
[ "$mos" -le 4 ] || die "PE MajorOSystemVersion is $mos, must be <= 4 (Win9x)"

# ------------------------------------------------------------- 4. opcodes
# Minimum CPU is the i486 (the Windows 98 minimum), possibly a 486SX with
# no FPU. Forbidden: anything newer than the 486 integer ISA, and every
# x87 instruction (we use no floats; the target is soft-float).
#   cmov*/fcmov*/fcomi*/fucomi* (P6), cmpxchg8b/rdtsc/rdmsr/wrmsr (Pentium),
#   cpuid (missing on early 486s), sysenter/sysexit (P2), any MMX/SSE.
#   ud2 is allowed: it is the abort trap, and 0F 0B is #UD on a 486 too.
# Only real disassembly lines (start with an address) are checked, so the
# "file format pei-i386" header and symbol names cannot false-positive.
badops=$(awk '/^[[:space:]]*[0-9a-f]+:/ {
        m = $2; if (m ~ /^(lock|rep|repz|repnz|repe|repne|data16|addr16|cs|ds|es|fs|gs|ss)$/) m = $3
        if (m ~ /^(cmov|cmpxchg8b|rdtsc|rdpmc|rdmsr|wrmsr|cpuid|sysenter|sysexit|emms|femms)/ ||
            m ~ /^(f[a-z0-9]*|wait)$/ ||
            $0 ~ /%(x|y|z)mm[0-9]/ || $0 ~ /%mm[0-7]/ || $0 ~ /%st/)
            print NR ": " $0
    }' "$TMP/dis" | head -10)
if [ -n "$badops" ]; then
    echo "check_exe: FAIL: instructions unavailable on an i486 / 486SX" >&2
    echo "  (P5/P6 opcodes, x87, MMX or SSE):" >&2
    echo "$badops" >&2
    exit 1
fi

# ----------------------------------------------------------------- 5. size
size=$(wc -c < "$EXE")
if [ "$size" -gt 65536 ]; then
    die "EXE is $size bytes, exceeds the 65536-byte (64 KB) limit"
fi

nimp=$(wc -l < "$TMP/imports")
echo "check_exe: OK ($size bytes, $nimp imports)"
