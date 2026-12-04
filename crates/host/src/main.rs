#![forbid(unsafe_code)]

use clap::Parser;

fn main() {
    if std::env::args().any(|a| a == "--native") {
        otp_host::native::run_native_loop();
        return;
    }

    let cli = otp_host::cli::Cli::parse();

    match cli.command {
        otp_host::cli::Command::Get(args) => {
            if args.debug {
                eprintln!(
                    "debug: domain={} source={} max_age={} db_path={} registry={}",
                    args.domain, args.source, args.max_age_seconds, args.db_path, args.registry
                );
            }
            let outcome = otp_host::cli::execute_get(&args);
            if args.debug {
                eprintln!("debug: outcome={outcome:?}");
            }
            match serde_json::to_string(&outcome) {
                Ok(json) => {
                    println!("{json}");
                    if !outcome.ok {
                        std::process::exit(1);
                    }
                }
                Err(e) => {
                    eprintln!("serialization error: {e}");
                    std::process::exit(2);
                }
            }
        }
    }
}
