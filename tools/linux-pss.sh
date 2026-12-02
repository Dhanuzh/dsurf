#!/usr/bin/env bash
# usage: cefmem.sh <bundle_dir> <exe> <seconds_before_measure> [args...]
dir=$1; exe=$2; wait=$3; shift 3
cd "$dir" || exit 1
LD_LIBRARY_PATH="$dir" timeout $((wait+15)) "./$exe" "$@" >"$LOG" 2>&1 &
sleep "$wait"
total=0; n=0
for p in $(pgrep -f "^\./$exe|/$exe "); do
  pss=$(awk '/^Pss:/{print $2}' /proc/$p/smaps_rollup 2>/dev/null) || continue
  [ -z "$pss" ] && continue
  ty=$(tr '\0' ' ' </proc/$p/cmdline | grep -oE -- '--type=[a-z-]+' | head -1); ty=${ty:-browser}
  printf "%-8s %-28s %6d MB\n" "$p" "${ty#--type=}" $((pss/1024))
  total=$((total+pss)); n=$((n+1))
done
echo "processes: $n  TOTAL PSS: $((total/1024)) MB"
wait
