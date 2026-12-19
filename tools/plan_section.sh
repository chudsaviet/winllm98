#!/usr/bin/env bash
# tools/plan_section.sh — print one section of PLAN.md, to keep agent context small.
#
#   tools/plan_section.sh 5          # "## Step 5 — ..." up to the next "## " heading
#   tools/plan_section.sh design     # "## Visual design ..."
#   tools/plan_section.sh arch       # "## Architecture overview"
#   tools/plan_section.sh appendix   # "## Appendix A ..." (import allowlist)
#   tools/plan_section.sh open       # "## Open questions" + "## Progress log"
#   tools/plan_section.sh list       # step checklist at the top
set -euo pipefail
plan="$(dirname "$0")/../PLAN.md"
[ $# -eq 1 ] || { sed -n '3,9p' "$0" | sed 's/^# \{0,1\}//'; exit 2; }

case "$1" in
    list)     sed -n '/^- \[[ x]\] Step/p' "$plan"; exit 0 ;;
    design)   pat='^## Visual design' ;;
    arch)     pat='^## Architecture overview' ;;
    appendix) pat='^## Appendix A' ;;
    open)     sed -n '/^## Open questions/,$p' "$plan"; exit 0 ;;
    *[!0-9]*|'') echo "unknown section: $1" >&2; exit 2 ;;
    *)        pat="^## Step $1 " ;;
esac

out=$(awk -v pat="$pat" '
    $0 ~ pat         { on = 1; print; next }
    on && /^## /     { exit }
    on               { print }
' "$plan")
[ -n "$out" ] || { echo "section not found: $1" >&2; exit 1; }
printf '%s\n' "$out"
