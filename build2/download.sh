#!/bin/bash
# Downloads every file in download.tsv to models/, resuming partial files, and verifies SHA-256.
cd "$(dirname "$0")"; : > download.log; bad=0
while IFS=$'\t' read -r folder repo rev path size sha; do
  # two files named alike must not collide inside a shared folder
  dir="models/$folder"; case "$folder" in kizzy-set/seed-vc) dir="$dir/${repo//\//__}";; mind|repair|hearing|voice) dir="models/core/$folder";; repair-test) dir="models/hp-only/$folder";; esac
  out="$dir/$path"; mkdir -p "$(dirname "$out")"
  if [ ! -f "$out" ]; then
    curl -fsSL --retry 8 --retry-all-errors --retry-delay 5 -C - -o "$out.part" "https://huggingface.co/$repo/resolve/$rev/$path" 2>>download.err
    got=$(stat -c %s "$out.part" 2>/dev/null || echo 0)
    if [ "$got" != "$size" ]; then echo "FAIL size $got/$size $out" >> download.log; bad=1; continue; fi
    if [ "$sha" != "-" ] && [ "$(sha256sum "$out.part" | cut -d' ' -f1)" != "$sha" ]; then echo "FAIL checksum $out" >> download.log; bad=1; continue; fi
    mv "$out.part" "$out"
  fi
  echo "OK $size $out" >> download.log
done < download.tsv
echo "FINISHED bad=$bad" >> download.log; exit $bad
