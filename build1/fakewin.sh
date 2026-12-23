#!/bin/bash
# Makes a pretend Windows 11 drive in a file, with marker text planted all over it. HP test only.
set -e; f=$1; rm -f "$f"; truncate -s 70G "$f"
/usr/sbin/parted -s "$f" mklabel gpt mkpart '"EFI system partition"' fat32 1MiB 101MiB set 1 esp on mkpart '"Microsoft reserved partition"' 101MiB 117MiB mkpart '"Basic data partition"' ntfs 117MiB 69GiB mkpart Recovery ntfs 69GiB 71679MiB
python3 - "$f" <<'P'
import sys
m=b'WINDOWS-PRIVATE-FILE '*3000
with open(sys.argv[1],'r+b') as f:
    f.seek((117<<20)); f.write(b'\xebR\x90NTFS    ')
    for g in (0.12,0.5,1,2.9,3.2,5,10,20,33,50,68,69.5): f.seek(int(g*(1<<30))); f.write(m)
P
du -h "$f" | cut -f1
