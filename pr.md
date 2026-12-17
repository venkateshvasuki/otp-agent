## Flow

Removes direct environment-variable reads from config/path handling.

- `Config::load(path)` now reads only the config file passed on the CLI; no HOME lookup.
- Removes `load_with_home`, the fixed user-config path helper, and the field-by-field `merge`.
- `otp-agent-host` accepts `--config` / `-c` (globally, before or after subcommands); the native host and menu-bar app accept the same config path.
- Path values in config are used literally; use absolute paths.
- Trusted-file owner checks use the process UID via `rustix` instead of reading `HOME`.

## Checks

- `cargo check --workspace --all-targets` — pass
- `cargo test --workspace` — pass (after clearing pre-existing `mail_symlink_skipped` temp-dir leftovers)
- `cargo clippy --workspace --all-targets -- -D warnings` — pass
- `cargo fmt --all -- --check` — pass
