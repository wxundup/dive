//! Files made here are read again here. With LibreOffice on the PC and `--ignored`, that opens them too.
use dive_office::{change_document, change_sheet, document, read, sheet};
use dive_types::json;

fn folder(name: &str) -> std::path::PathBuf {
    let f = std::env::temp_dir().join(format!("dive-office-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&f).unwrap();
    f
}
#[track_caller]
fn has(text: &str, wanted: &str) { assert!(text.contains(wanted), "“{wanted}” is missing in:\n{text}") }

fn countries() -> dive_types::Value {
    json!([{"name": "Countries", "rows": [["Country", "Population", "Area (km²)", "Density", "Share", "Since"], ["Denmark", 5961249, 42951, "=B2/C2", "=B2/B$5", "2026-03-14"], ["Sweden", 10551707, 407284, "=B3/C3", "=B3/B$5", "2026-03-15"], ["Iceland", "383,726", 102775, "=B4/C4", "=B4/B$5", "2026-03-16"],
        ["Total", "=SUM(B2:B4)", "=SUM(C2:C4)", "=B5/C5", "=SUM(E2:E4)", null]], "formats": {"D": "0.0", "E": "0%"}, "chart": {"kind": "column", "title": "People per km²", "names": "A2:A4", "values": "D2:D4"}},
        {"name": "Notes", "rows": [["Phone", "007"], ["Sum of all", "=Countries!B5"], ["Broken", "=B99/0"], ["Look up", "=XLOOKUP(\"Sweden\",Countries!A2:A4,Countries!B2:B4)"], ["Rate", "12.5%"], ["Price", "$1,200.50"], ["Year", 2026]]}])
}

#[test]
fn a_sheet_with_results() {
    let f = folder("sheet");
    let said = sheet(&f.join("countries.xlsx"), &countries()).unwrap();
    for w in ["2 | Denmark | 5961249 | 42951 | 138.79", "| 2026-03-14", "5 | Total | 16896682 | 553010 |", "B5 =SUM(B2:B4)", "D2 =B2/C2 and the same down to D5", "Sheet “Notes”, 7 rows", "1 | Phone | 007", "2 | Sum of all | 16896682", "4 | Look up | 10551707", "5 | Rate | 0.125", "6 | Price | 1200.5", "7 | Year | 2026", "Look at these cells: B3 in “Notes” gives #DIV/0!"] { has(&said, w) }
    has(&read(&f.join("countries.xlsx").to_string_lossy(), "notes", 1).unwrap(), "Sheet “Notes”");
    has(&read(&f.join("countries.xlsx").to_string_lossy(), "x", 1).unwrap_err(), "It has: Countries, Notes");
    assert!(sheet(&f.join("x.xlsx"), &json!([])).is_err() && sheet(&f.join("x.xlsx"), &json!([{"rows": []}])).is_err());
    let two = json!([{"rows": [["Day", "Customer", "Paid", "Note"], ["2026-11-03", "Hale & Sons", 358, "Paid late, and only after the second reminder went out to them"], ["2026-11-09", "Tern Cafe", 490, ""], [], ["Item", "Pieces"], ["Lamp", 23], ["Not counted: one lamp that came back broken and was sent out once more in December"]], "chart": {"title": "Paid", "names": "B2:B3", "values": "C2:C3"}}]);
    let said = sheet(&f.join("two.xlsx"), &two).unwrap();
    has(&said, "Charts in it: column “Paid” in “Sheet1”");
    has(&read(&f.join("two.xlsx").to_string_lossy(), "", 1).unwrap(), "Charts in the file: 1");
    if let Ok(look) = std::env::var("DIVE_OFFICE_LOOK") { std::fs::copy(f.join("two.xlsx"), std::path::Path::new(&look).join("two.xlsx")).unwrap(); }
    let _ = std::fs::remove_dir_all(f);
}

const TEXT: &str = "# Offer for the garden show\n\nDear **Marco**, here is *what* it takes & costs. See [our page](https://example.com/a?b=1&c=2) or write to [us](mailto:a@example.com).\n\n## What you get\n\n1. A stand of 6 m²\n2. Two people\n   - one for plants\n   - one for ~~tea~~ coffee\n3. Setup\n\n| Part | Price |\n|:--|--:|\n| Stand | $4,800 |\n| **All** | $6,800 |\n\n> Valid until 30 April.\n\n```\nref = 2291\n\nend\n```\n\n---\n\n7. Seven\n8. Eight\n\n![A square](square.png)\n\n![Gone](gone.png)\n";

#[test]
fn a_document_that_reads_the_same() {
    let f = folder("document");
    image::RgbImage::from_pixel(300, 200, image::Rgb([200, 90, 40])).save(f.join("square.png")).unwrap();
    let said = document(&f.join("offer.docx"), TEXT, &|n| Some(f.join(n))).unwrap();
    has(&said, "1 pictures");
    has(&said, "gone.png");
    let text = read(&f.join("offer.docx").to_string_lossy(), "", 1).unwrap();
    for w in ["# Offer for the garden show", "Dear Marco, here is what it takes & costs. See our page or write to us.", "## What you get", "- A stand of 6 m²", "- one for tea coffee", "Part | Price", "All | $6,800", "Valid until 30 April.", "ref = 2291"] { has(&text, w) }
    assert!(document(&f.join("empty.docx"), "  ", &|_| None).is_err());
    let _ = std::fs::remove_dir_all(f);
}

/// Turns both into PDF with a LibreOffice that has a profile of its own, and leaves the files for a look: DIVE_OFFICE_LOOK names the folder.
#[test]
#[ignore = "needs LibreOffice"]
fn libreoffice_opens_them() {
    let f = std::env::var("DIVE_OFFICE_LOOK").map_or_else(|_| folder("look"), std::path::PathBuf::from);
    std::fs::create_dir_all(&f).unwrap();
    image::RgbImage::from_pixel(300, 200, image::Rgb([200, 90, 40])).save(f.join("square.png")).unwrap();
    sheet(&f.join("countries.xlsx"), &countries()).unwrap();
    document(&f.join("offer.docx"), TEXT, &|n| Some(f.join(n))).unwrap();
    let office = |name: &str, kind: &str, to: &std::path::Path| {
        std::fs::create_dir_all(to).unwrap();
        let out = std::process::Command::new(r"C:\Program Files\LibreOffice\program\soffice.com").arg(format!("-env:UserInstallation=file:///{}/profile", f.to_string_lossy().replace('\\', "/"))).args(["--headless", "--norestore", "--convert-to", kind, "--outdir"]).arg(to).arg(f.join(name)).output().unwrap();
        let made = to.join(name).with_extension(kind);
        assert!(made.is_file(), "{name}: {}", String::from_utf8_lossy(&out.stderr));
        made
    };
    for name in ["countries.xlsx", "offer.docx"] { office(name, "pdf", &f); }
    // the same files as LibreOffice writes them, changed here
    let (cells, rows) = (json!({"B3": 10_600_000, "G1": "Seen"}), [json!(["Norway", 5_627_400, 385_207, "=B5/C5", "=B5/B$6", "2026-03-17"])]);
    let theirs = office("countries.xlsx", "xlsx", &f.join("theirs"));
    let said = change_sheet(&theirs, &f.join("changed.xlsx"), "Countries", cells.as_object().unwrap(), &rows, Some(5)).unwrap();
    println!("{said}");
    has(&said, "6 | Total | 22572375 |");
    let theirs = office("offer.docx", "docx", &f.join("theirs"));
    change_document(&theirs, &f.join("changed.docx"), &[json!({"old": "here is what it takes", "new": "this is what it takes now"}), json!({"old": "$4,800", "new": "$5,000"})]).unwrap();
    for name in ["changed.xlsx", "changed.docx"] { office(name, "pdf", &f); }
}

/// A file with formats, a chart and formulas on two sheets is changed, and all of it goes along.
#[test]
fn a_sheet_they_have_is_changed() {
    let f = folder("change");
    let (file, one) = (f.join("costs.xlsx"), |v: dive_types::Value| v.as_object().unwrap().clone());
    let rows = json!([{"name": "Costs", "rows": [["Month", "Rent", "Food", "All", "Paid"], ["January", 800, 210.5, "=B2+C2", "2026-01-02"], ["February", 800, 190, "=B3+C3", "2026-02-02"], ["March", 820, 240, "=B4+C4", "2026-03-02"], ["Total", "=SUM(B2:B4)", "=SUM(C2:C4)", "=SUM(D2:D4)", null]], "chart": {"names": "A2:A4", "values": "D2:D4"}},
        {"name": "Year", "rows": [["All of it", "=Costs!D5"], ["March", "=Costs!D4"]], "header": 0}]);
    sheet(&file, &rows).unwrap();
    let said = change_sheet(&file, &file, "costs", &one(json!({"C2": 220, "A5": "Sum", "F1": "Note & more"})), &[json!(["April", 820, 230, "=B5+C5", "2026-04-02"]), json!(["May", 820, 200, "=B6+C6", "2026-05-02"])], Some(5)).unwrap();
    for w in ["2 | January | 800 | 220 | 1020 | 2026-01-02", "5 | April | 820 | 230 | 1050 | 2026-04-02", "6 | May | 820 | 200 | 1020 | 2026-05-02", "7 | Sum | 4060 | 1080 | 5140", "B7 =SUM(B2:B6)", "Note & more", "Changed: C2, A7, F1, A5"] { has(&said, w) }
    has(&read(&file.to_string_lossy(), "Year", 1).unwrap(), "| All of it | 5140");
    has(&read(&file.to_string_lossy(), "Year", 1).unwrap(), "B2 =Costs!D4");
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&file).unwrap()).unwrap();
    let mut chart = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("xl/charts/chart1.xml").unwrap(), &mut chart).unwrap();
    has(&chart, "$D$2:$D$6");
    // below the last row, in a sheet without such dates before
    let said = change_sheet(&file, &f.join("copy.xlsx"), "Year", &one(json!({"B4": "2026-12-24", "B5": "12%", "B2": null})), &[json!(["Half", "=B1/2"])], None).unwrap();
    for w in ["3 | Half | 2570", "4 |  | 2026-12-24", "5 |  | 0.12"] { has(&said, w) }
    has(&change_sheet(&file, &file, "x", &one(json!({"A1": 1})), &[], None).unwrap_err(), "Costs, Year");
    let _ = std::fs::remove_dir_all(f);
}

#[test]
fn a_document_they_have_is_changed() {
    let f = folder("words");
    let file = f.join("offer.docx");
    document(&file, TEXT, &|_| None).unwrap();
    let said = change_document(&file, &file, &[json!({"old": "Valid until 30 April.", "new": "Valid until 15 May."}), json!({"old": "Marco, here is what it takes", "new": "Dana, this is what it needs"}), json!({"old": "$4,800", "new": "$5,000"})]).unwrap();
    has(&said, "“$4,800” is now “$5,000”");
    let text = read(&file.to_string_lossy(), "", 1).unwrap();
    for w in ["Dear Dana, this is what it needs & costs.", "Valid until 15 May.", "Stand | $5,000"] { has(&text, w) }
    has(&change_document(&file, &file, &[json!({"old": "$5,000", "new": "$1"}), json!({"old": "nowhere", "new": "x"})]).unwrap_err(), "“nowhere”");
    has(&read(&file.to_string_lossy(), "", 1).unwrap(), "$5,000");
    let _ = std::fs::remove_dir_all(f);
}
