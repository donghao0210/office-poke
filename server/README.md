# Office Poke server (ntfy)

Office Poke needs one [ntfy](https://ntfy.sh) server that everyone's app can
reach over HTTPS. `docker-compose.yml` in this folder runs it with:

- **auth on, deny-all by default**: anonymous users can't read or write anything;
- **one shared office user** (`office`) with read-write on `poke-*` topics only,
  and **one access token** for it (the "office token");
- a **7-day message cache**, so a new install can read the colleague list;
- **no host ports**: a reverse proxy (Coolify's Traefik, Caddy, nginx…) routes
  your domain to the container's port 80 and terminates HTTPS;
- one persistent volume (`ntfy-data`) for the auth and cache databases;
- a health check on `/v1/health`;
- the ntfy web app, sign-up and attachments switched off.

Nothing in this folder holds a real hostname or token. You supply them as
environment variables.

## 1. Make the secrets

You need three values. Generate them on any machine with Docker:

```sh
# The office token: tk_ followed by 29 characters.
docker run --rm binwiederhier/ntfy:v2.38.3 token generate

# A bcrypt hash for the office user's password. The apps never use this
# password (they use the token), so make it long and random, then forget it.
PW=$(openssl rand -base64 30)
printf '%s\n%s\n' "$PW" "$PW" | docker run --rm -i binwiederhier/ntfy:v2.38.3 user hash
```

| Variable | Example | Notes |
|---|---|---|
| `NTFY_BASE_URL` | `https://ntfy.example.com` | The public HTTPS URL the apps use. |
| `OFFICE_TOKEN` | `tk_…` | The shared office token. Secret. |
| `OFFICE_PASSWORD_HASH` | `$2a$10$…` | The bcrypt hash from above. Contains `$`. |

The hash contains `$` signs. Put it in a `.env` file or a Coolify literal
variable as is. If you ever pass it through a shell, single-quote it
(`export OFFICE_PASSWORD_HASH='$2a$10$…'`), or the shell eats the `$` parts and
ntfy refuses to start with "password hash must be a bcrypt hash".

## 2a. Deploy on Coolify

1. **New resource → Docker Compose** (from this Git repository, base directory
   `/server`, or paste `docker-compose.yml` as an "Empty Docker Compose" resource).
2. **Environment variables:** add `NTFY_BASE_URL`, `OFFICE_TOKEN` and
   `OFFICE_PASSWORD_HASH`. Mark the last two as secrets, and tick **Is Literal**
   on `OFFICE_PASSWORD_HASH` so Coolify doesn't try to expand the `$` signs in it.
3. **Domains:** on the `ntfy` service, set the domain to your URL with port 80,
   e.g. `https://ntfy.example.com:80` (Coolify's form for "route this domain to
   container port 80"). Coolify issues the HTTPS certificate.
4. **Deploy.** The service turns healthy within about 20 s.
5. **Check it** (step 3 below).

The compose file already sets `NTFY_BEHIND_PROXY=true`, so ntfy reads the client
IP from Traefik's `X-Forwarded-For`. Traefik passes the long-lived streaming
responses through as they are; no extra labels are needed.

Persistent data lives in the `ntfy-data` volume (`user.db`, `cache.db`). Include
it in your backups if you want the roster to survive a rebuild; losing it only
means apps re-announce themselves within 30 minutes.

## 2b. Run it anywhere else with Docker Compose

Put the three variables in a `.env` file next to `docker-compose.yml`
(`chmod 600 .env`, never commit it). In a `.env` file, write the hash as is;
the `$` signs are not expanded there. Then give your reverse proxy a route to
the container's port 80, or for a quick local test publish a port with an
override file:

```yaml
# docker-compose.override.yml (local testing only)
services:
  ntfy:
    ports:
      - "127.0.0.1:18080:80"
```

```sh
docker compose up -d
docker compose ps          # STATUS should say (healthy)
```

For a local test, use `NTFY_BASE_URL=http://127.0.0.1:18080` and
`http://127.0.0.1:18080` as the server URL in the app.

## 3. Check the access rules

```sh
B=https://ntfy.example.com          # your NTFY_BASE_URL
T=tk_...                            # your OFFICE_TOKEN

curl -s -o /dev/null -w '%{http_code}\n' -d hi $B/poke-test                       # 403: anonymous denied
curl -s -o /dev/null -w '%{http_code}\n' -H "Authorization: Bearer $T" -d hi $B/poke-test   # 200
curl -s -o /dev/null -w '%{http_code}\n' -H "Authorization: Bearer $T" -d hi $B/other       # 403: only poke-*
curl -s $B/v1/health                                                               # {"healthy":true}
```

## 4. Hand out the office config

Write a file called `office-poke.json` and share it with your colleagues through
whatever channel you use for the Wi-Fi password (not a public chat, not Git):

```json
{ "server_url": "https://ntfy.example.com", "token": "tk_..." }
```

On first launch the app picks it up from the home, Downloads or Desktop folder,
or the user imports it with **Settings → Import office config file…**.

## Rotating the shared token

Rotate when someone leaves or the token leaks. To avoid a gap, keep the old
token valid while people switch:

1. Generate a new token (`ntfy token generate`, as above).
2. Allow both tokens for a while: set `NTFY_AUTH_TOKENS` to two entries, for
   example by changing that line in `docker-compose.yml` to

   ```yaml
   NTFY_AUTH_TOKENS: "office:${OFFICE_TOKEN}:office-poke,office:${OFFICE_TOKEN_OLD}:old"
   ```

   and setting `OFFICE_TOKEN` to the new token and `OFFICE_TOKEN_OLD` to the old
   one. Redeploy.
3. Hand out a new `office-poke.json`. Each person imports it in
   **Settings → Import office config file… → Save**. (An app still on the old
   token after step 4 shows "The office token was rejected" in its picker.)
4. After everyone has switched (or straight away, if the token leaked), remove
   the old entry and `OFFICE_TOKEN_OLD`, and redeploy. ntfy drops tokens that
   are no longer in its configuration when it starts.

## Rate limits: why the numbers are high

ntfy rate-limits per user, and every app signs in as the same `office` user, so
the whole office shares one budget. The compose file raises the defaults
(30 subscriptions, a 60-request burst) to 1000 subscriptions and a 2000-request
burst refilled 5 per second. Each running app holds one subscription and sends
a few requests an hour, so this comfortably fits a few hundred people. Raise
`NTFY_VISITOR_SUBSCRIPTION_LIMIT` if you have more.

The app adds its own per-colleague limit (3 Attention pokes a minute, 2 Come here
pokes every 2 minutes).

## Upgrading ntfy

The image is pinned (`binwiederhier/ntfy:v2.38.3`). To upgrade, change the tag,
read ntfy's release notes, redeploy, and re-run the checks in step 3.
