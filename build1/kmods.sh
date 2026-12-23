#!/bin/bash
# Installs and signs kernel and NVIDIA drivers into build1/kmods.
set -euo pipefail; cd "$(dirname "$0")"; T=$(cd .. && pwd); V=6.12.123-tyronne
rm -rf ./kmods; mkdir -p kmods
make -s -C "$T/kernel/src" INSTALL_MOD_PATH="$PWD/kmods" INSTALL_MOD_STRIP=1 modules_install >/dev/null
D=kmods/lib/modules/$V/nvidia; mkdir -p $D
for m in nvidia nvidia-uvm nvidia-modeset nvidia-drm; do cp "$T/nvidia/pkg/kernel/$m.ko" $D/; strip --strip-debug $D/$m.ko; "$T/kernel/src/scripts/sign-file" sha512 "$T/kernel/src/certs/signing_key.pem" "$T/kernel/src/certs/signing_key.x509" $D/$m.ko; done
/usr/sbin/depmod -b kmods $V
n=0; for k in $(find kmods -name '*.ko'); do [ -n "$(modinfo -F signer $k)" ] || { echo "UNSIGNED $k"; exit 1; }; n=$((n+1)); done; echo "$n drivers, all signed"
