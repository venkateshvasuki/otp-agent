#![forbid(unsafe_code)]

use clap::Parser;
use otp_core::config::Config;

fn main() {
    if std::env::args().any(|a| a == "--native") {
        otp_host::native::run_native_loop();
        return;
    }

    let cli = otp_host::cli::Cli::parse();

    match cli.command {
        otp_host::cli::Command::Get(args) => {
            let cfg = match Config::load() {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("config error: {e}");
                    std::process::exit(2);
                }
            };
            if args.debug {
                eprintln!(
                    "debug: domain={} source={} max_age={} db_path={} registry={}",
                    args.domain,
                    args.source,
                    args.max_age_seconds,
                    args.db_path.as_deref().unwrap_or("<config default>"),
                    args.registry.as_deref().unwrap_or("<config default>")
                );
            }
            let outcome = otp_host::cli::execute_get(&args, &cfg);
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
        otp_host::cli::Command::Registry(args) => {
            let cfg = match Config::load() {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("config error: {e}");
                    std::process::exit(2);
                }
            };
            match args.action {
                otp_host::cli::RegistryAction::Validate(validate_args) => {
                    match otp_host::cli::execute_validate(&validate_args, &cfg) {
                        Ok(()) => {}
                        Err(msg) => {
                            eprintln!("{msg}");
                            std::process::exit(1);
                        }
                    }
                }
            }
        }
    }
}
