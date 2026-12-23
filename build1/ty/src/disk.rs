//! Partition table and firmware boot entry, written directly so no extra disk tools are needed.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;

pub fn crc32(d: &[u8]) -> u32 { !d.iter().fold(!0u32, |mut c, b| { c ^= *b as u32; for _ in 0..8 { c = if c & 1 == 1 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 }; } c }) }
pub const T_ESP: [u8; 16] = [0x28,0x73,0x2A,0xC1,0x1F,0xF8,0xD2,0x11,0xBA,0x4B,0x00,0xA0,0xC9,0x3E,0xC9,0x3B];
pub const T_LUKS: [u8; 16] = [0xCB,0x7C,0x7D,0xCA,0xED,0x63,0x53,0x4C,0x86,0x1C,0x17,0x42,0x53,0x60,0x59,0xCC];
#[derive(Clone)]
pub struct Part { pub kind: [u8; 16], pub id: [u8; 16], pub first: u64, pub last: u64, pub name: &'static str }

/// Protective MBR + main table, and the backup table for the end of the disk.
pub fn tables(sectors: u64, bs: usize, disk: [u8; 16], parts: &[Part]) -> (Vec<u8>, Vec<u8>, u64) {
    let mut ents = vec![0u8; 128 * 128];
    for (i, p) in parts.iter().enumerate() {
        let e = &mut ents[i * 128..(i + 1) * 128];
        e[..16].copy_from_slice(&p.kind); e[16..32].copy_from_slice(&p.id);
        e[32..40].copy_from_slice(&p.first.to_le_bytes()); e[40..48].copy_from_slice(&p.last.to_le_bytes());
        for (j, c) in p.name.encode_utf16().take(35).enumerate() { e[56 + j * 2..58 + j * 2].copy_from_slice(&c.to_le_bytes()); }
    }
    let es = (128 * 128usize).div_ceil(bs) as u64;
    let head = |me: u64, other: u64, at: u64| {
        let mut h = vec![0u8; bs];
        h[..8].copy_from_slice(b"EFI PART"); h[8..12].copy_from_slice(&0x10000u32.to_le_bytes()); h[12..16].copy_from_slice(&92u32.to_le_bytes());
        for (o, v) in [(24, me), (32, other), (40, 2 + es), (48, sectors - es - 2), (72, at)] { h[o..o + 8].copy_from_slice(&v.to_le_bytes()); }
        h[56..72].copy_from_slice(&disk);
        for (o, v) in [(80, 128u32), (84, 128), (88, crc32(&ents))] { h[o..o + 4].copy_from_slice(&v.to_le_bytes()); }
        let c = crc32(&h[..92]); h[16..20].copy_from_slice(&c.to_le_bytes()); h
    };
    let mut a = vec![0u8; bs];
    a[446 + 1..446 + 8].copy_from_slice(&[0, 2, 0, 0xEE, 0xFF, 0xFF, 0xFF]); a[454..458].copy_from_slice(&1u32.to_le_bytes());
    a[458..462].copy_from_slice(&(((sectors - 1).min(0xFFFF_FFFF)) as u32).to_le_bytes()); a[510] = 0x55; a[511] = 0xAA;
    a.extend(head(1, sectors - 1, 2)); let mut pad = ents.clone(); pad.resize(es as usize * bs, 0); a.extend(&pad);
    let mut b = pad; b.extend(head(sectors - 1, 1, sectors - 1 - es));
    (a, b, sectors - 1 - es)
}
pub fn write_tables(dev: &str, bs: usize, t: &(Vec<u8>, Vec<u8>, u64)) -> io::Result<()> {
    let mut f = OpenOptions::new().read(true).write(true).open(dev)?;
    f.write_all(&t.0)?; f.seek(SeekFrom::Start(t.2 * bs as u64))?; f.write_all(&t.1)?; f.sync_all()?;
    crate::check(unsafe { libc::ioctl(f.as_raw_fd(), 0x125F as _) }).map(|_| ())
}
pub fn zero(dev: &str, from: u64, len: u64) -> io::Result<()> {
    let mut f = OpenOptions::new().write(true).open(dev)?; f.seek(SeekFrom::Start(from))?;
    let z = vec![0u8; 1 << 20]; let mut n = 0; while n < len { let k = (len - n).min(1 << 20) as usize; f.write_all(&z[..k])?; n += k as u64; } f.sync_all()
}
/// Reads 2000 places spread over the whole drive. One byte that is not zero means the erase did not work.
pub fn looks_empty(dev: &str, len: u64) -> io::Result<()> {
    let mut f = File::open(dev)?; let mut b = vec![0u8; 64 << 10]; let last = len.saturating_sub(b.len() as u64);
    for i in 0..=2000u64 { let at = (last as u128 * i as u128 / 2000) as u64 & !4095; f.seek(SeekFrom::Start(at))?; f.read_exact(&mut b)?;
        if b.iter().any(|x| *x != 0) { return Err(io::Error::other(format!("old data is still there at {} MB", at >> 20))); } }
    Ok(())
}
const VARS: &str = "/sys/firmware/efi/efivars"; const GLOBAL: &str = "8be4df61-93ca-11d2-aa0d-00e098032b8c";
fn path(n: &str) -> String { format!("{VARS}/{n}-{GLOBAL}") }
pub fn var(n: &str) -> Option<Vec<u8>> { fs::read(path(n)).ok().filter(|d| d.len() >= 4).map(|d| d[4..].to_vec()) }
pub fn set_var(n: &str, d: &[u8]) -> io::Result<()> { let mut b = 7u32.to_le_bytes().to_vec(); b.extend(d); File::create(path(n))?.write_all(&b) }
pub const OUR_FILE: &str = "\\EFI\\BOOT\\BOOTX64.EFI";
/// Names of the standard firmware variables, without their id.
pub fn var_names() -> Vec<String> { fs::read_dir(VARS).into_iter().flatten().flatten().filter_map(|e| Some(e.file_name().to_string_lossy().strip_suffix(&format!("-{GLOBAL}"))?.to_string())).collect() }
fn numbered(n: &str, kind: &str) -> bool { n.strip_prefix(kind).is_some_and(|h| h.len() == 4 && h.bytes().all(|b| b.is_ascii_hexdigit())) }
pub fn is_boot(n: &str) -> bool { numbered(n, "Boot") }
/// Programs or drivers the firmware would run before any system starts
pub fn is_early(n: &str) -> bool { ["Driver", "SysPrep", "OsRecovery"].iter().any(|k| numbered(n, k) || n == format!("{k}Order")) }
/// For an entry that loads a file from a drive: the partition id and the file.
pub fn loader(d: &[u8]) -> Option<([u8; 16], String)> {
    let end = d.get(6..)?.chunks_exact(2).position(|c| c == [0, 0])? * 2 + 8; let stop = (end + u16::from_le_bytes([d[4], d[5]]) as usize).min(d.len());
    let (mut i, mut id, mut file) = (end, None, String::new());
    while i + 4 <= stop { let n = u16::from_le_bytes([d[i + 2], d[i + 3]]) as usize; if n < 4 || i + n > stop || d[i] == 0x7F { break; }
        if d[i] == 4 && d[i + 1] == 1 && n >= 42 { id = d[i + 24..i + 40].try_into().ok(); }
        if d[i] == 4 && d[i + 1] == 4 { file += &String::from_utf16_lossy(&d[i + 4..i + n].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect::<Vec<_>>()); }
        i += n; }
    id.filter(|_| !file.is_empty()).map(|i| (i, file))
}
/// Deletes every early program and returns their names.
pub fn drop_early() -> Vec<String> { var_names().into_iter().filter(|n| is_early(n) && fs::remove_file(path(n)).is_ok()).collect() }
pub fn entry_name(d: &[u8]) -> String { String::from_utf16_lossy(&d.get(6..).unwrap_or(&[]).chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect::<Vec<_>>()) }
pub fn entry(name: &str, num: u32, bs: u64, p: &Part, file: &str) -> Vec<u8> {
    let u = |s: &str| s.encode_utf16().chain([0]).flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>();
    let _ = bs; let mut dp = vec![4u8, 1, 42, 0]; dp.extend(num.to_le_bytes()); dp.extend(p.first.to_le_bytes()); dp.extend((p.last - p.first + 1).to_le_bytes()); dp.extend(p.id); dp.extend([2, 2]);
    let f = u(file); dp.extend([4, 4]); dp.extend(((f.len() + 4) as u16).to_le_bytes()); dp.extend(f); dp.extend([0x7F, 0xFF, 4, 0]);
    let mut o = 1u32.to_le_bytes().to_vec(); o.extend((dp.len() as u16).to_le_bytes()); o.extend(u(name)); o.extend(dp); o
}
/// Puts Tyronne OS first and removes the Windows entries. Returns what was removed.
pub fn boot_first(new: &[u8], drop: &dyn Fn(&[u8]) -> bool) -> io::Result<Vec<String>> {
    let order: Vec<u16> = var("BootOrder").unwrap_or_default().chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let mut all: Vec<u16> = fs::read_dir(VARS)?.flatten().filter_map(|e| { let n = e.file_name().to_string_lossy().into_owned(); let h = n.strip_prefix("Boot")?.strip_suffix(&format!("-{GLOBAL}"))?.to_string(); (h.len() == 4).then(|| u16::from_str_radix(&h, 16).ok())? }).collect();
    let mut gone = vec![]; let mut dead = vec![];
    for n in &all { let v = format!("Boot{n:04X}"); let raw = var(&v).unwrap_or_default(); let name = entry_name(&raw); if drop(&raw) { if fs::remove_file(path(&v)).is_ok() { gone.push(name); } dead.push(*n); } }
    all.retain(|n| !dead.contains(n));
    let me = (0..).find(|n| !all.contains(n)).unwrap();
    set_var(&format!("Boot{me:04X}"), new)?;
    let mut o = vec![me]; o.extend(order.iter().filter(|n| !dead.contains(n) && **n != me));
    set_var("BootOrder", &o.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<_>>())?;
    if var("BootOrder").is_none_or(|d| d.get(..2) != Some(&me.to_le_bytes()[..])) { return Err(io::Error::other("the firmware did not keep the start order")); }
    Ok(gone)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn finds_old_data() { let p = std::env::temp_dir().join(format!("ty-empty-{}", std::process::id())); let q = p.to_str().unwrap(); let n = 40u64 << 20;
        fs::write(&p, vec![0u8; n as usize]).unwrap(); assert!(looks_empty(q, n).is_ok()); let mut f = OpenOptions::new().write(true).open(&p).unwrap(); f.seek(SeekFrom::Start(n / 2)).unwrap(); f.write_all(b"old").unwrap(); assert!(looks_empty(q, n).is_err()); zero(q, 0, n).unwrap(); assert!(looks_empty(q, n).is_ok()); fs::remove_file(&p).unwrap(); }
    #[test] fn crc() { assert_eq!(crc32(b"123456789"), 0xCBF4_3926); }
    #[test] fn name_round_trip() { let p = Part { kind: T_ESP, id: [1; 16], first: 2048, last: 4095, name: "X" }; let e = entry("Tyronne OS", 1, 512, &p, OUR_FILE); assert_eq!(entry_name(&e), "Tyronne OS"); assert_eq!(loader(&e), Some(([1; 16], OUR_FILE.to_string()))); assert_eq!(loader(&e[..30]), None); assert!(is_early("Driver0001") && is_early("SysPrepOrder") && !is_early("Boot0001") && is_boot("Boot00FF")); }
    /// Writes a sample disk image so an outside tool can check the table.
    #[test] fn sample() {
        let Ok(to) = std::env::var("TY_SAMPLE") else { return };
        let n = 200u64 * 2048; let p = [Part { kind: T_ESP, id: [1; 16], first: 2048, last: 100 * 2048 - 1, name: "TYSTART" }, Part { kind: T_LUKS, id: [2; 16], first: 100 * 2048, last: n - 2049, name: "TYDATA" }];
        let t = tables(n, 512, [3; 16], &p); let mut f = File::create(to).unwrap(); f.set_len(n * 512).unwrap(); f.write_all(&t.0).unwrap(); f.seek(SeekFrom::Start(t.2 * 512)).unwrap(); f.write_all(&t.1).unwrap();
    }
}
