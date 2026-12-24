#!/bin/sh
# Local multiplayer spawn.ini run (tools/spawn/README.md).
#   tools/spawn/run.sh direct OUT_DIR RA2_DIR [ACT_SECONDS] [TIMEOUT_SECONDS]
# Optional environment:
#   PLAYERS=N        humans, SourceIndex 0..N-1 (default 2)
#   SPECTATORS=S,T   sources that watch ([IsSpectator])
#   IPS=A,B,...      direct: each source's address in the other files
#   LEAVER=K         source that presses Leave at ACT_SECONDS (default 1; none)
#   RESIGN=K         source that resigns (abort box Observe) at ACT_SECONDS
#   KILL=K           SIGKILL source K after ACT_SECONDS in the match
#   BOUND=S          every other source presses Leave ACT_SECONDS+S into the
#                    match (default 60); on a score screen Leave is Continue
#   SPEED=N          GameSpeed setting (default 2, 30 frames a second; 0 is 60)
#   SLOW=K           source K plays as a slow PC: SLOW_DRAW_MS (default 0) more
#                    per drawn picture and SLOW_TICK_MS (default 0) more per
#                    simulation tick (VERA20K_SPAWN_SLOW_DRAW_MS / _TICK_MS),
#                    and/or by SLOW_PLAN (VERA20K_SPAWN_SLOW_PLAN):
#                    "second:draw_ms:tick_ms[:ms],..." milliseconds more per
#                    frame pass and per simulation tick (and per tick outside
#                    its reported cost), linear between points from the
#                    match's start; tick delays of both add up
#   AI=N             N computer houses after the humans
#   BOTS=A,B         bot module files that play the first computers ([HouseBots])
#   STARTS=A,B,...   each source's start (-2 none); humans on one start share its House
#   MOD=FOLDER       copy this mod folder into each player's Mods directory
# Scripted actions use the spawn-only VERA20K_SPAWN_LEAVE_AFTER_SECONDS and
# VERA20K_SPAWN_RESIGN_AFTER_SECONDS switches. Logs land in OUT_DIR.
set -eu
if [ "$#" -lt 3 ] || [ "$#" -gt 5 ] || [ "$1" != direct ]; then
  echo "usage: $0 direct OUT_DIR RA2_DIR [ACT_SECONDS] [TIMEOUT_SECONDS]" >&2
  exit 2
fi
out=$(mkdir -p "$2" && cd "$2" && pwd)
ra2=$3
act=${4:-40}
limit=${5:-300}
players=${PLAYERS:-2}
leaver=${LEAVER:-1}
resign=${RESIGN:-none}
kill_target=${KILL:-none}
bound=${BOUND:-60}
root=$(cd "$(dirname "$0")/../.." && pwd)
bin=${VERA20K_BIN:-$(ls -t "$root"/target/owned-worktrees/*/fast/vera20k 2>/dev/null | head -n 1)}
[ -x "$bin" ] || { echo "build first: python3 -m tools.cargo_run -- build --profile fast -p vera20k --bin vera20k" >&2; exit 2; }
pids=""
cleanup() {
  for pid in $pids; do kill "$pid" 2>/dev/null || true; done
}
trap cleanup EXIT INT TERM
set -- direct --out "$out" --ra2 "$ra2" --players "$players"
[ -n "${SPECTATORS:-}" ] && set -- "$@" --spectators "$SPECTATORS"
[ -n "${AI:-}" ] && set -- "$@" --ai "$AI"
[ -n "${BOTS:-}" ] && set -- "$@" --bots "$BOTS"
[ -n "${SPEED:-}" ] && set -- "$@" --speed "$SPEED"
[ -n "${STARTS:-}" ] && set -- "$@" --starts "$STARTS"
[ -n "${MOD:-}" ] && set -- "$@" --mod "$MOD"
[ -n "${IPS:-}" ] && set -- "$@" --ips "$IPS"
node "$root/tools/spawn/spawn-e2e.mjs" "$@" > "$out/setup.log"

clients=""
victim=""
source=0
while [ "$source" -lt "$players" ]; do
  set -- VERA20K_SPAWN_HIDDEN_WINDOW=1
  if [ "$source" = "$resign" ]; then
    set -- "$@" "VERA20K_SPAWN_LEAVE_AFTER_SECONDS=$((act + bound))" "VERA20K_SPAWN_RESIGN_AFTER_SECONDS=$act"
  elif [ "$source" = "$leaver" ]; then
    set -- "$@" "VERA20K_SPAWN_LEAVE_AFTER_SECONDS=$act"
  else
    set -- "$@" "VERA20K_SPAWN_LEAVE_AFTER_SECONDS=$((act + bound))"
  fi
  if [ "$source" = "${SLOW:-none}" ]; then
    set -- "$@" "VERA20K_SPAWN_SLOW_DRAW_MS=${SLOW_DRAW_MS:-0}" \
      "VERA20K_SPAWN_SLOW_TICK_MS=${SLOW_TICK_MS:-0}" "VERA20K_SPAWN_SLOW_PLAN=${SLOW_PLAN:-0:0:0}"
  fi
  rm -f "$out/p$source/spawn_result.json"
  # VERA20K_SPAWN_HIDDEN_WINDOW=1: invisible window, no Dock/menu bar entry.
  (cd "$out/p$source" && exec env "$@" "$bin" -SPAWN -WIN > stdout.log 2>&1) &
  pid=$!
  pids="$pids $pid"
  clients="$clients $pid"
  if [ "$source" = "$kill_target" ]; then victim=$pid; fi
  source=$((source + 1))
done

deadline=$(( $(date +%s) + limit ))
if [ "$kill_target" != none ]; then
  [ -n "$victim" ] || { echo "KILL must be a client index or none" >&2; exit 2; }
  (
    until grep -q "External launch: match on screen" "$out/p$kill_target/logs/ra2.log" 2>/dev/null; do sleep 0.5; done
    sleep "$act"
    echo "$(date -u +%FT%TZ) SIGKILL $kill_target (pid $victim)" >> "$out/kill.log"
    kill -9 "$victim" 2>/dev/null || true
  ) &
  pids="$pids $!"
fi

source=0
for pid in $clients; do
  while kill -0 "$pid" 2>/dev/null; do
    [ "$(date +%s)" -lt "$deadline" ] || { echo "timeout after ${limit}s" >&2; exit 1; }
    sleep 1
  done
  status=0
  wait "$pid" || status=$?
  echo "exit status $status" >> "$out/p$source/stdout.log"
  source=$((source + 1))
done
source=0
while [ "$source" -lt "$players" ]; do
  echo "== p$source"; tail -n 1 "$out/p$source/stdout.log"
  [ -f "$out/p$source/spawn_result.json" ] && cat "$out/p$source/spawn_result.json" && echo
  source=$((source + 1))
done
[ -f "$out/kill.log" ] && cat "$out/kill.log"
exit 0
