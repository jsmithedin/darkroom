#!/usr/bin/env bash
# Starts an image the way compose does, beside a throwaway Postgres, and checks what a deploy needs
# from it. Usage: ops/image-test.sh IMAGE
set -euo pipefail

image=${1:?usage: ops/image-test.sh IMAGE}
name=darkroom-image-test-$$
settings=$(mktemp)
cd "$(dirname "$0")/.."

cleanup() {
  status=$?
  [ $status = 0 ] || docker logs "$name-app" 2>&1 | tail -30 || true
  docker rm -fv "$name-app" "$name-db" >/dev/null 2>&1 || true
  docker network rm "$name" >/dev/null 2>&1 || true
  rm -f "$settings"
  exit $status
}
trap cleanup EXIT

say() { echo "ok: $*"; }
in_app() { docker exec "$name-app" "$@"; }

# How compose tells the app where its database is, with a password that means something in a URL.
password='a/b#c?d%41@e:f'
compose=$(POSTGRES_PASSWORD=$password docker compose --env-file .env.example config --format json)
python3 -c 'import json, sys
for name, value in json.load(sys.stdin)["services"]["app"]["environment"].items():
    if name in ("DATABASE_URL", "PGPASSWORD"): print(f"{name}={value}")' <<<"$compose" >"$settings"

docker network create "$name" >/dev/null
docker run -d --name "$name-db" --network "$name" --network-alias db --tmpfs /var/lib/postgresql/data \
  -e POSTGRES_USER=darkroom -e POSTGRES_PASSWORD="$password" -e POSTGRES_DB=darkroom postgres:16 >/dev/null
# Over TCP: the server that initdb starts first listens only on its socket.
for _ in $(seq 60); do
  docker exec "$name-db" pg_isready -qU darkroom -h 127.0.0.1 && break
  sleep 1
done

docker run -d --name "$name-app" --network "$name" -p 127.0.0.1::8000 \
  --env-file "$settings" \
  -e PUBLIC_BASE_URL=http://localhost:8000 "$image" >/dev/null
for _ in $(seq 30); do
  in_app darkroom healthcheck 2>/dev/null && break
  sleep 1
done
in_app darkroom healthcheck
say "it creates its database and is healthy, whatever is in the password"

[ "$(in_app id -u)" = 1000 ]
say "it does not run as root"

address=http://$(docker port "$name-app" 8000)
page=$(curl -fsS "$address/stock")
script=$(grep -o '/assets/[^"]*\.js' <<<"$page" | head -1)
curl -fsS "$address$script" -o /dev/null
say "it serves the web app"

in_app test -s /etc/ssl/certs/ca-certificates.crt
say "it can check other servers' certificates"

docker run --rm --network "$name" \
  --env-file "$settings" \
  -e PUBLIC_BASE_URL=http://localhost:8000 "$image" darkroom migrate --to 14
say "it takes other commands, as a rollback needs"

before=$(date +%s)
docker stop -t 20 "$name-app" >/dev/null
[ $(($(date +%s) - before)) -lt 10 ]
[ "$(docker inspect -f '{{.State.ExitCode}}' "$name-app")" = 0 ]
say "it stops when told to"
