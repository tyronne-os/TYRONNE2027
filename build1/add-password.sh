#!/bin/bash
# Makes a private copy of the image that carries the first password. usage: add-password.sh PASSWORDFILE NEWIMAGE
# The password never goes into out/, the logs or the notes. The installer erases it from the stick after use.
set -euo pipefail; umask 077; export MTOOLS_SKIP_CHECK=1
cp out/tyronne-os.img "$2"; chmod 600 "$2"; mcopy -i "$2@@1M" "$1" ::/tyronne/first-password
(cd "$(dirname "$2")" && sha256sum "$(basename "$2")" > "$(basename "$2").sha256"); echo ready
