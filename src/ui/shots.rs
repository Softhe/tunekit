//! Review helper: with `TUNEKIT_SHOTS=<dir>`, visit every page, save a PNG
//! of each, then exit. Used to review the interface without Windows.

use super::{App, Page};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub struct Shots {
    dir: PathBuf,
    index: usize,
    since: Option<f64>,
    pending: Arc<Mutex<Option<bool>>>,
}

const PAGES: &[Page] = &[
    Page::Overview,
    Page::Graphics,
    Page::Amd,
    Page::Interrupts,
    Page::Displays,
    Page::Power,
    Page::Scheduling,
    Page::Priorities,
    Page::Compatibility,
    Page::Memory,
];

/// Window size for screenshots from `TUNEKIT_SHOTS_SIZE`: `WIDTHxHEIGHT` in
/// points, or `min` for the smallest window the app allows. Only read when
/// `TUNEKIT_SHOTS` is set.
pub fn window_size() -> Option<[f32; 2]> {
    std::env::var_os("TUNEKIT_SHOTS")?;
    let s = std::env::var("TUNEKIT_SHOTS_SIZE").ok()?;
    if s.eq_ignore_ascii_case("min") {
        return Some(super::MIN_WINDOW);
    }
    let (w, h) = s.split_once(['x', 'X'])?;
    Some([w.trim().parse().ok()?, h.trim().parse().ok()?])
}

/// Settings file for a screenshot run, inside the screenshot folder.
pub fn persistence_path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("TUNEKIT_SHOTS")?).join("settings.ron"))
}

impl Shots {
    pub fn from_env() -> Option<Self> {
        let dir = PathBuf::from(std::env::var_os("TUNEKIT_SHOTS")?);
        std::fs::create_dir_all(&dir).ok()?;
        Some(Shots {
            dir,
            index: 0,
            since: None,
            pending: Arc::new(Mutex::new(None)),
        })
    }
}

pub fn step(app: &mut App, ctx: &egui::Context) {
    let Some(shots) = &mut app.shots else { return };
    ctx.request_repaint();
    let now = ctx.input(|i| i.time);
    if shots.index >= PAGES.len() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        return;
    }
    let page = PAGES[shots.index];
    // A page the app doesn't offer on this machine (AMD without an AMD GPU)
    // would capture whichever page the app falls back to; skip it and say so.
    if page == Page::Amd && shots.since.is_none() {
        match app.gpus.ready() {
            None => return,
            Some(g) if !g.has_amd() => {
                log(
                    &shots.dir,
                    &format!("skipped {page:?}: no AMD display adapter"),
                );
                shots.index += 1;
                return;
            }
            Some(_) => {}
        }
    }
    app.page = page;
    let pending = *shots.pending.lock().unwrap();
    match pending {
        Some(true) => {
            // Saved; advance.
            *shots.pending.lock().unwrap() = None;
            shots.index += 1;
            shots.since = None;
        }
        Some(false) => {}
        None => {
            let since = *shots.since.get_or_insert(now);
            if now - since > 1.5 {
                *shots.pending.lock().unwrap() = Some(false);
                let path = shots.dir.join(
                    format!("{:02}-{:?}.png", shots.index, PAGES[shots.index]).to_lowercase(),
                );
                let flag = shots.pending.clone();
                let dir = shots.dir.clone();
                ctx.request_screenshot(move |img| {
                    if let Err(e) = std::fs::write(&path, png(&img)) {
                        log(&dir, &format!("could not write {}: {e}", path.display()));
                    }
                    *flag.lock().unwrap() = Some(true);
                });
            }
        }
    }
}

/// Notes about the run (skipped pages, failed writes) go to `shots.log` in
/// the screenshot folder, since the app has no console.
fn log(dir: &std::path::Path, line: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("shots.log"))
    {
        let _ = writeln!(f, "{line}");
    }
}

/// Minimal PNG encoder (RGBA, stored deflate blocks).
fn png(img: &egui::ColorImage) -> Vec<u8> {
    let (w, h) = (img.size[0] as u32, img.size[1] as u32);
    let mut raw = Vec::with_capacity((w as usize * 4 + 1) * h as usize);
    for y in 0..h as usize {
        raw.push(0);
        for p in &img.pixels[y * w as usize..(y + 1) * w as usize] {
            raw.extend_from_slice(&p.to_array());
        }
    }
    let mut z = vec![0x78, 0x01];
    let chunks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (i, c) in chunks.iter().enumerate() {
        z.push(u8::from(i == chunks.len() - 1));
        let len = c.len() as u16;
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(c);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());

    let mut out = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    for (ty, data) in [(b"IHDR", &ihdr), (b"IDAT", &z), (b"IEND", &Vec::new())] {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut c = Vec::from(&ty[..]);
        c.extend_from_slice(data);
        out.extend_from_slice(&c);
        out.extend_from_slice(&crc32(&c).to_be_bytes());
    }
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}
