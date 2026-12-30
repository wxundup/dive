use dive_live::util::Args;

fn main() {
    // the background jobs start this program again for their window tools, as they start dive.exe
    if std::env::args().nth(1).is_some_and(|a| a == "--controls") {
        dive_desk::controls::serve(&std::env::args().skip(2).collect::<Vec<_>>());
        return;
    }
    #[cfg(windows)]
    if std::env::args().nth(1).is_some_and(|a| a == "--waiting-window") {
        let _ = dive_live::waiting::window();
        return;
    }
    #[cfg(windows)]
    if std::env::args().nth(1).is_some_and(|a| a == "--quiz-window") {
        let _ = dive_live::quiz::window();
        return;
    }
    #[cfg(windows)]
    if let [on, desk, _, ..] = &std::env::args().skip(1).collect::<Vec<_>>()[..] && on == "--on-desk" {
        std::process::exit(dive_desk::apart::run_on(desk, 3));
    }
    let mut args = Args(std::env::args().skip(1).collect());
    if args.0.is_empty() {
        eprintln!("dive-live <answers|sim|coherence|everyday|talking|practice|remembering|waiting|background_real|quiz|listening|reflexes|work|writing> ...");
        std::process::exit(2);
    }
    let suite = args.0.remove(0);
    let ok = match suite.as_str() {
        "reflexes" if args.0.first().is_some_and(|a| a == "own") => dive_live::reflexes::run_own(&args),
        "reflexes" if args.0.first().is_some_and(|a| a == "agent") => dive_live::reflexes::run_agent(&args),
        "reflexes" if args.0.first().is_none_or(|a| a == "haiku") => dive_live::reflexes::run_model(&args),
        #[cfg(windows)]
        "access" => dive_live::access::run(&args),
        "answers" => dive_live::answers::run(&args),
        "whom" => dive_live::whom::run(&args),
        "facts" => dive_live::facts::run(&args),
        "lists" => dive_live::lists::run(&args),
        "ordered" => dive_live::ordered::run(&args),
        "listening" => dive_live::listening::run(&args),
        "hearing" => dive_live::hearing::run(&args),
        "remembering" => dive_live::remembering::run(&args),
        #[cfg(windows)]
        "background_real" => dive_live::background_real::run(&args),
        #[cfg(windows)]
        "practice" => dive_live::practice::run(&args.0),
        "coherence" => dive_live::coherence::run(&args),
        "everyday" => dive_live::everyday::run(&args),
        #[cfg(windows)]
        "quiz" => dive_live::quiz::run(&args),
        "work" => dive_live::work::run(&args),
        #[cfg(windows)]
        "waiting" => dive_live::waiting::run(&args),
        "sim" => dive_live::sim::run(&args),
        "talking" => dive_live::talking::run(&args),
        "writing" => dive_live::writing::run(&args),
        #[cfg(not(windows))]
        "access" | "background_real" | "practice" | "quiz" | "waiting" => {
            eprintln!("{suite} needs a desktop of Windows");
            false
        }
        _ => {
            eprintln!("there is no suite {suite}");
            false
        }
    };
    std::process::exit(i32::from(!ok));
}
