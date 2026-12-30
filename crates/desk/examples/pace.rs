//! How long a look at the window in front takes, part by part. Prints numbers only, nothing of what is on the screen.
use dive_desk::screen::{Eyes, grab, screens};
use std::time::Instant;

fn main() {
    dive_desk::dpi_aware();
    let ms = |f: &mut dyn FnMut()| {
        let mut all: Vec<f64> = (0..9).map(|_| { let t = Instant::now(); f(); t.elapsed().as_secs_f64() * 1000.0 }).collect();
        all.sort_by(f64::total_cmp);
        format!("{:6.1} ms (longest {:.1})", all[4], all[8])
    };
    let eyes = Eyes::new();
    let mon = screens()[0];
    println!("screen {} x {}", mon.2 - mon.0, mon.3 - mon.1);
    let first = eyes.look(2.0, None, &[]);
    println!("controls {}", first.elements.len());
    #[cfg(windows)]
    {
        let old = || { let dc = unsafe { windows::Win32::Graphics::Gdi::GetDC(None) }; let p = dive_desk::screen::grab_from(dc, mon); unsafe { windows::Win32::Graphics::Gdi::ReleaseDC(None, dc) }; p };
        let (a, b) = (grab(mon), old());
        let off = a.rgb.iter().zip(&b.rgb).filter(|(a, b)| a.abs_diff(**b) > 8).count() as f64 / a.rgb.len() as f64;
        println!("both ways alike but for {:.2} % of the picture, black {:.1} %", off * 100.0, a.rgb.iter().filter(|p| **p == 0).count() as f64 / a.rgb.len() as f64 * 100.0);
        println!("the old way {}", ms(&mut || { old(); }));
        std::thread::sleep(std::time::Duration::from_secs(6));
        let t = Instant::now(); grab(mon); println!("the first one after a rest {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
    }
    println!("picture  {}", ms(&mut || { grab(mon); }));
    println!("look     {}", ms(&mut || { eyes.look(0.8, None, &[]); }));
    let each: Vec<String> = (0..12).map(|_| { let t = Instant::now(); let v = eyes.look(0.8, None, &[]); format!("{:.0} ({})", t.elapsed().as_secs_f64() * 1000.0, v.elements.len()) }).collect();
    println!("looks one by one, with the number of controls: {}", each.join(", "));
    println!("settle   {}", ms(&mut || { let _ = eyes.settle(&|| Ok(()), 0.9); }));
    let mut view = eyes.look(0.8, None, &[]);
    println!("jpeg     {}", ms(&mut || { view.jpeg.clear(); view.picture(dive_types::WIDTH); }));
}
