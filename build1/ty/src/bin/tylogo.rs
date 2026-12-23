//! Plays the animated TYRONNE OS logo straight on the screen: under the Dell logo while starting ("boot"),
//! then at the top of the text screens ("top"). Draws only its own area, and gives up quietly if it can't.
use std::ffi::CString;
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::fs::FileExt;
use std::time::{Duration, Instant};

static DATA: &[u8] = include_bytes!("../tylogo.bin");
/// Folders stay open, because the start-up image's own paths go away when the real system takes over.
struct Dirs { dev: File, sys: File, run: File }
fn at(d: &File, p: &str, flags: i32) -> Option<File> { let c = CString::new(p).ok()?; let f = unsafe { libc::openat(d.as_raw_fd(), c.as_ptr(), flags | libc::O_CLOEXEC) }; (f >= 0).then(|| unsafe { File::from_raw_fd(f) }) }
fn text(d: &File, p: &str) -> String { let mut s = String::new(); if let Some(mut f) = at(d, p, libc::O_RDONLY) { let _ = f.read_to_string(&mut s); } s.trim().to_string() }

const HOLD: Duration = Duration::from_millis(6300);
struct Screen { f: File, w: usize, h: usize, stride: usize, name: String }
fn screen(d: &Dirs, kick: bool) -> Option<Screen> {
    let f = at(&d.dev, "fb0", libc::O_RDWR)?; let (mut v, mut x) = ([0u32; 40], [0u8; 80]);
    if unsafe { libc::ioctl(f.as_raw_fd(), 0x4600 as _, v.as_mut_ptr()) } < 0 || unsafe { libc::ioctl(f.as_raw_fd(), 0x4602 as _, x.as_mut_ptr()) } < 0 || v[6] != 32 { return None; }
    if kick { v[21] = 128; unsafe { libc::ioctl(f.as_raw_fd(), 0x4601 as _, v.as_mut_ptr()); libc::ioctl(f.as_raw_fd(), 0x4611 as _, 0); } }
    let stride = u32::from_ne_bytes(x[48..52].try_into().unwrap()) as usize; if v[0] < 640 || v[1] < 400 || stride < v[0] as usize * 4 { return None; }
    Some(Screen { f, w: v[0] as usize, h: v[1] as usize, stride, name: text(&d.sys, "class/graphics/fb0/name") })
}
/// The maker's logo, exactly where the firmware put it. Returns the row under it.
fn maker(d: &Dirs, s: &Screen) -> Option<usize> {
    let n = |k: &str| text(&d.sys, &format!("firmware/acpi/bgrt/{k}")).parse::<usize>().ok(); let (ox, oy) = (n("xoffset")?, n("yoffset")?);
    let mut b = vec![]; at(&d.sys, "firmware/acpi/bgrt/image", libc::O_RDONLY)?.read_to_end(&mut b).ok()?;
    let g = |i: usize| Some(i32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?)); let (start, w, h) = (g(10)? as usize, g(18)? as usize, g(22)?); let bpp = *b.get(28)? as usize / 8;
    if &b[..2] != b"BM" || !(bpp == 3 || bpp == 4) || w > 8192 || h.unsigned_abs() > 8192 { return None; }
    let (up, h) = (h > 0, h.unsigned_abs() as usize); if ox + w > s.w || oy + h > s.h { return None; } let row = (w * bpp).div_ceil(4) * 4;
    for y in 0..h { let r = b.get(start + (if up { h - 1 - y } else { y }) * row..)?; let mut o = Vec::with_capacity(w * 4); for x in 0..w { o.extend_from_slice(r.get(x * bpp..x * bpp + 3)?); o.push(255); } let _ = s.f.write_all_at(&o, ((oy + y) * s.stride + ox * 4) as u64); }
    Some(oy + h)
}
fn clear(s: &Screen) { let z = vec![0u8; s.w * 4]; for y in 0..s.h { let _ = s.f.write_all_at(&z, (y * s.stride) as u64); } }

