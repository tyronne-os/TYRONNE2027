#!/bin/bash
# Builds the Tyronne OS modules, startup image and USB image. Runs on the HP only.
set -euo pipefail
cd "$(dirname "$0")"; T=$(cd .. && pwd); BASE=$T/system/base3.tar; L=usr/lib/x86_64-linux-gnu; KV=6.12.123-tyronne
pgrep -f 'name tyronne-test' >/dev/null && { echo 'STOP: the virtual machine is running'; exit 1; }
# --- mandatory update check for every model this stick may install on (see updates/models.txt)
python3 -I updates/check-updates.py $(grep -v '^#' updates/models.txt)
# TEST=1 makes a virtual-machine image: shorter countdown, steps broken on purpose with BREAK=..., report on the serial port
export PATH="$T/toolchain/bin:$PATH"; W=""; F=""; [ -n "${TEST:-}" ] && { F="--features fault"; W=" console=ttyS0 console=tty0 tyronne.report ${BREAK:-}"; }
(cd ty && cargo build --release --offline $F && RUSTFLAGS="-C target-feature=+crt-static" cargo build --release --offline --target x86_64-unknown-linux-gnu --bin tyinit --bin tylogo) 2>&1 | grep -E '^(error|warning)' && exit 1 || true
for d in stage out; do chmod -R u+w "./$d" 2>/dev/null || true; rm -rf "./$d"; done
mkdir -p stage/{core,nvidia,rust,init,esp} out/modules
# --- 01-core
tar -xf "$BASE" -C stage/core --no-same-owner --no-same-permissions --anchored --wildcards -X skip-always.txt -X skip-core.txt
chmod -R u+rwX stage/core
rm -f stage/core/etc/{passwd,shadow,group,gshadow,os-release,hostname,hosts}
cp -a files/. stage/core/
ln -sfn /usr/share/zoneinfo/America/Chicago stage/core/etc/localtime   # New Orleans time until changed in Settings
cp ty/target/release/{tylogin,tysession,tysh,tycheck,tysetup,tyinstall,tylogo,typass,sudo} home/target/release/tyhome "$T"/endymion/target/release/endymion "$T"/build2/llama.cpp/out/bin/llama-server stage/core/usr/bin/
for d in "$T"/build2/projects/*/; do n=$(basename "$d"); mkdir -p "stage/core/opt/projects/$n"; tar -C "$d" --exclude=.git -cf - . | tar -C "stage/core/opt/projects/$n" -xf -; done
cp -a "$T"/display/out/usr/bin/labwc stage/core/usr/bin/
install -D "$T/build2/bin/kizzy-dashboard" stage/core/opt/kizzy/kizzy-dashboard
mkdir -p stage/core/usr/lib/modules; cp -a kmods/lib/modules/$KV stage/core/usr/lib/modules/
rm -f stage/core/usr/lib/modules/$KV/{build,source}
mkdir -p stage/core/{dev,proc,sys,run,tmp,home/tyronne,root,var/tmp}
find stage/core -perm /6000 -type f -exec chmod a-s {} +
chmod 1777 stage/core/tmp stage/core/var/tmp; chmod 700 stage/core/root; chmod 600 stage/core/etc/shadow
# --- 02-nvidia
mkdir -p stage/nvidia/usr/lib/modules/$KV stage/nvidia/$L/gbm stage/nvidia/usr/share/{glvnd/egl_vendor.d,egl/egl_external_platform.d,vulkan/icd.d}
mv stage/core/usr/lib/modules/$KV/nvidia stage/nvidia/usr/lib/modules/$KV/
P=$T/nvidia/pkg
for f in libcuda libnvidia-gpucomp libnvidia-glcore libnvidia-eglcore libnvidia-ptxjitcompiler libnvidia-glvkspirv libEGL_nvidia libGLX_nvidia libGLESv2_nvidia libnvidia-glsi libnvidia-ml libnvidia-allocator libnvidia-api libnvidia-tls libnvidia-cfg libnvidia-egl-gbm libnvidia-egl-wayland libnvidia-egl-wayland2; do cp -a $P/$f.so* stage/nvidia/$L/ 2>/dev/null || echo "note: $f not in driver"; done
/usr/sbin/ldconfig -n stage/nvidia/$L; ln -sf libcuda.so.1 stage/nvidia/$L/libcuda.so; ln -sf ../libnvidia-allocator.so.1 stage/nvidia/$L/gbm/nvidia-drm_gbm.so
cp $P/10_nvidia.json stage/nvidia/usr/share/glvnd/egl_vendor.d/; cp $P/{10_nvidia_wayland,15_nvidia_gbm}.json stage/nvidia/usr/share/egl/egl_external_platform.d/
cp $P/nvidia_icd.json stage/nvidia/usr/share/vulkan/icd.d/
# --- 03-rust: compiler, linker parts left out of core, offline libraries
sed 's#$#*#; s#\*\*$#*#' skip-core.txt > stage/want-rust.txt
tar -xf "$BASE" -C stage/rust --no-same-owner --no-same-permissions --anchored --wildcards --exclude='./usr/libexec/gcc/*/cc1' --exclude='./usr/libexec/gcc/*/lto1' --exclude='*lto-dump*' --exclude='*san.a' -T stage/want-rust.txt
mkdir -p stage/rust/opt; cp -a "$T/toolchain" stage/rust/opt/rust; rm -rf stage/rust/opt/rust/share/{doc,man}; cp -al "$T/vendor" stage/rust/opt/crates
ln -sf gcc stage/rust/usr/bin/cc
# terminal kit: Clippy and rustfmt, search and monitor tools, Rust security checks with their advisory list
cp "$T"/build2/termkit/rustx/bin/* stage/rust/opt/rust/bin/; cp "$T"/build2/termkit/out/bin/{rg,fd,bat,btm,cargo-audit,cargo-deny} stage/rust/usr/bin/; cp -a "$T/build2/termkit/dl/advisory-db" stage/rust/opt/advisory-db
mkdir -p stage/rust/etc/cargo; printf '[source.crates-io]\nreplace-with = "tyronne"\n[source.tyronne]\ndirectory = "/opt/crates"\n[net]\noffline = true\n' > stage/rust/etc/cargo/config.toml
# --- nothing on the block list may be in the image, as program, service, driver or package
find stage/core stage/nvidia stage/rust \( -path '*bin/*' -o -name '*.service' -o -name '*.socket' -o -name '*.ko' \) -printf '%f\n' | sed -E 's/\.(service|socket|ko)$//; s/_/-/g' | sort -u > stage/names.txt
grep -v '^#' updates/blocklist.txt | sed 's/_/-/g' | sort -u > stage/blocked.txt
bad=$(comm -12 stage/names.txt stage/blocked.txt; tar -xOf "$BASE" ./var/lib/dpkg/status | awk '/^Package:/{print $2}' | sort -u | comm -12 - stage/blocked.txt); [ -z "$bad" ] || { echo "STOP: blocked software found: $bad"; exit 1; }
echo "block list: $(wc -l < stage/blocked.txt) names checked against $(wc -l < stage/names.txt) programs, services and drivers; none found"
# --- compress
sq(){ mksquashfs stage/$1 out/modules/$2 -comp "$3" "${@:4}" -b 1M -all-root -noappend -no-progress -quiet -mkfs-time 0 >/dev/null; }
# One at a time and with a memory limit: all three at once ran the 7 GB HP out of memory and closed the desktop app
sq core 01-core.sb xz -processors 2 -mem 700M
sq nvidia 02-nvidia.sb xz -processors 2 -mem 700M
sq rust 03-rust.sb zstd -Xcompression-level 15 -processors 2 -mem 700M
(cd out/modules && sha256sum *.sb) > stage/init/manifest
# --- boot menu
# Two start programs, because one cannot tell which drive it came from: the stick's only accepts the
# stick's files, and the installed one only accepts the installed drive's files
cat > stage/grub-stick.cfg <<'G'
set timeout_style=hidden
set timeout=1
set default=0
search --no-floppy --set=root --file /tyronne/stick
set color_normal=yellow/black
set color_highlight=black/yellow
set gfxpayload=keep
# Locked: a user that has no password can never unlock the editor or the command line
set superusers="nobody"
export superusers
 menuentry "Install or update Tyronne OS on this computer" --unrestricted { linux /tyronne/kernel quiet loglevel=1 vt.global_cursor_default=0 systemd.show_status=false systemd.log_level=crit console=tty0 tyronne.install@W@
  initrd /tyronne/start.img }
 menuentry "Try Tyronne OS without installing" --unrestricted { linux /tyronne/kernel quiet loglevel=1 vt.global_cursor_default=0 systemd.show_status=false systemd.log_level=crit console=tty0@W@
  initrd /tyronne/start.img }
 menuentry "Try it with safe graphics (use if the screen stays black)" --unrestricted { linux /tyronne/kernel quiet loglevel=1 vt.global_cursor_default=0 systemd.show_status=false systemd.log_level=crit console=tty0 tyronne.safe@W@
  initrd /tyronne/start.img }
G
cat > stage/grub-disk.cfg <<'G'
set timeout_style=hidden
set timeout=1
set default=0
search --no-floppy --set=root --file /tyronne/installed
set color_normal=yellow/black
set color_highlight=black/yellow
set gfxpayload=keep
# Locked: a user that has no password can never unlock the editor or the command line
set superusers="nobody"
export superusers
 menuentry "TYRONNE OS" --unrestricted { linux /tyronne/kernel quiet loglevel=1 vt.global_cursor_default=0 systemd.show_status=false systemd.log_level=crit console=tty0 tyronne.disk@W@
  initrd /tyronne/start.img }
 menuentry "Tyronne OS (safe graphics, use if the screen stays black)" --unrestricted { linux /tyronne/kernel quiet loglevel=1 vt.global_cursor_default=0 systemd.show_status=false systemd.log_level=crit console=tty0 tyronne.disk tyronne.safe@W@
  initrd /tyronne/start.img }
if [ -f /tyronne-old/kernel ]; then
 menuentry "Previous version of Tyronne OS" --unrestricted { linux /tyronne-old/kernel quiet loglevel=1 vt.global_cursor_default=0 systemd.show_status=false systemd.log_level=crit console=tty0 tyronne.disk@W@
  initrd /tyronne-old/start.img }
fi
G
sed -i "s|@W@|$W|g" stage/grub-stick.cfg stage/grub-disk.cfg
M="part_gpt part_msdos fat ext2 normal linux search search_fs_file efi_gop gfxterm font test echo"
for v in "stick BOOTX64.EFI" "disk disk.efi"; do set -- $v; grub-mkstandalone -O x86_64-efi -o out/$2 --modules="$M" --install-modules="$M video video_fb" --locales="" --fonts="" --themes="" "boot/grub/grub.cfg=stage/grub-$1.cfg" 2>/dev/null; done; echo yes > out/stick
F=$(ls /usr/share/grub/unicode.pf2 /boot/grub/fonts/unicode.pf2 2>/dev/null | head -1 || true)
# --- startup image: processor updates first, then our one program and the fingerprints
cp ty/target/x86_64-unknown-linux-gnu/release/tyinit stage/init/init; cp ty/target/x86_64-unknown-linux-gnu/release/tylogo stage/init/tylogo; [ -n "$F" ] || { echo "no boot font"; exit 1; }
printf '%s  tyronne/kernel\n%s  EFI/BOOT/BOOTX64.EFI\n%s  tyronne/font.pf2\n%s  tyronne/disk.efi\n' "$(sha256sum < "$T/kernel/src/arch/x86/boot/bzImage" | cut -d' ' -f1)" "$(sha256sum < out/BOOTX64.EFI | cut -d' ' -f1)" "$(sha256sum < "$F" | cut -d' ' -f1)" "$(sha256sum < out/disk.efi | cut -d' ' -f1)" > stage/init/bootfiles
cp stage/init/manifest out/manifest; mkdir -p stage/init/dev stage/ucode/kernel/x86/microcode
tar -xOf "$BASE" --wildcards './usr/lib/firmware/intel-ucode/06-9e-0a.initramfs' > stage/ucode/kernel/x86/microcode/GenuineIntel.bin
(cd stage/ucode && find . | sort | cpio -o -H newc -R 0:0 --quiet) > out/start.img
(cd stage/init && find . | sort | cpio -o -H newc -R 0:0 --quiet | xz --check=crc32 -9) >> out/start.img
cp "$T/kernel/src/arch/x86/boot/bzImage" out/kernel
# --- USB image: one GPT disk with one FAT32 partition
sz=$(( ( $(cat out/modules/*.sb out/kernel out/start.img out/BOOTX64.EFI "$T"/dell-firmware/*.exe | wc -c) / 1048576 ) + 48 ))
truncate -s ${sz}M out/part.img; /usr/sbin/mkfs.vfat -F 32 -n "TYRONNE OS" out/part.img >/dev/null
export MTOOLS_SKIP_CHECK=1
mmd -i out/part.img ::/EFI ::/EFI/BOOT ::/tyronne ::/tyronne/modules
mcopy -i out/part.img out/BOOTX64.EFI ::/EFI/BOOT/; mcopy -i out/part.img out/kernel out/start.img out/manifest out/disk.efi out/stick ::/tyronne/; mmd -i out/part.img ::/dell-bios; mcopy -i out/part.img "$T"/dell-firmware/*.exe ::/dell-bios/; mcopy -i out/part.img out/modules/*.sb ::/tyronne/modules/
[ -n "$F" ] && mcopy -i out/part.img "$F" ::/tyronne/font.pf2
truncate -s $((sz+2))M out/tyronne-os.img
/usr/sbin/parted -s out/tyronne-os.img mklabel gpt mkpart '"TYRONNE OS"' fat32 1MiB $((sz+1))MiB set 1 esp on
dd if=out/part.img of=out/tyronne-os.img bs=1M seek=1 conv=notrunc status=none; rm -f out/part.img
(cd out && sha256sum tyronne-os.img > tyronne-os.img.sha256)
ls -l out out/modules
