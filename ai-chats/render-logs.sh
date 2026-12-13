#!/usr/bin/env bash
# Renders Claude Code session logs (.jsonl) as plain Markdown chat logs.
# Keeps only user prompts and Claude's text replies. Drops tool calls, tool
# results, thinking, attachments, system entries and sidechains, then redacts
# secrets, emails, home directories and base64 blobs.
#
# Usage: ./render-logs.sh <file.jsonl | directory> [output-dir]
# Output: <output-dir>/<session-id>.md (default output-dir: next to each input)
set -euo pipefail

if [[ $# -lt 1 || $# -gt 2 ]]; then
  echo "usage: $0 <file.jsonl | directory> [output-dir]" >&2
  exit 1
fi
command -v jq >/dev/null || { echo "error: jq is not installed" >&2; exit 1; }

input=$1
out_dir=${2:-}

read -r -d '' JQ_PROGRAM <<'JQ' || true
def redact:
  gsub("-----BEGIN [A-Z ]*PRIVATE KEY-----[\\s\\S]*?-----END [A-Z ]*PRIVATE KEY-----"; "[REDACTED PRIVATE KEY]")
  | gsub("data:[a-zA-Z0-9.+/-]+;base64,[A-Za-z0-9+/=]+"; "[REDACTED BASE64 DATA]")
  | gsub("(sk-ant-|sk-|ghp_|gho_|ghs_|github_pat_|xox[abpors]-|AKIA)[A-Za-z0-9_\\-]{10,}"; "[REDACTED TOKEN]")
  | gsub("(?i)(?<k>api[_-]?key|secret|password|passwd|token)(?<s>\\s*[:=]\\s*)[\"']?[^\\s\"']{6,}[\"']?"; "\(.k)\(.s)[REDACTED]")
  | gsub("[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\\.[A-Za-z]{2,}"; "[REDACTED EMAIL]")
  | gsub("/(Users|home)/[^/\\s'\"`]+"; "~")
  | gsub("[A-Za-z0-9+/]{120,}={0,2}"; "[REDACTED BASE64 DATA]");

def strip_internal:
  gsub("<(system-reminder|command-[a-z-]+|local-command-[a-z-]+|ide_[a-z_]+|user-prompt-submit-hook)>[\\s\\S]*?</[a-z_-]+>"; "")
  | gsub("^\\s+|\\s+$"; "");

def user_text:
  if (.message.content | type) == "string" then .message.content
  else [ .message.content[]
         | if .type == "text" then .text
           elif .type == "image" then "[image omitted]"
           elif .type == "document" then "[document omitted]"
           else empty end ] | join("\n\n")
  end;

def assistant_text:
  [ .message.content[]? | select(.type == "text") | .text ] | join("\n\n");

def is_tool_result:
  (.message.content | type) == "array"
  and any(.message.content[]; .type == "tool_result");

def entry:
  if .type == "user" and .isSidechain != true and .isMeta != true and (is_tool_result | not)
  then {who: "User", ts: .timestamp, text: (user_text | strip_internal | redact)}
  elif .type == "assistant" and .isSidechain != true
  then {who: "Claude", ts: .timestamp, text: (assistant_text | strip_internal | redact)}
  else empty end
  | select(.text != "");

# Consecutive entries from the same speaker merge into one message.
def merge:
  reduce .[] as $e ([];
    if length > 0 and .[-1].who == $e.who
    then .[-1].text += "\n\n" + $e.text
    else . + [$e] end);

[ .[] | select(.type == "ai-title") | .aiTitle ] as $titles
| ([ .[] | entry ] | merge) as $msgs
| "# " + (($titles | last) // "Chat log" | redact) + "\n\n"
  + "Session: `" + (([ .[] | .sessionId? // empty ] | first) // "unknown") + "`\n"
  + (if ($msgs | length) > 0 then "Started: " + ($msgs[0].ts // "unknown") + "\n" else "" end)
  + ( $msgs | map("\n---\n\n## " + .who
                  + (if .ts then " · " + .ts[0:19] + "Z" else "" end)
                  + "\n\n" + .text + "\n") | join("") )
JQ

render() {
  local src=$1 dest_dir name dest
  dest_dir=${out_dir:-$(dirname "$src")}
  mkdir -p "$dest_dir"
  name=$(basename "$src" .jsonl)
  dest="$dest_dir/$name.md"
  jq -rs "$JQ_PROGRAM" "$src" > "$dest"
  echo "$src -> $dest"
}

if [[ -d $input ]]; then
  shopt -s nullglob
  files=("$input"/*.jsonl)
  [[ ${#files[@]} -gt 0 ]] || { echo "error: no .jsonl files in $input" >&2; exit 1; }
  for f in "${files[@]}"; do render "$f"; done
elif [[ -f $input ]]; then
  render "$input"
else
  echo "error: $input does not exist" >&2
  exit 1
fi
