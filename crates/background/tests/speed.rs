//! How long a decision takes. cargo test --release --test speed -- --ignored --nocapture
#![cfg(windows)]
use dive_background::*;
use dive_types::json;
use std::time::Instant;

fn each(name: &str, n: u32, mut f: impl FnMut()) {
    f();
    let t = Instant::now();
    (0..n).for_each(|_| f());
    println!("{name:34} {:10.1} us", t.elapsed().as_secs_f64() * 1e6 / n as f64);
}

#[test]
#[ignore = "a measurement"]
fn speed() {
    let top = realpath(&std::env::temp_dir().to_string_lossy()).unwrap();
    let job = format!("{top}\\dive_speed");
    let mut p = Places::new(&[&job]);
    let mut run = |name: &str, n, tool: &str, given: dive_types::Value| each(name, n, || drop(gate(tool, &given, &job, &mut p)));
    run("Read, a file that is there", 2000, "Read", json!({"file_path": "C:\\Windows\\win.ini"}));
    run("Write, a new file of its own", 2000, "Write", json!({"file_path": "sub\\deeper\\a.md", "content": "x"}));
    run("Write elsewhere (asks)", 2000, "Write", json!({"file_path": "C:\\Users\\Test\\Documents\\a.md", "content": "x"}));
    run("WebFetch", 2000, "WebFetch", json!({"url": "https://example.com/a/b.html?page=2"}));
    run("Press a button", 2000, "mcp__windows__press", json!({"window": "Shop", "control": "button \"Next\""}));
    run("Refused by its words", 2000, "PowerShell", json!({"command": "iex 'x'"}));
    each("realpath, not there yet", 2000, || drop(realpath("C:\\Users\\Test\\Documents\\x\\a.md")));
    let script = "$d = 'C:\\Users\\Test\\Documents'; Get-ChildItem $d -Recurse -File | Where-Object { $_.Length -gt 1MB } | Sort-Object Length -Descending | Select-Object -First 10 FullName, Length";
    let t = Instant::now();
    let _ = parse("Get-Date");
    println!("{:34} {:10.1} ms", "PowerShell, the first script", t.elapsed().as_secs_f64() * 1e3);
    run("PowerShell, a script after that", 200, "PowerShell", json!({"command": script}));
    run("PowerShell, 20,000 characters", 10, "PowerShell", json!({"command": format!("{script}\n{}", "Get-ChildItem 'C:\\Users\\Test\\Documents\\some folder' | Select-Object Name\n".repeat(270))}));
    end_reader();
}
