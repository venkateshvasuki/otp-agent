#![forbid(unsafe_code)]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "--native" {
        otp_host::native::run_native_loop();
    } else {
        let _cli = otp_host::cli::parse(args);
        eprintln!("CLI mode not yet implemented");
    }
}
