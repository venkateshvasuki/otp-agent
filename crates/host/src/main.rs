#![forbid(unsafe_code)]

use clap::Parser;
use otp_core::config::Config;

fn config_path_from_args(args: &[String]) -> String {
    for pair in args.windows(2) {
        if pair[0] == "--config" || pair[0] == "-c" {
            return pair[1].clone();
        }
    }
    for arg in args {
        if let Some(path) = arg.strip_prefix("--config=") {
            return path.to_string();
        }
        if let Some(path) = arg.strip_prefix("-c") {
            if !path.is_empty() {
                return path.to_string();
            }
        }
    }
    "config.toml".to_string()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--native") {
        let config_path = config_path_from_args(&args);
        let cfg = match Config::load(&config_path) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("config error: {e}");
                std::process::exit(2);
            }
        };
        otp_host::native::run_native_loop(&cfg);
        return;
    }

    let cli = otp_host::cli::Cli::parse();

    let cfg = match Config::load(&cli.config) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("config error: {e}");
            std::process::exit(2);
        }
    };

    match cli.command {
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
