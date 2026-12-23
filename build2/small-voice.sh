#!/bin/bash
# Fetch the small voice files now; the main download skips files that already exist.
cd "$(dirname "$0")"
awk -F'\t' '$1=="voice" && $5<30000000' core.tsv | xargs -P 3 -d '\n' -n 1 bash -c '
IFS=$'"'\t'"' read -r f repo rev path size sha <<< "$1"; out="models/core/voice/$path"; [ -f "$out" ] && exit 0
mkdir -p "$(dirname "$out")"; t="$out.early"
curl -fsSL --retry 5 -o "$t" "https://huggingface.co/$repo/resolve/$rev/$path" || { echo "FAIL $path"; exit 1; }
[ "$(stat -c %s "$t")" = "$size" ] || { echo "FAIL size $path"; exit 1; }
[ "$sha" = "-" ] || [ "$(sha256sum "$t" | cut -d" " -f1)" = "$sha" ] || { echo "FAIL sha $path"; exit 1; }
mv "$t" "$out"' _
