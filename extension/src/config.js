/** Built-in defaults for extension constants — used until the host sends config. */
const DEFAULTS = Object.freeze({
  non_otp_types: new Set([
    "password",
    "checkbox",
    "radio",
    "submit",
    "button",
    "file",
    "image",
    "reset",
    "search",
    "color",
    "range",
  ]),
  // Invariant: the extension races each request against native_timeout_ms,
  // so that must stay above wait_seconds * 1000 plus collection margin.
  native_timeout_ms: 30_000,
  wait_seconds: 15,
  request_cooldown_ms: 5_000,
});

/** Mutable config, seeded from built-in defaults. */
let _non_otp_types = new Set(DEFAULTS.non_otp_types);
let _native_timeout_ms = DEFAULTS.native_timeout_ms;
let _wait_seconds = DEFAULTS.wait_seconds;
let _request_cooldown_ms = DEFAULTS.request_cooldown_ms;

/**
 * Apply config from the native host.
 * Unknown or missing keys are ignored; existing values are kept.
 * @param {{ non_otp_types?: string[], native_timeout_ms?: number, wait_seconds?: number }} cfg
 */
export function applyHostConfig(cfg) {
  if (!cfg) return;
  if (Array.isArray(cfg.non_otp_types) && cfg.non_otp_types.length > 0) {
    _non_otp_types = new Set(cfg.non_otp_types.map((s) => s.toLowerCase()));
  }
  if (typeof cfg.native_timeout_ms === "number" && cfg.native_timeout_ms > 0) {
    _native_timeout_ms = cfg.native_timeout_ms;
  }
  if (typeof cfg.wait_seconds === "number" && cfg.wait_seconds > 0) {
    _wait_seconds = cfg.wait_seconds;
  }
  if (typeof cfg.request_cooldown_ms === "number" && cfg.request_cooldown_ms > 0) {
    _request_cooldown_ms = cfg.request_cooldown_ms;
  }
}

/** Current non-OTP input types (returns a copy). */
export function nonOTPTypes() {
  return new Set(_non_otp_types);
}

/** Current native timeout in ms. */
export function nativeTimeoutMs() {
  return _native_timeout_ms;
}

/** Current wait window in seconds. */
export function waitSeconds() {
  return _wait_seconds;
}

/** Current request cooldown in ms. */
export function requestCooldownMs() {
  return _request_cooldown_ms;
}

/** Reset to built-in defaults (test-only). */
export function _resetConfig() {
  _non_otp_types = new Set(DEFAULTS.non_otp_types);
  _native_timeout_ms = DEFAULTS.native_timeout_ms;
  _wait_seconds = DEFAULTS.wait_seconds;
  _request_cooldown_ms = DEFAULTS.request_cooldown_ms;
}
