#!/bin/sh
# Usage: audit-config.sh FRAGMENT DOTCONFIG ; fails if any requested setting did not stick.
bad=0
while read -r l; do case "$l" in
 "# CONFIG_"*" is not set") s=${l#\# }; s=${s%% *}; if grep -qE "^$s=" "$2"; then echo "STILL ON: $s"; bad=1; fi;;
 CONFIG_*=*) if ! grep -qxF "$l" "$2"; then echo "NOT APPLIED: $l"; bad=1; fi;;
esac; done < "$1"
[ $bad = 0 ] && echo "AUDIT PASS"; exit $bad
