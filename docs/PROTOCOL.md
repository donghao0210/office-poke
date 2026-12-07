# Office Poke protocol (v1)

Everything is a normal [ntfy](https://docs.ntfy.sh) message. Clients publish
with `POST <server>/` (JSON body `{topic, message, title, priority, tags}`) and
subscribe with `GET <server>/<topic>[,<topic>…]/json`, always with
`Authorization: Bearer <office token>`.

## Topics

| Topic | Who writes | Who reads | Contents |
|---|---|---|---|
| `poke-<slug>` | anyone poking `<slug>` | `<slug>`'s app (and later its desk light) | a `poke` envelope |
| `poke-reply-<slug>` | the person who was poked | `<slug>`'s app (the caller) | a `reply` envelope |
| `poke-roster` | every app | every app | `hello` announcements |

A slug is lowercase ASCII letters, digits and `-`, at most 40 characters, and
never `roster`, `reply` or `reply-…` (those would clash with the fixed topics).
The app makes it from the person's name (`Sam Lee` → `sam-lee`) and adds `-2`,
`-3`… if another install already announced that slug.

## Envelopes

The ntfy `message` field holds one JSON object with `"v": 1` and a `kind`.
The ntfy `title` is a human-readable summary (handy if someone subscribes with
the ntfy phone app).

### `poke`

```json
{"v":1,"kind":"poke","id":"3f9a1c2b7d10","poke":"come_here",
 "from":"sam-lee","from_name":"Sam Lee","note":"bring the laptop","ts":1796636766}
```

- `poke`: `attention` (default if missing) or `come_here`.
- `note`: optional, at most 140 characters.
- `ts`: unix seconds when sent. Receivers ignore pokes older than 2 minutes
  (for example ones replayed after a reconnect).
- ntfy `priority` is 4 for `attention`, 5 for `come_here`.

**Plain text also counts.** Any message on `poke-<slug>` that isn't a JSON
envelope is shown as an Attention poke, with the ntfy title as the sender and
the text as the note:

```sh
curl -H "Authorization: Bearer $TOKEN" -H "Title: The build bot" \
     -d "Build is green" https://ntfy.example.com/poke-sam-lee
```

### `reply`

```json
{"v":1,"kind":"reply","poke_id":"3f9a1c2b7d10","from":"alex","from_name":"Alex",
 "answer":"two_min","ts":1796636800}
```

`answer` is one of `listening` (Attention), `coming`, `two_min`, `cant_now`
(Come here), `seen` (a Come here card dismissed with Esc or ×; a dismissed Attention card sends nothing) or `busy` (automatic while the
receiver is snoozed; then `until` holds the unix time the snooze ends).

### `hello` (roster)

```json
{"v":1,"kind":"hello","slug":"sam-lee","name":"Sam Lee",
 "avatar":"data:image/jpeg;base64,…","avatar_id":"9f0c1d2e3a4b5c6d",
 "status":"snoozed","snoozed_until":1796640000,
 "install_id":"…","version":"0.1.0","ts":1796636672}
```

- Sent on start, on any change, and every 30 minutes (priority 1).
- `avatar` is a small JPEG data URL (≤ 3000 characters, so the message stays
  under ntfy's 4 KB limit). It is sent on start, on change and at least once a
  day; other heartbeats send only `avatar_id`, and receivers keep the image they
  have if the id matches. No `avatar_id` means "no photo, use initials".
- `status` is `available` or `snoozed`.
- Receivers drop people they haven't heard from for 7 days, or at once on a
  `bye` (below). The server keeps
  messages for 7 days, so a new install polls `poke-roster` with `since=all` and
  sees everyone who has been online in the last week.

### `bye` (roster)

```json
{"v":1,"kind":"bye","slug":"sam-lee","install_id":"…","ts":1796640000}
```

- "Remove this person from the list." An app sends it when its user clicks
  **Settings → Leave Office Poke**, with its own `install_id`.
- An admin clean-up (for example a test entry) sends it with
  `"install_id": "*"`: `OFFICE_POKE_TOKEN=tk_... scripts/send-bye.sh https://ntfy.example.com test-bot`.
- Receivers drop the slug at once if the bye is from the same install that
  announced it, or is `*`, and is not older than that person's latest
  `hello`. They remember the bye time, so a cached `hello` from before it,
  replayed later from the server's 7-day cache, doesn't bring the person back.
  A `hello` sent after the bye (the person rejoins, or their app is still
  running) does.

## For a desk light (e.g. ESP32)

Subscribe to `poke-<slug>` over the JSON stream
(`GET /poke-<slug>/json`, bearer token, one JSON object per line; ignore
`"event":"keepalive"` and `"event":"open"`). For each `"event":"message"`:

- parse `message` as JSON; if `poke` is `come_here`, show the urgent pattern
  (for example a fast flash), otherwise the gentle one (a slow pulse);
- if `message` isn't JSON, treat it as `attention`;
- optionally subscribe to `poke-roster` to learn your own `status` and stay dark
  while snoozed.

The light doesn't need to reply; the person still answers on their computer.
