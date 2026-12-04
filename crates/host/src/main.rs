#![forbid(unsafe_code)]

use clap::Parser;

fn main() {
    let cli = otp_host::cli::Cli::parse();

    if std::env::args().any(|a| a == "--native") {
        otp_host::native::run_native_loop();
        return;
    }

    match cli.command {
        otp_host::cli::Command::Get(args) => {
            if args.debug {
                eprintln!(
                    "debug: domain={} source={} max_age={}",
                    args.domain, args.source, args.max_age_seconds
                );
            }
            let outcome = otp_host::cli::execute_get(&args);
            if args.debug {
                eprintln!("debug: outcome={:?}", outcome);
            }
            let json = serde_json::to_string(&outcome).unwrap_or_default();
            println!("{json}");
            if !outcome.ok {
                std::process::exit(1);
            }
        }
    }
}
