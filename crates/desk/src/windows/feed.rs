//! The picture of a screen straight from the graphics card, as programs for sharing a screen get it. Asking the screen itself with BitBlt takes 270 ms for 2560 by 1440 pixels
//! on some PCs with two graphics cards, and every step of a task needs several pictures.
//!
//! It is only open while somebody asks for pictures: an open feed can cost a game in full screen some of its frames.
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use dive_types::{Area, Picture};
use parking_lot::{Condvar, Mutex};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED};
use windows::Win32::Graphics::Dxgi::*;
use windows::core::Interface;

/// seconds without a question after which it is closed
const KEEPS: Duration = Duration::from_secs(3);
/// how long the first picture may take
const FIRST: u32 = 120;
/// after it could not be opened, nobody tries again for so long
const SULKS: Duration = Duration::from_secs(20);

struct Feed {
    mon: Area,
    context: ID3D11DeviceContext,
    from: IDXGIOutputDuplication,
    /// the last picture, where the processor can read it
    copy: ID3D11Texture2D,
    w: usize,
    h: usize,
    used: Instant,
}
// only ever used under the lock of FEEDS
unsafe impl Send for Feed {}

#[derive(Default)]
struct Feeds {
    open: Vec<Feed>,
    failed: Vec<(Area, Instant)>,
}
static FEEDS: Mutex<Feeds> = Mutex::new(Feeds { open: Vec::new(), failed: Vec::new() });
static ASKED: Condvar = Condvar::new();

impl Feed {
    fn open(mon: Area) -> windows::core::Result<Self> {
        unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
            let none = || windows::core::Error::from(DXGI_ERROR_NOT_FOUND);
            // a screen belongs to one graphics card, and only that one can show what is on it
            let (adapter, output) = (0..).map_while(|i| factory.EnumAdapters1(i).ok())
                .find_map(|a| (0..).map_while(|i| a.EnumOutputs(i).ok()).find(|o| o.GetDesc().is_ok_and(|d| d.AttachedToDesktop.as_bool() && crate::win::area(d.DesktopCoordinates) == mon)).map(|o| (a, o))).ok_or_else(none)?;
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(&adapter, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
            let (device, context) = (device.ok_or_else(none)?, context.ok_or_else(none)?);
            let from = output.cast::<IDXGIOutput1>()?.DuplicateOutput(&device)?;
            let about = from.GetDesc();
            if ![DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED].contains(&about.Rotation) { return Err(none()) } // a screen on its side comes lying down
            let (w, h) = (about.ModeDesc.Width, about.ModeDesc.Height);
            if (w as i32, h as i32) != (mon.2 - mon.0, mon.3 - mon.1) { return Err(none()) }
            let mut copy = None;
            device.CreateTexture2D(&D3D11_TEXTURE2D_DESC {
                Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0,
            }, None, Some(&mut copy))?;
            let mut feed = Self { mon, context, from, copy: copy.ok_or_else(none)?, w: w as usize, h: h as usize, used: Instant::now() };
            // the first one may come without a picture in it
            let begun = Instant::now();
            while !feed.next(FIRST)? { if begun.elapsed().as_millis() as u32 > FIRST * 2 { return Err(none()) } }
            Ok(feed)
        }
    }
    /// Takes over what is new since the last time. False when nothing is.
    fn next(&mut self, wait: u32) -> windows::core::Result<bool> {
        unsafe {
            let (mut about, mut got) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
            match self.from.AcquireNextFrame(wait, &mut about, &mut got) {
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(false),
                done => done?,
            }
            let new = about.LastPresentTime != 0; // otherwise only the mouse has moved
            if new && let Some(got) = got { self.context.CopyResource(&self.copy, &got.cast::<ID3D11Texture2D>()?) }
            self.from.ReleaseFrame()?;
            Ok(new)
        }
    }
    fn read<T>(&mut self, f: impl FnOnce(&[u8], usize, usize, usize) -> T) -> windows::core::Result<T> {
        self.next(0)?;
        self.used = Instant::now();
        unsafe {
            let mut at = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(&self.copy, 0, D3D11_MAP_READ, 0, Some(&mut at))?;
            let out = f(std::slice::from_raw_parts(at.pData as *const u8, at.RowPitch as usize * self.h), at.RowPitch as usize, self.w, self.h);
            self.context.Unmap(&self.copy, 0);
            Ok(out)
        }
    }
}

