#!/bin/sh
# run_test.sh STEPS [SECONDS]: runs the trial copy (../mdk-trial, or $MDK_DIR beside it) with MDK_TEST steps, stops it after SECONDS (default 30).
here="$(cd "$(dirname "$0")" && pwd)"
cd "$here/../${MDK_DIR:-mdk-trial}" || exit 1
n=0; until cp "$here/dist/glide2x.dll" . 2>/dev/null; do n=$((n+1)); [ $n -gt 10 ] && { echo "glide2x.dll is in use: not run"; exit 1; }; sleep 1; done
rm -f shot*.bmp mdk.log
MDK_TEST="$1" ./MDK3DFX.EXE & pid=$!
i=0; while kill -0 $pid 2>/dev/null && [ $i -lt "${2:-30}" ]; do sleep 1; i=$((i+1)); done
if kill -0 $pid 2>/dev/null; then kill $pid; echo "stopped after $i s"; else wait $pid; echo "ended by itself after $i s, code $?"; fi
head -c 6000 mdk.log
