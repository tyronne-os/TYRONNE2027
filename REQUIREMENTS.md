# Tyronne OS requirements

Every line needs a passing check before the USB image is released.

| # | Requirement | How it is met | Check |
|---|---|---|---|
| 1 | No networking; not searchable or connectable | Kernel has loopback only | Only `lo` exists, no listening outside port |
| 2 | No SSH, remote desktop, tunnels, bridges | No kernel support, no packages | Banned package and file scan |
| 3 | No printers | No USB printer driver, no CUPS | Kernel audit and package scan |
| 4 | No virtual machines or virtual devices | No KVM, virtio, uinput, uhid | Kernel audit |
| 5 | No on-screen keyboard | No package, no virtual input device | Package scan |
| 6 | One local terminal only | One terminal app; spare text consoles closed | Process and package scan |
| 7 | No keyloggers | Input devices closed to normal programs; no uinput, usbmon, ftrace | Permission test |
| 8 | No screen recording | No capture packages; display server blocks capture between apps | Capture attempt must fail |
| 9 | No super admin login or remote execution | Root locked, no sudo, no setuid tools; USB mounted noexec | Login and execution tests |
| 10 | One login method: typed password | No autologin, fingerprint, guest or network login | PAM review and login test |
| 11 | Never a black screen | Fallback chain: NVIDIA, Intel, basic display, text login | Break each stage in a test |
| 12 | No device discovery | No Avahi, Bluetooth, UPnP, MTP | Package scan |
| 13 | No Python, npm or Slax AI assistant | Not installed | File scan |
| 14 | Installs only on the intended Dell | Service tag check | Wrong tag must refuse |

## Display decision

X11 lets any program read keys and capture the screen, so it cannot meet 7 and 8.
Use Wayland, with a compositor that has screen capture and virtual input
protocols disabled.

## Added: no groups, no superuser, no Bash

| # | Requirement | How it is met | Check |
|---|---|---|---|
| 15 | No user groups | One user, member of no shared or admin group (no sudo, adm, wheel, input, video); devices granted to the local session only | Group listing shows only the user's own entry |
| 16 | No superuser | uid 0 stays inside the kernel and startup services; no password, shell, login, su, sudo, pkexec or setuid file | Every route to root must fail |
| 17 | No Bash scripts | bash and other script shells removed from the installed system; the terminal uses a Rust shell; USB and home noexec outside the Rust workspace | A test .sh file must not run |

Build-time scripts run on the HP only and are not shipped. If startup needs a
minimal shell in the initramfs, it is discarded before login and is reported.

## Added: models and Kizzy Salon (Build 2)

- Prefer uncensored releases for the companion pipeline. Import weights as
  safetensors or GGUF only, never pickle files, which can run code on load.
- Companion instructions ship empty. The user configures them privately.
- Kizzy Salon: a local app with a UI for refining the user's own models, based
  on the published technique behind Heretic, written in Rust. Must respect requirement 13 (no Python on the Dell).

## Added: Help chat with a repair agent

- Help becomes a chat. A small local coding model finds and fixes problems offline.
- Rust only: no smolagents or Microsoft Agent Framework (neither runs in Rust).
- It acts through named tools (self-test, logs, versions, project files, cargo),
  not a simulated mouse or screen capture, which requirements 4, 7 and 8 block.
- Every repair is backed up first, shown before it runs, and tested afterwards.
- It cannot change the locked system image; that is repaired from the USB.

## Added: KIZZY SET models (last step of Build 2)
- Store the voice and video models in build2/models.tsv, following build2/STORAGE.md.
- KIZZY SET is the user's own app for testing diffusion models. Rebuild it in Rust only when the user asks.

## Added: the installer configures the Dell by itself
User, 2026-12-22: the installer must set the Dell up for the best performance, remove obstacles with paths, files,
storage, partitions and security, and be solution-driven and autonomous with no manual participation.

| # | Requirement | How it is met | Check |
|---|---|---|---|
| 18 | Installer does the whole setup | Checks model, tag, power, memory, disk health and USB files first; makes partitions, encryption, folders and boot entry; installs drivers; sets the BIOS options Dell exposes | Blank VM disk to working login with no extra steps |
| 19 | Solves problems itself | Each step has a test and a list of known fixes. On failure it tries the fixes in order, retests, then falls back to a safe setting | Break each step on purpose; the install must still finish or stop safely |
| 20 | Remembers what worked | Saves every problem, fix and result to the disk and the USB stick. A rerun starts with the fix that worked, and the log guides the next USB version. This is planned problem-solving, not an AI that trains itself | Second run uses the saved fix |
| 21 | Tuned for this Dell | NVIDIA first with Intel fallback, compressed memory, encrypted swap, SSD trim, fast power mode on mains, heat limits, `/data` layout from build2/STORAGE.md | Self-test reads each setting back |
| 22 | Safe on failure | Old system untouched until the new one is written and verified; an interrupted install resumes or restarts cleanly | Cut power in the VM at each step |
| 23 | Windows is wiped completely | Whole drive erased with a fast erase, then 2,000 spots read back; if any old data is found, every byte is overwritten. Windows start entry removed | Search the raw drive for planted Windows data: must be 0 |
| 24 | Update check is mandatory | `build1/updates/check-updates.py` runs each time a stick is packed, for every model in `updates/models.txt`. It keeps BIOS, security and performance items and ignores Windows software. The installer refuses a model that was not checked and flags an old BIOS | Unknown code refused; old BIOS prompts |
| 25 | Risky software is blocked | `build1/updates/blocklist.txt` (CUPS and others) is compared with every program, service, driver and package. A match stops the build | Pack log says "none found" |
| 26 | Sizes are part of tamper proofing | Size and SHA-256 of every start file, plus BIOS version, serials, memory and TPM values, recorded at install and compared at each start | Add a file or change the BIOS version: warning shown |
| 27 | Speed settings are on by default | zstd compressed memory, MGLRU, swappiness 150, no NVMe scheduler, performance governor, CPU power limit capped for heat | Read back in the installed system; governor and power limit only on the Dell |
| 28 | Nothing coexists with Tyronne OS | Whole drive erased, exactly 2 partitions, blank space verified blank, every other start entry and early firmware program deleted; compared at each start | Plant a hidden partition, hidden data and a firmware driver: all reported |
| 29 | Firmware authentication | Boot Guard, BIOS write lock, factory/debug mode, TPM measurement, WPBT, processor flaws (`guard.rs`). What the computer hides is a NOTE, never a PASS | Unit tests on register values; real result only on the Dell |
| 30 | No rootkits or injection | System files re-hashed in memory, added files, foreign programs, injected code, drivers, hidden programs and accounts. Runs at start and every 10 minutes | Plant each one in a test build: all reported |
| 31 | Exact size and memory shown | Exact bytes of the system, and fitted memory = used + free + reserved | Privacy screen |

Only the user can: press F12, turn Secure Boot off once, choose the login password and disk passphrase, and write
down the recovery key. The erase countdown can be cancelled but needs no key press to go ahead.
