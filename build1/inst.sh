#!/bin/bash
# Drives the installer in the VM. HP test only.
cd "$(dirname "$0")"; R=/tmp/claude-1000/s/382835222960/scratchpad/vm; V="timeout 10 python3 vm.py"; export DISK=${DISK-$R/dell.img}
$V stop 2>/dev/null; sleep .5; $V start >/dev/null; sleep ${W:-26}; $V shot i1 >/dev/null
