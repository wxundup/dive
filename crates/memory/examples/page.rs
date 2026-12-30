//! What Dive would tell its model about a page: cargo run -p dive-memory --example page -- "<question>" <address>...
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((q, urls)) = args.split_first() else { return };
    for u in urls {
        let at = std::time::Instant::now();
        let got = dive_memory::facts::page(u, q);
        println!("== {u}\n{:.2} s\n{}\n", at.elapsed().as_secs_f64(), got.unwrap_or_else(|e| format!("NOTHING: {e}")));
    }
}