fn draw(s: &Screen, p: &[u8], iw: usize, ih: usize, x0: usize, y0: usize, w: usize, h: usize) {
    let cols: Vec<(usize, u32)> = (0..w).map(|x| { let f = (x * (iw - 1) * 256 / w.max(2)) as u32; ((f >> 8) as usize * 3, f & 255) }).collect(); let mut o = vec![255u8; w * 4];
    for y in 0..h {
        let f = y * (ih - 1) * 256 / h.max(2); let (r, fy) = (f >> 8, (f & 255) as u32); let (a, b) = (&p[r * iw * 3..], &p[(r + 1) * iw * 3..]);
        for (x, &(i, fx)) in cols.iter().enumerate() { for c in 0..3 { let t = a[i + c] as u32 * (256 - fx) + a[i + 3 + c] as u32 * fx; let u = b[i + c] as u32 * (256 - fx) + b[i + 3 + c] as u32 * fx; o[x * 4 + 2 - c] = ((t * (256 - fy) + u * fy) >> 16) as u8; } }
        if s.f.write_all_at(&o, ((y0 + y) * s.stride + x0 * 4) as u64).is_err() { return; }
    }
}
fn play(boot: bool) -> Option<()> {
    let open = |p: &str| File::open(p).ok(); let d = Dirs { dev: open("/dev")?, sys: open("/sys")?, run: open("/run")? };
    let n = |i: usize| u32::from_le_bytes(DATA[i..i + 4].try_into().unwrap()) as usize; if &DATA[..8] != b"TYLOGO1\0" { return None; }
    let (iw, ih, frames, looped, fps) = (n(8), n(12), n(16), n(20), n(24)); let mut pos = vec![]; let mut i = 28; for _ in 0..frames { let l = n(i); pos.push((i + 4, l)); i += 4 + l; }
    let mut p = vec![0u8; iw * ih * 3]; let (mut k, t0) = (0, Instant::now()); let mut s: Option<Screen> = None; let mut place = (0, 0, 0, 0); let mut tick = 0u64; let mut seen = None;
    loop {
        // Stays long enough under the maker's logo for the camera to flash twice, unless there is an error to show
        if boot { let stop = at(&d.run, "tyronne/logo-stop", libc::O_RDONLY).is_some(); let shown = seen.map_or(Duration::ZERO, |t: Instant| t.elapsed());
            if t0.elapsed() > Duration::from_secs(120) || (stop && (shown > HOLD || t0.elapsed() > Duration::from_secs(12) || text(&d.run, "tyronne/logo-stop") == "now")) { return Some(()); } }
        let (a, l) = pos[k]; if let Ok(x) = miniz_oxide::inflate::decompress_to_vec_zlib(&DATA[a..a + l]) { if x.len() == p.len() { for (q, v) in p.iter_mut().zip(x) { *q ^= v; } } }
        k += 1; if k == frames { k = looped + 1; }
        // The graphics driver replaces the firmware's screen part-way through start-up
        let now = text(&d.sys, "class/graphics/fb0/name");
        if s.as_ref().is_none_or(|s| s.name != now) { s = screen(&d, boot); if let Some(s) = &s {
            let w = if boot { s.w * 62 / 100 } else { s.w * 2 / 5 }; let h = w * ih / iw; let mut y = s.h / 50;
            if boot { clear(s); y = maker(&d, s).map_or(s.h * 11 / 20, |b| b + s.h / 40).min(s.h.saturating_sub(h + s.h / 50)); } place = ((s.w - w) / 2, y, w, h); } }
        if boot && tick % (fps as u64 * 2) == 1 { if let Some(s) = &s { maker(&d, s); } }
        if s.is_some() && seen.is_none() { seen = Some(Instant::now()); }
        if let Some(s) = &s { draw(s, &p, iw, ih, place.0, place.1, place.2, place.3); }
        tick += 1; let due = t0 + Duration::from_millis(tick * 1000 / fps as u64); std::thread::sleep(due.saturating_duration_since(Instant::now()).max(Duration::from_millis(5)));
    }
}
fn main() {
    let boot = std::env::args().nth(1).as_deref() == Some("boot");
    if !boot { unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL); } }
    let _ = play(boot);
}
