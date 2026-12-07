#!/usr/bin/env bash
# Remove someone from everyone's Office Poke list, for example a test entry.
#
#   OFFICE_POKE_TOKEN=tk_... scripts/send-bye.sh https://ntfy.example.com test-bot
#
# Publishes a `bye` for <slug> on poke-roster with install_id "*" (an admin
# clean-up). Every app drops that person at once, and because the bye is
# cached after their old announcements, it also wins when apps re-read the
# roster later. If the person's app is still running, it announces itself
# again within 30 minutes and they reappear; that is intended.
set -euo pipefail
server="${1:?usage: send-bye.sh <server-url> <slug>}"
slug="${2:?usage: send-bye.sh <server-url> <slug>}"
: "${OFFICE_POKE_TOKEN:?Set OFFICE_POKE_TOKEN to the office token}"
[[ "$slug" =~ ^[a-z0-9][a-z0-9-]*$ ]] || { echo "Not a slug: $slug" >&2; exit 2; }

message=$(printf '{"v":1,"kind":"bye","slug":"%s","install_id":"*","ts":%s}' "$slug" "$(date +%s)")
body=$(printf '{"topic":"poke-roster","priority":1,"title":"Removed %s","message":%s}' \
  "$slug" "$(printf '%s' "$message" | sed 's/\\/\\\\/g; s/"/\\"/g; s/^/"/; s/$/"/')")
curl -fsS -H "Authorization: Bearer $OFFICE_POKE_TOKEN" -H "Content-Type: application/json" \
  -d "$body" "${server%/}/" >/dev/null
echo "Sent bye for $slug. It disappears from every running app within seconds."
