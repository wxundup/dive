use dive_live::util::Args;

fn main() {
    // the models and speech models live in the Python version's folder
    if std::env::var_os("DIVE_HOME").is_none() {
        let beside = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../dive");
        if let Ok(home) = beside.canonicalize() {
            // canonicalize gives a \\?\ path, which other programs do not all understand
            let home = home.to_string_lossy().trim_start_matches(r"\\?\").to_string();
            // SAFETY: nothing else runs yet
            unsafe { std::env::set_var("DIVE_HOME", home) };
        }
    }
    // the background jobs start this program again for their window tools, as they start dive.exe
    if std::env::args().nth(1).is_some_and(|a| a == "--controls") {
        dive_desk::controls::serve(&std::env::args().skip(2).collect::<Vec<_>>());
        return;
    }
    if std::env::args().nth(1).is_some_and(|a| a == "--waiting-window") {
        let _ = dive_live::waiting::window();
        return;
    }
    let mut args = Args(std::env::args().skip(1).collect());
    if args.0.is_empty() {
        eprintln!("dive-live <sim|coherence|everyday|talking|practice|remembering|waiting|background_real|listening|reflexes> ...");
        std::process::exit(2);
    }
    let suite = args.0.remove(0);
    let ok = match suite.as_str() {
        "reflexes" if args.0.first().is_some_and(|a| a == "own") => dive_live::reflexes::run_own(&args),
        "reflexes" if args.0.first().is_some_and(|a| a == "agent") => dive_live::reflexes::run_agent(&args),
        "reflexes" if args.0.first().is_none_or(|a| a == "haiku") => dive_live::reflexes::run_model(&args),
        "listening" => dive_live::listening::run(&args),
        "remembering" => dive_live::remembering::run(&args),
        "background_real" => dive_live::background_real::run(&args),
        "practice" => dive_live::practice::run(&args.0),
        "coherence" => dive_live::coherence::run(&args),
        "everyday" => dive_live::everyday::run(&args),
        "waiting" => dive_live::waiting::run(&args),
        "sim" => dive_live::sim::run(&args),
        "talking" => dive_live::talking::run(&args),
        _ => {
            eprintln!("there is no suite {suite}");
            false
        }
    };
    std::process::exit(i32::from(!ok));
}
