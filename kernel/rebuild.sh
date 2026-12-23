#!/bin/bash
# Applies tyronne.config, audits it, rebuilds the kernel, and rebuilds and signs the drivers.
cd "$(dirname "$0")"; T=$(cd .. && pwd); O=/tmp/claude-1000/s/382835222960/scratchpad/symvers.old
( set -e; cat tyronne.config >> src/.config; make -s -C src olddefconfig; bash audit-config.sh tyronne.config src/.config
make -C src -j6 bzImage modules 2>&1 | grep -E 'error|warning:|Kernel: ' || true; test src/arch/x86/boot/bzImage -nt tyronne.config
if cmp -s src/Module.symvers "$O"; then echo "driver interface unchanged, NVIDIA kept"; else echo "driver interface changed"; diff <(cut -f1,2 src/Module.symvers) <(cut -f1,2 "$O") | head -5; make -s -C "$T/nvidia/pkg/kernel" SYSSRC="$T/kernel/src" -j6 modules 2>&1 | tail -3; fi
bash "$T/build1/kmods.sh" ) > build-logo.log 2>&1; echo "exit $?" >> build-logo.log
