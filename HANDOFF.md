# Tyronne OS handoff

Brought over from the side chat "btw: Block bridging and tunneling tools" on 2026-12-22.
Detailed rules and their checks: `REQUIREMENTS.md`. Model files: `build2/models.tsv` and `build2/STORAGE.md`.

## Purpose
An air-gapped, Rust-first Linux system for one person, hosting a private companion in the style of
Samantha from *Her* (2013): conversation only, small models, resources spent on human realism.
Not a Jarvis or admin assistant.

## Hardware
- Target: Dell Precision 5530, i7-8850H, 32 GB RAM, Quadro P2000 4 GB, 256 GB SSD, BIOS 1.23.0, service tag (service tag kept off GitHub).
- Build machine: the HP laptop, 7 GB RAM, online.
- About four USB sticks on a hub. The 14.6 GB Slax stick is a backup and must not be erased.
- 5 TB Seagate: nothing on it is needed. Its connection is broken; a new adapter cable is ordered.
- No money for upgrades: use free options and the existing 32 GB RAM.

## The user's decisions
- No networking of any kind, no bridges, tunnels, network managers, SSH, remote desktop or device discovery.
- No printers, virtual machines or devices, on-screen keyboard, keyloggers or screen recording.
- One local terminal. One login method: typed password. Never a black screen.
- No superuser, no groups, no Bash scripts, no Python, no npm. Everything is written in Rust.
- No BIOS password (past lockout on a Lenovo).
- Updates only by coming back to Claude and building a new USB or ISO. Nothing changes from inside.
- No lectures or suggested guardrails. The companion's instructions ship blank; the user sets them privately.
- Uncensored models preferred.
- Install commands always use `-y`.
- Name of the model tool: Kizzy Salon. The word "forge" is not used anywhere. No-Code Studio is the harness interface.
- Animated gold TYRONNE OS logo with film camera, shown under the Dell logo.
- Build 1 is the OS. Build 2 is the models and Kizzy Salon, added after the user confirms Build 1 is perfect.

## Technical choices
- Built from signed Debian 13 packages. No Slax files are used.
- Kernel 6.12.123, loopback only, signed modules enforced.
- NVIDIA 580.196.11, the last driver branch for the P2000.
- Wayland with a patched labwc 0.8.3 that blocks screen capture and virtual input.
- Linux still needs an internal uid 0 and a few built-in system groups; nobody can log in as them.
- The webcam driver is left out unless the user wants her to see them.

## Installer design (built, see "Installer" at the end)
Insert USB, press F12, check the Dell's service tag, 60-second countdown that can be cancelled, erase the
SSD, install, encrypt storage, turn off wireless and network boot where Dell allows it, self-test, report.
Two modes: Install erases everything; Update keeps `/data`. The previous version is kept for rollback.
The user chooses a disk passphrase and writes down a recovery key. Secure Boot must be turned off once.

## Companion pipeline
Voice detector and Whisper for hearing; Gemma 4 E2B or E4B for conversation; encrypted local memory in Rust;
Pocket TTS for voice (Supertonic 3 is the alternative with laughs and sighs); a live face from talkinghead or
Wav2Lip plus pre-rendered body clips. She starts replying in about 1.5 seconds and stops when interrupted.
Order: voice only, memory and personality, live face, body clips. Images: Z-Image Turbo.

## Kizzy Salon pages
| Page | State |
|---|---|
| Groom / Quick Groom | Dashboard works on a simulated practice model. Cannot change a real model yet |
| Discover | Works. Maps pipeline folders and lists improvements |
| Rebuild in Rust | Partial. Makes a project that compiles; stages still need working code |
| Learn | Works. Explained disassembly of Intel and AMD programs, with quiz. Not a full decompiler |
| Lessons | Works. Courses from GitHub, papers and public Hugging Face pages, made on the HP. YouTube needs a saved transcript. Built-in course: talking 3D avatar, 11 lessons |
| Help | 12 offline fixes work. Chat with a repair agent is not built |

