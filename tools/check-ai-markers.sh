#!/usr/bin/env bash
# Rejects AI tool authorship markers in commits. The single source of truth for
# both the local commit-msg hook (.githooks/commit-msg) and the CI step
# "No AI authorship markers" (.github/workflows/check.yml, via tools/check.py).
#
# Adapted from the Sail and Dive repositories. Patterns mirror Chelis-Lang/chelis
# scripts/check_commit_message.py, plus explicit noreply addresses.
#
# Usage:
#   check-ai-markers.sh message <file>        check one commit message file
#   check-ai-markers.sh range <base> <head>   check every commit in base..head
#   check-ai-markers.sh all <head>            check every commit reachable from head
set -euo pipefail

TOKENS='claude|anthropic|kiro|openai|codex|chatgpt|copilot|gemini|cursor|aider|windsurf|devin'
# Word boundaries written portably (BSD and GNU grep -E).
WB_L='(^|[^[:alnum:]])'
WB_R='([^[:alnum:]]|$)'
MSG_PATTERNS=(
  "^[[:space:]]*(co-)?authored-by:.*(${TOKENS})${WB_R}"
  # Generic role words describe the author name, not a human mailbox TLD.
  # Branded tool/provider names below still inspect the entire trailer.
  "^[[:space:]]*(co-)?authored-by:([[:space:]]*|[^<]*[^[:alnum:]])(ai|llm|assistant)${WB_R}"
  "^[[:space:]]*(🤖[[:space:]]*)?generated (with|by).*((${TOKENS})|gpt-[0-9]+|${WB_L}ai${WB_R}|${WB_L}llm${WB_R})"
)
IDENTITY_PATTERN="${WB_L}(${TOKENS})${WB_R}|^${WB_L}(ai|llm|assistant)[[:space:]]*<"
# matches <pattern> <text>: 0 on a match, 1 on none. grep reads a here-string
# rather than a pipe, so an early match in a long text cannot be lost to
# SIGPIPE under pipefail; any other grep status (a bad pattern) is fatal.
matches() {
  local s=0
  grep -qiE -- "$1" <<<"$2" || s=$?
  [ "$s" -le 1 ] || { echo "FAIL: grep could not check pattern: $1 (status $s)" >&2; exit 2; }
  return "$s"
}

# check_text <label> <text>: prints offending patterns, returns 1 on a match.
check_message() {
  local label="$1" text="$2" found=0 pat
  for pat in "${MSG_PATTERNS[@]}"; do
    if matches "$pat" "$text"; then
      echo "FAIL: ${label}: message matches: ${pat}" >&2
      found=1
    fi
  done
  return "$found"
}

check_commit() {
  local sha="$1" found=0 who
  check_message "$sha" "$(git log -1 --format=%B "$sha")" || found=1
  for who in "$(git log -1 --format='%an <%ae>' "$sha")" "$(git log -1 --format='%cn <%ce>' "$sha")"; do
    check_identity "$sha" "$who" || found=1
  done
  return "$found"
}

# check_identity <label> <name <email>>: rejects coding-agent identities.
check_identity() {
  if matches "$IDENTITY_PATTERN" "$2"; then
    echo "FAIL: ${1}: coding-agent identity: ${2}" >&2
    return 1
  fi
}

check_revs() {
  local found=0 sha count=0 revisions
  revisions="$(git rev-list "$@")" || return 2
  while read -r sha; do
    [ -n "$sha" ] || continue
    count=$((count + 1))
    check_commit "$sha" || found=1
  done <<<"$revisions"
  if [ "$found" -ne 0 ]; then
    echo "Remove coding-agent attribution from the flagged commits." >&2
    return 1
  fi
  echo "All ${count} commit(s) clean."
}

case "${1:-}" in
  message)
    [ $# -eq 2 ] || { echo "usage: $0 message <file>" >&2; exit 2; }
    # Ignore git's comment lines (the commented diff in verbose mode, etc.).
    # grep exits 1 when every line is a comment; any other failure is fatal.
    text="$(grep -v '^#' -- "$2")" || [ $? -eq 1 ] || { echo "FAIL: cannot read $2" >&2; exit 2; }
    if ! check_message "commit message" "$text"; then
      echo "Remove AI tool attribution lines from the commit message." >&2
      exit 1
    fi
    # Check the identities Git will put on this commit.
    for var in GIT_AUTHOR_IDENT GIT_COMMITTER_IDENT; do
      ident="$(git var "$var" | sed -E 's/ [0-9]+ [-+][0-9]{4}$//')" || exit 2
      check_identity "$var" "$ident" || exit 1
    done
    ;;
  range)
    [ $# -eq 3 ] || { echo "usage: $0 range <base> <head>" >&2; exit 2; }
    check_revs "$2..$3"
    ;;
  all)
    [ $# -eq 2 ] || { echo "usage: $0 all <head>" >&2; exit 2; }
    check_revs "$2"
    ;;
  *)
    echo "usage: $0 {message <file>|range <base> <head>|all <head>}" >&2
    exit 2
    ;;
esac
