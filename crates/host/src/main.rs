#![forbid(unsafe_code)]

use clap::{CommandFactory, Parser};
use otp_core::config::Config;

fn main() {
    let cli = match otp_host::cli::Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) => e.exit(),
    };

    let cfg = match Config::load(&cli.config) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("config error: {e}");
            std::process::exit(2);
        }
    };

    if cli.native {
        otp_host::native::run_native_loop(&cfg);
        return;
    }

    let Some(command) = cli.command else {
        let _ = otp_host::cli::Cli::command().print_help();
        std::process::exit(2);
    };

    match command {
        otp_host::cli::Command::Get(args) => {
            if args.debug {
                eprintln!(
                    "debug: domain={} source={} max_age={:?} db_path={} registry={}",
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
            let otp_host::cli::RegistryAction::Validate(validate_args) = args.action;
            if let Err(msg) = otp_host::cli::execute_validate(&validate_args, &cfg) {
                eprintln!("{msg}");
                std::process::exit(1);
            }
        }
    }
}