Also asked for and not built: a voice teacher who demonstrates while she teaches; screenshot reading with a
local vision model; KIZZY SET (the user's diffusion model tester) in Rust, only when the user asks.

The repair agent will be Rust with a local Qwen2.5-Coder model and direct tools. smolagents and Microsoft
Agent Framework both need languages banned on the Dell.

## Still to do for Build 1
1. Remove Bash, dash, perl-base, apt, dpkg and setuid tools; lock accounts; add the Rust shell and typed login.
2. Add the Rust kit, NVIDIA user files and signed NVIDIA modules, and the logo as startup frames.
3. Build the black-screen fallback, USB allowlist and Dell-locked installer.
4. Install in a virtual machine and pass every line of `REQUIREMENTS.md`.
5. Compare system files with their packages, scan for malware, publish the SHA-256.
6. Ask the user which stick to erase, then write it.

## Harness
The user wants their own harness (their version of OpenCode/Hermes) rewritten in Rust. Its folder was never
confirmed. The home folder has `KIZZY-HARNESS-V1`, `KIZZY-BUILDER-LOCKED` and `deepseek-harness-I-LOVE-YOU`; none opened.

## Hugging Face access
- The connector works and the LTX-2.5 terms are already accepted. It reads small files but cannot save large ones.
- The app's built-in browser is not signed in, so protected links show an "unauthorized" page there.
- Only one listed file needs a sign-in: the 15.4 GB LTX-2.5 text encoder. Download it in the normal browser.
- Everything else in `models.tsv` downloads without a sign-in. Nothing has been downloaded yet.
- The Pocket TTS version that clones voices is also open to the user's account. It is not on the list.

## Waiting on the user
- Approval to download the 27 no-sign-in files (about 50 GB) to the HP.
- A stick big enough: one 128 GB, or 32 GB sticks used in three trips.
- Copy anything needed off the Dell, and check for a newer Dell BIOS while Windows is still there.
- Which folder holds the harness.

## Standing limits
- Ask before erasing or writing any USB stick.
- Never ask for API keys or passwords. Keep the user's email private.
- A safety hook blocks piping downloads into programs: save files first, then read them.

## Slax is the template (user's clarification, 2026-12-22)
Tyronne OS works the way Slax does: small, simple, a custom interface, and upgraded by USB. The existing plan stands:
it is still built from signed Debian packages. No games, no office apps, no browser. It should be smaller than Slax
where it can be. The Slax stick is meant to become Tyronne OS; still ask before erasing it.

Layout: a kernel, a small startup image and stackable `.sb` modules. An upgrade replaces modules and keeps `/data`.

Measured compressed sizes (2026-12-22, trial packing, not a bootable image):
| Module | MB |
|---|---|
| Kernel | 9 |
| 01-core: system, display, Kizzy Salon | 114 |
| 02-nvidia: driver without ray tracing, OpenCL and newer-card firmware | 150 |
| 03-rust: compiler 190, linker 7, offline libraries 57 | 255 |
Still to add, estimated 20 to 45 MB: startup image, bootloader, Rust shell, login, installer, logo frames.
Target: about 550 to 575 MB with everything. Slax's modules are 464 MB without an NVIDIA driver or Rust.
Possible later saving: about 38 MB by rebuilding the graphics library without LLVM.
Models are separate and are not counted.

## First bootable image (22 Dec 2026)
- `build1/out/tyronne-os.img` is a live preview. It runs from RAM and has no installer, no saved password or files.
- Build order: `system/base3.tar`, kernel (`DRM_FBDEV_EMULATION` now on), NVIDIA driver, `build1/kmods.sh`, `build1/pack.sh`.
- Test tools: `build1/boot.sh` boots a VM with two emulated network cards; `build1/clicks.sh off` logs in and clicks Turn off; `build1/vm.py stop` ends it.
- Tested in the VM only: 12 of 12 built-in checks, wrong password refused, one changed byte in 01-core refused, script files refused, `cargo new`/`cargo run` offline, Turn off, Restart, Log out, safe graphics.
- Pitfall: closing the desktop hangs up tty1, so printing from tylogin can crash it. Act first, print last.
- Not tested: the Dell itself, NVIDIA and Intel graphics, sound, NVMe, Wi-Fi hardware staying dead on the Dell.
- Known gaps: boot menu entries can be edited by anyone at the keyboard; Secure Boot must be off; home screen cannot be used by keyboard alone; password is asked for again at every start.

## Installer (23 Dec 2026)
- Code: `build1/ty/src/bin/tyinstall.rs`, with `disk.rs`, `vault.rs`, `person.rs`. It is the first entry on the stick's menu.
- Pack: `bash pack.sh` for the real image. `TEST=1 BREAK="tyronne.break=Step_name/way" bash pack.sh` for a test image (6-second countdown, broken steps, serial report). Never put a TEST image on a stick.
- Never run packing and the VM together: on 22 Dec that used up the HP's 7 GB and closed the desktop app. `pack.sh` and `vm.py` now refuse.
- Two start programs, `BOOTX64.EFI` (stick) and `disk.efi` (installed). GRUB could not tell which drive it came from, so a single one started the wrong system when both were present.
- VM settings: `F12=1` starts from the stick but makes the VM firmware forget other start entries, so save `vars.fd` (use `ONCE=1`) before testing what starts next.
- Tested in the VM: full install, broken steps, zero Windows traces by both erase ways, start with the stick left in, passphrase and recovery key, files kept through an update, changed BIOS and added file flagged, TRUST and YES, wrong model, no drive, two drives, damaged stick, cancel, power cut during an update, locked menu.
- Only testable on the Dell: real graphics, sound, RAID mode switch, BIOS settings, CPU governor and power limit, fan and heat, actual speed.

## Self-test for rootkits and injection (23 Dec 2026)
- Code: `build1/ty/src/guard.rs`. Test build with planted attacks: `BREAK=tyronne.plant` (`packtest.sh`).
- Limits, tell the user plainly: it finds known tricks and changes, it cannot prove a computer is clean. The BIOS chip contents cannot be read from the system, so BIOS authenticity rests on Dell's signature check, Boot Guard and the TPM values.
- Biggest gap left: Secure Boot is off, so someone holding the laptop could replace the start program with one that lies. Fix later: sign it with the user's own Secure Boot keys.
- WPBT on a Dell is usually Absolute/Computrace. It is a NOTE. Never choose "permanently disable" for the user.


## Hands-free installer (installer 3, 23 Dec 2026)
- First try on the Dell failed: the installer stopped at "Update the BIOS first" and Enter restarted the computer, over and over. Nothing was erased. The blue screen was not seen in any log; its cause is not confirmed.
- An old BIOS is now only a note. No step restarts the computer except a finished install.
- From the stick: no questions. 10 s countdown, only Esc cancels. Wipe, partitions, copy, start entry, restart.
- First start from the drive: one password (typed twice) for both the disk and the login, then the recovery key is shown once. Opening with the recovery key asks for a new password.
- Stick started again: same version turns the computer off, older version updates and keeps files, E erases.
- tyronne-log on the stick holds install.txt, what-worked.txt and kernel.txt, saved after every step.
- Logo: branding/logo.html -> branding/frames.py -> ty/src/tylogo.bin, played by tylogo under the maker's logo and above the text screens.
- Sizes and fingerprints: build1/baseline/installer-3.txt. Tested in a virtual machine only; the real Dell is still to be proven.

## Hollywood logo and names (installer 4, 23 Dec 2026)
- branding/logo.html redesigned: 3D gold letters, searchlights, marquee bulbs, the camera flashes twice on TYRONNE OS every 4 s. The first design is branding/logo-first.html.
- It stays at least 6.3 s under the maker's logo. tylogo must switch the screen on itself (forced mode set), or nothing shows until text appears.
- Stick label, partition name and the installed drive's F12 entry are all "TYRONNE OS". The stick's own USB name ("General USB Flash Disk") is in its chip and can't be changed by files.
- Sizes and fingerprints: build1/baseline/installer-4.txt.

## Non-stop install and name (installer 5, 23 Dec 2026)
- From F12 to the desktop with no key presses: 5 s countdown (Esc cancels), wipe, install, restart, encrypted storage, desktop.
- The first password comes from a file that add-password.sh puts on the stick only. It is never in out/, logs, records or this file. The installer erases it from the stick after installing, and from the drive after the first start. Without that file the first start asks for a password.
- The recovery key waits on the desktop, inside the encrypted storage, until "I wrote it down" is pressed.
- Name: KIZZY PROJECT. System name of the laptop: kizzy-project.

## Circle-back list
1. Prove it on the real Dell: graphics, sound, speed, F12 names, the four firmware checks a virtual machine can't answer. Bring back tyronne-log from the stick if anything fails.
2. The first try's blue screen is still unexplained. The stick now saves the kernel's messages, so check them if it comes back.
3. Done in v2 and v4: the password can be changed in Settings or with /change-password.
4. BIOS 1.42.0 is on the stick in dell-bios, not installed. After updating it by hand, the next start asks for TRUST once.
5. Copy the 15 GB of core models: plug in KIZZY-VAULT and run copy-core.sh in build2 (erase nothing). Then voices (23.0 GB) and LTX (25.6 GB).
6. Decide on Secure Boot signed with the user's own keys (offered, not answered).
7. USB allowlist and rules for which programs may run.
8. The stick shows its factory name in F12. Only a stick whose chip can be renamed would change that.
9. Keep GitHub up to date: repository TYRONNE2027 (private), sources only.

## State at 02:55, 23 Dec 2026
- Stick 5401000000001715 holds the latest image (MATCH 672f3de3..., which includes the temporary first password).
- Added: Change password on the home page, /change-password and a short menu in the terminal, desktop closes within 3 s.
- Circle back: Log out froze on the Welcome screen in the previous version. A fix (reopen /dev/tty1) is in this image but NOT yet verified in the virtual machine. Restart was verified to work with the terminal open.
- Circle back: push to GitHub (TYRONNE2027, private) once gh is signed in.

## Version TYRONNE2027-v2, 23 Dec 2026
- New home screen (night backdrops, app tiles, animated logo, screen saver), update from the stick keeping files, no password at start, sudo, ENDYMION 0.1.0 (endymion/OVERVIEW.md).
- Login and sudo share one password, set by the stick; typing shows until the owner's keyboard is fixed.
- The update opens an installed computer with its own start key, so it asks for nothing. Verified in the virtual machine with a password the stick did not know.
- Backdrop photos (build1/home/assets) and project copies are not on GitHub, so a fresh clone needs them added back before home/ builds.
- Model stick KIZZY-MODEL holds the 9B model; not yet tried on the Dell.

## Version TYRONNE2027-v3, 23 Dec 2026
- sudo: -i, -s, su, su -, -v, -l, -k; `>` and `|` work; Ctrl+C reaches root commands; use is logged (journalctl -t sudo); Rust is on root's PATH.
- Terminal kit: Clippy, rustfmt, rg, fd, bat, btm, cargo-audit, cargo-deny, RustSec advisory list in /opt/advisory-db (6c06395). pack.sh takes them from build2/termkit (tools: build2/termkit-build.sh; clippy/rustfmt 1.100.1 from static.rust-lang.org into termkit/rustx/bin; advisory-db into termkit/dl).
- Rust 1.100.1, gcc and offline libraries were already in module 03-rust.
- Verified in the virtual machine; the real Dell is still to be checked.

## Version TYRONNE2027-v4, 24 Dec 2026
- Home screen: Kizzy Salon, Endymion, Terminal, Settings (keys 1 to 4). Privacy, Password and Backdrop moved into Settings (build1/home/src/settings.rs), with Date and time, Screen, This computer and Keyboard.
- Clock, time zone and brightness are set through typass (a fixed list of zones, uid 1000 only). New Orleans time is the default; the choice is kept in /data/system/timezone.
- Terminal: Up/Down history (~/.tysh_history), line editing, Tab completion, /keys.
- ENDYMION: replies stream in, and Esc stops a reply or a running command.
- Desktop shortcuts on the Super key, and touchpad settings (bottom-right corner is right-click).
- Kernel: PINCTRL and PINCTRL_CANNONLAKE added, probably what the Dell's touchpad was missing. The NVIDIA modules were rebuilt to match.
- pack.sh compresses one module at a time: all three together ran the 7 GB HP out of memory and closed the desktop app.
- Written to the TYRONNE OS stick on 23 Dec 2026 and read back as a match. Code tests pass, but this version has NOT been started in the virtual machine or confirmed on the real Dell.
- If it doesn't start: F12, TYRONNE-OS, tap Esc, then "Previous version of Tyronne OS".
