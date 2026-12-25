//! cargo run --release --example render -- <dump> <out.png>: the frame the view would draw for a
//! dump of what the Lua sent (see src/offscreen.rs), as a PNG.

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: render <dump> <out.png>");
        std::process::exit(2);
    }
    let text = std::fs::read_to_string(&args[1]).expect("couldn't read the dump");
    let d = score_win::offscreen::parse_dump(&text);
    if let Err(e) = score_win::offscreen::render_png(&d, &args[2]) {
        eprintln!("render failed: {e}");
        std::process::exit(1);
    }
}
