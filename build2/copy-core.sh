#!/bin/bash
# Copies verified core files to one new folder on KIZZY-VAULT. Never overwrites or deletes the user's files.
cd "$(dirname "$0")"; M=/media/aermekf/KIZZY-VAULT; D=$M/tyronne-build2/core; bad=0; : > copy.log
on(){ [ "$(findmnt -no LABEL "$M" 2>/dev/null)" = KIZZY-VAULT ]; }
on || { echo "STOP stick not found" | tee -a copy.log; exit 1; }
mkdir -p "$D"; : > "$D/.sums.new"
while IFS=$'\t' read -r folder repo rev path size sha; do
  src="models/core/$folder/$path"; dst="$D/$folder/$path"
  while [ ! -f "$src" ]; do
    if grep -q '^FINISHED' download.log; then echo "FAIL not downloaded $src" >> copy.log; bad=1; continue 2; fi; sleep 10; done
  on || { echo "STOP stick removed" >> copy.log; exit 1; }
  # small text files have no published checksum, so use the HP copy's
  want=$sha; [ "$want" = "-" ] && want=$(sha256sum "$src" | cut -d' ' -f1)
  mkdir -p "$(dirname "$dst")"
  if [ ! -f "$dst" ]; then cp "$src" "$dst.part" && sync "$dst.part" && mv "$dst.part" "$dst" || { echo "FAIL write $dst" >> copy.log; bad=1; continue; }; fi
  # direct read, so this checks the stick itself and not the computer's memory
  got=$(dd if="$dst" iflag=direct bs=4M status=none | sha256sum | cut -d' ' -f1)
  if [ "$got" = "$want" ]; then echo "OK $size $folder/$path" >> copy.log; echo "$want  $folder/$path" >> "$D/.sums.new"
  else echo "FAIL checksum $dst" >> copy.log; bad=1; fi
done < core.tsv
[ $bad = 0 ] && mv "$D/.sums.new" "$D/SHA256SUMS"
sync -f "$D"; echo "DONE bad=$bad" >> copy.log; tail -1 copy.log; exit $bad
