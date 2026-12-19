#!/usr/bin/env bash
# lint.sh — grep the shipped sources (crates/*/src) for constructs forbidden
# by AGENTS.md hard rules. Prints `file:line: reason` for every violation
# and exits 1 if any were found.
#
#   rule 1: no std, no floating point
#   rule 2: no core::fmt (format!/write!/print!/dbg!/{:?}/Debug/to_string)
#   rule 3: no unwrap()/expect() (panic = abort on Win98)
#   rule 4: text is bytes — no String
#   rule 8: no `static mut`, FFI only in sys.rs
#   rule 9: no Box::new([...]) (stack-first allocation)
#   rule 10: no thread_local! (no TLS on this target)

set -u

VIOLENT=0

# check PATTERN REASON — grep every file under crates/*/src.
check() {
    local pat=$1 reason=$2 f l
    for f in crates/llmcore/src/*.rs crates/winllm98/src/*.rs; do
        [ -f "$f" ] || continue
        while IFS= read -r l; do
            echo "$f:${l%%:*}: $reason"
            VIOLENT=$((VIOLENT + 1))
        done < <(grep -nE "$pat" "$f" 2>/dev/null)
    done
}

check '\bf32\b|\bf64\b'                 'no floating point anywhere (rule 1)'
check 'format!'                         'core::fmt format! (rule 2)'
check 'write!'                          'core::fmt write! (rule 2)'
check 'writeln!'                        'core::fmt writeln! (rule 2)'
check 'print!'                          'core::fmt print!/println!/eprintln! (rule 2)'
check 'dbg!'                            'core::fmt dbg! (rule 2)'
check '\{:\?\}'                         'Debug format spec (rule 2)'
check 'derive\([^)]*Debug'              'Debug derive (rule 2)'
check '\.unwrap\(\)'                    'unwrap() — panics must be unreachable (rule 3)'
check '\.expect\('                      'expect() — panics must be unreachable (rule 3)'
check '\bstd::'                         'std (rule 1: no_std everywhere)'
check 'extern crate std'                'std (rule 1: no_std everywhere)'
check 'static mut'                      'static mut (rule 8: use UiCell/Atomics)'
check 'thread_local!'                   'thread_local! (rule 10: no TLS)'
check 'to_string\('                     'to_string() drags in core::fmt (rule 2)'
check '\bString\b'                      'String — text is bytes, never str (rule 4)'
check 'Box::new\(\['                    'Box::new([...]) builds on the stack first (rule 9)'

# FFI *declaration blocks* (`extern "system" { ... }`) belong in sys.rs only
# (rule 8). `extern "system" fn` (an ABI, e.g. the window proc) is fine
# anywhere.
badffi=$(grep -rnE 'extern "system"[[:space:]]*\{' crates/llmcore/src crates/winllm98/src \
    | grep -v '^crates/winllm98/src/sys\.rs:')
if [ -n "$badffi" ]; then
    while IFS= read -r l; do
        fl=${l%%:*}
        ln=${l#*:}; ln=${ln%%:*}
        echo "$fl:$ln: FFI declarations only allowed in crates/winllm98/src/sys.rs (rule 8)"
        VIOLENT=$((VIOLENT + 1))
    done <<< "$badffi"
fi

# llmcore must be no_std and forbid unsafe (rule 5).
LIB=crates/llmcore/src/lib.rs
if [ -f "$LIB" ]; then
    grep -q '#!\[forbid(unsafe_code)\]' "$LIB" \
        || { echo "$LIB:1: missing #![forbid(unsafe_code)] (rule 5)"; VIOLENT=$((VIOLENT + 1)); }
    if ! grep -qE '#!\[(cfg_attr\(not\(test\), no_std\)|no_std)\]' "$LIB"; then
        echo "$LIB:1: missing #![no_std] or #![cfg_attr(not(test), no_std)] (rule 5)"
        VIOLENT=$((VIOLENT + 1))
    fi
fi

if [ "$VIOLENT" -gt 0 ]; then
    echo "lint: FAIL: $VIOLENT violation(s)" >&2
    exit 1
fi
echo "lint: OK"
