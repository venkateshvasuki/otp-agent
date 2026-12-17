## Flow

Implements the VAS-95 decision (HTTPS-only injection) and the no-env config rule:

- The extension injects only on `https://*/*`; `isAllowedScheme` accepts only `https:`, with tests.
- Config is read only from the file passed with `--config` / `-c`, parsed as a complete document.
- Removed `load_with_home`, the fixed user-config path helper, and field-by-field `merge`.
- `home_dir` in config expands `~/` in other configured paths; no `HOME` environment read.
- Trusted-file ownership uses the process UID via `rustix`.
- Chrome installer embeds the absolute config path in the native-host wrapper.

## Checks

- `cargo check --workspace --all-targets` — pass
- `cargo test --workspace` — pass (after clearing pre-existing `mail_symlink_skipped` temp-dir leftovers)
- `cargo clippy --workspace --all-targets -- -D warnings` — pass
- `cargo fmt --all -- --check` — pass
- `bash -n scripts/install-host.sh` — pass
- `npm --prefix extension ci && npm --prefix extension test` — pass (158 tests)
