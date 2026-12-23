#!/bin/bash
# Starts the VM with the report switched on, and waits for the checks. HP only.
cd "$(dirname "$0")"; R=/tmp/claude-1000/s/382835222960/scratchpad/vm; python3 vm.py start "$@" >/dev/null
for i in $(seq 15); do sleep .5; python3 vm.py shot g >/dev/null; python3 -c "
from PIL import Image
im=Image.open('$R/g.png').convert('RGB').resize((160,100)); raise SystemExit(0 if sum(1 for p in im.getdata() if p[0]>120 and p[2]<80)>30 else 1)" && break; done
python3 vm.py shot menu >/dev/null; python3 vm.py key e; sleep .4; python3 vm.py key down; python3 vm.py key end; python3 vm.py type "${WORDS:- console=ttyS0 console=tty0 tyronne.report}"; python3 vm.py key ctrl-x
for i in $(seq 60); do grep -q 'END ===' $R/serial.log 2>/dev/null && break; sleep .5; done; sleep 1
