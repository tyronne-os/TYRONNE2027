V="timeout 10 python3 vm.py"; until grep -q 'END ===' $D/serial.log 2>/dev/null; do sleep 1; done; sleep 4
for t in 'login-pass\n' 'login-pass\n' 'disk-pass-1\n' 'disk-pass-1\n'; do $V type "$t"; sleep .7; done; sleep 1; $V shot k >/dev/null
