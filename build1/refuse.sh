# name, then settings come from the environment
D=/tmp/claude-1000/s/382835222960/scratchpad/vm; V="timeout 10 python3 vm.py"; rm -f $D/serial.log
F12=1 $V start ${IMG:-out/tyronne-os.img} >/dev/null; timeout 40 bash -c "until grep -q 'END ===' $D/serial.log 2>/dev/null; do sleep 1; done"; sleep ${S:-3.5}; $V shot $1 >/dev/null; timeout 8 python3 vm.py stop