/// Lets go of the feeds nobody asks any more.
fn tidies() {
    static ONE: OnceLock<()> = OnceLock::new();
    ONE.get_or_init(|| {
        std::thread::spawn(|| loop {
            let mut all = FEEDS.lock();
            if all.open.is_empty() { ASKED.wait(&mut all) } else { ASKED.wait_for(&mut all, KEEPS / 2); }
            all.open.retain(|f| f.used.elapsed() < KEEPS);
        });
    });
}

/// None when this screen gives no feed: a second session on the same PC, a screen on its side, or too many programs that share it. Then somebody else has to take the picture.
fn from<T>(mon: Area, f: impl FnOnce(&[u8], usize, usize, usize) -> T) -> Option<T> {
    tidies();
    let mut all = FEEDS.lock();
    let mut f = Some(f);
    for _ in 0..2 {
        let i = match all.open.iter().position(|f| f.mon == mon) {
            Some(i) => i,
            None => {
                all.failed.retain(|f| f.1.elapsed() < SULKS);
                if all.failed.iter().any(|f| f.0 == mon) { return None }
                match Feed::open(mon) {
                    Ok(feed) => { all.open.push(feed); ASKED.notify_all(); all.open.len() - 1 }
                    Err(_) => { all.failed.push((mon, Instant::now())); return None }
                }
            }
        };
        let mut out = None;
        let done = all.open[i].read(|px, pitch, w, h| if let Some(f) = f.take() { out = Some(f(px, pitch, w, h)) });
        if done.is_ok() { return out }
        all.open.remove(i); // another resolution, or the screen for signing in was there: a new one may do
    }
    None
}

/// A part of this screen, with all that Dive shows there.
pub fn picture(mon: Area, part: Area) -> Option<Picture> {
    from(mon, |px, pitch, w, h| {
        let (l, t) = ((part.0 - mon.0).max(0) as usize, (part.1 - mon.1).max(0) as usize);
        let (wide, high) = (((part.2 - part.0).max(1) as usize).min(w.saturating_sub(l)), ((part.3 - part.1).max(1) as usize).min(h.saturating_sub(t)));
        let mut out = Picture::new(wide, high);
        if out.rgb.is_empty() { return out }
        let one = |to: &mut [u8], from: &[u8]| for (to, from) in to.chunks_exact_mut(wide * 3).zip(from.chunks(pitch)) {
            for (o, i) in to.as_chunks_mut::<3>().0.iter_mut().zip(from[l * 4..].as_chunks::<4>().0) { *o = [i[2], i[1], i[0]] }
        };
        let px = &px[t * pitch..];
        if wide * high < 500_000 { one(&mut out.rgb, px); return out }
        let rows = high.div_ceil(4);
        std::thread::scope(|s| for (to, from) in out.rgb.chunks_mut(rows * wide * 3).zip(px.chunks(rows * pitch)) { s.spawn(move || one(to, from)); });
        out
    })
}
/// A tiny gray copy of it.
pub fn small(mon: Area, wide: usize, high: usize) -> Option<Vec<u8>> {
    from(mon, |px, pitch, w, h| (0..wide * high).map(|i| {
        let at = (i / wide) * h / high * pitch + (i % wide) * w / wide * 4;
        px.get(at..at + 4).and_then(|p| p.as_array()).map_or(0, crate::screen::gray)
    }).collect())
}
