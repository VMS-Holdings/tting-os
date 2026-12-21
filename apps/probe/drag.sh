#!/usr/bin/env bash
set -e
xdotool mousemove "$1" "$2"; sleep 0.4
case "${5:-drag}" in
  click) xdotool mousedown 1; sleep 0.07; xdotool mouseup 1; exit 0 ;;
  dbl) for i in 1 2; do xdotool mousedown 1; sleep 0.07; xdotool mouseup 1; sleep 0.1; done; exit 0 ;;
esac
xdotool mousedown 1; sleep 0.3
for i in $(seq 1 25); do xdotool mousemove $(( $1 + ($3 - $1) * i / 25 )) $(( $2 + ($4 - $2) * i / 25 )); sleep 0.05; done
sleep 0.5; xdotool mouseup 1
