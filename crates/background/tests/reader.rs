//! The PowerShell that stays to read scripts: it comes back whatever happens to it, and one script cannot spoil the next.
use dive_background::*;
use dive_types::json;

fn how(script: &str) -> &'static str {
    let job = realpath(&std::env::temp_dir().to_string_lossy()).unwrap() + "\\dive_reader";
    match gate("PowerShell", &json!({"command": script}), &job, &mut Places::new(&[&job])) {
        Ok(_) => "allow",
        Err(Stop::Ask { .. }) => "ask",
        Err(Stop::No(_)) => "no",
        Err(Stop::Broke(_)) => "broke",
    }
}
/// The PowerShell this test program has started. Asked with one that is not counted.
fn reader(also: &str) -> String {
    let me = std::process::id();
    let script = format!("$p = @(Get-CimInstance Win32_Process -Filter \"ParentProcessId={me} AND Name='powershell.exe'\" | Where-Object ProcessId -ne $PID); $p.Count; {also}");
    let out = std::os::windows::process::CommandExt::creation_flags(&mut std::process::Command::new("powershell.exe"), 0x08000000).args(["-NoProfile", "-NonInteractive", "-Command", &script]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().into()
}

#[test]
fn it_stays_and_comes_back() {
    assert_eq!(how("Get-Date"), "allow");
    assert_eq!(how("Get-ChildItem C:\\Users\\Test\\Documents"), "allow");
    let seen = reader("($p | ForEach-Object { (Get-Process -Id $_.ProcessId).WorkingSet64 / 1MB }) -join ','");
    println!("one reader, MB: {seen}");
    assert!(seen.starts_with('1'), "one process for all: {seen}");
    // somebody ends it
    reader("$p | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }");
    assert_eq!(how("Get-Date"), "allow", "it was started again");
    assert_eq!(how("Remove-Item x"), "ask");
    // what one script does to the reader never reaches the next
    for odd in ["function Facts { @{bad=0} }", "function D { }; function Kind { 'x' }", "exit", "}; exit; {", "'", "\"$(", "@'\nx", "configuration A { Node x { } }", "[Console]::Out.WriteLine('1 e30=')", "\u{0}", "\u{2028}\r\n\r\n", "class A { }", "enum E { a }", "data x { 1 }", "#requires -Version 99\nGet-Date"] {
        assert_ne!(how(&format!("{odd}\nRemove-Item x")), "allow", "{odd}");
        assert_eq!(how("Get-Date"), "allow", "after {odd}");
        assert_eq!(how("Remove-Item x"), "ask", "after {odd}");
    }
    end_reader();
    assert_eq!(how("Get-Date"), "allow");
    end_reader();
    assert_eq!(reader(""), "0", "nothing stays behind");
}

#[test]
#[ignore = "takes more than a minute"]
fn it_goes_when_nothing_is_asked() {
    assert_eq!(how("Get-Date"), "allow");
    assert!(reader("").starts_with('1'));
    std::thread::sleep(std::time::Duration::from_secs(66));
    assert_eq!(reader(""), "0");
    assert_eq!(how("Get-Date"), "allow", "and comes back");
    end_reader();
}
