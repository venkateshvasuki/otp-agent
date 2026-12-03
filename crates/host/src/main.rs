#![forbid(unsafe_code)]

mod cli;
mod native;
mod protocol;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "--native" {
        native::run_native_loop();
    } else {
        let _cli = cli::parse(args);
        eprintln!("CLI mode not yet implemented");
    }
}
