#!/bin/bash
# logs in, then clicks a corner button: clicks.sh off|restart|logout
cd "$(dirname "$0")"; V="timeout 10 python3 vm.py"; P=/tmp/claude-1000/s/382835222960/scratchpad/vm
$V type 'test-pass-1\n'; sleep .6; $V type 'test-pass-1\n'; sleep 2; $V type 'test-pass-1\n'; sleep 9; $V shot desk >/dev/null
case $1 in off) x=1244;; restart) x=1184;; logout) x=1128;; esac
q=$(cat $P/pid); $V click $x 779 1280 800; sleep .8; $V shot ask >/dev/null; $V click 1220 779 1280 800
for i in $(seq 40); do sleep .25; [ -d /proc/$q ] || { echo "$1: machine off after ~$((i/4)) s"; exit; }; done; $V shot after; echo "$1: still running"
