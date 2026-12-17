/** Built-in defaults for extension constants — used until the host sends config. */
const DEFAULT_CONFIG = Object.freeze({
  non_otp_types: Object.freeze([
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

/** Immutable config snapshot cell; replaced whole on each host update. */
const state = { current: DEFAULT_CONFIG };

const isPositive = (value) => typeof value === "number" && value > 0;

/**
 * Apply config from the native host.
 * Unknown or missing keys are ignored; existing values are kept.
 * @param {{ non_otp_types?: string[], native_timeout_ms?: number, wait_seconds?: number, request_cooldown_ms?: number }} cfg
 */
export function applyHostConfig(cfg) {
  if (!cfg) return;
  const current = state.current;
  state.current = Object.freeze({
    non_otp_types:
      Array.isArray(cfg.non_otp_types) && cfg.non_otp_types.length > 0
        ? Object.freeze(cfg.non_otp_types.map((s) => s.toLowerCase()))
        : current.non_otp_types,
    native_timeout_ms: isPositive(cfg.native_timeout_ms)
      ? cfg.native_timeout_ms
      : current.native_timeout_ms,
    wait_seconds: isPositive(cfg.wait_seconds)
      ? cfg.wait_seconds
      : current.wait_seconds,
    request_cooldown_ms: isPositive(cfg.request_cooldown_ms)
      ? cfg.request_cooldown_ms
      : current.request_cooldown_ms,
  });
}

/** Current non-OTP input types (returns a copy). */
export function nonOTPTypes() {
  return new Set(state.current.non_otp_types);
}

/** Current native timeout in ms. */
export function nativeTimeoutMs() {
  return state.current.native_timeout_ms;
}

/** Current wait window in seconds. */
export function waitSeconds() {
  return state.current.wait_seconds;
}

/** Current request cooldown in ms. */
export function requestCooldownMs() {
  return state.current.request_cooldown_ms;
}

/** Reset to built-in defaults (test-only). */
export function _resetConfig() {
  state.current = DEFAULT_CONFIG;
}
