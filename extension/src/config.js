/** Built-in defaults for extension constants — used until the host sends config. */
const DEFAULTS = Object.freeze({
  otp_keywords: [
    "otp",
    "one-time",
    "verification",
    "2fa",
    "mfa",
    "token",
    "pin",
    "passcode",
  ],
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
  native_timeout_ms: 30_000,
});

/** Mutable config, seeded from built-in defaults. */
let _otp_keywords = DEFAULTS.otp_keywords.slice();
let _non_otp_types = new Set(DEFAULTS.non_otp_types);
let _native_timeout_ms = DEFAULTS.native_timeout_ms;

/**
 * Apply config from the native host.
 * Unknown or missing keys are ignored; existing values are kept.
 * @param {{ otp_keywords?: string[], non_otp_types?: string[], native_timeout_ms?: number }} cfg
 */
export function applyHostConfig(cfg) {
  if (!cfg) return;
  if (Array.isArray(cfg.otp_keywords) && cfg.otp_keywords.length > 0) {
    _otp_keywords = cfg.otp_keywords.map((s) => s.toLowerCase());
  }
  if (Array.isArray(cfg.non_otp_types) && cfg.non_otp_types.length > 0) {
    _non_otp_types = new Set(cfg.non_otp_types.map((s) => s.toLowerCase()));
  }
  if (typeof cfg.native_timeout_ms === "number" && cfg.native_timeout_ms > 0) {
    _native_timeout_ms = cfg.native_timeout_ms;
  }
}

/** Current OTP keywords (lowercased). */
export function otpKeywords() {
  return _otp_keywords;
}

/** Current non-OTP input types (a Set). */
export function nonOTPTypes() {
  return _non_otp_types;
}

/** Current native timeout in ms. */
export function nativeTimeoutMs() {
  return _native_timeout_ms;
}

/** Reset to built-in defaults (test-only). */
export function _resetConfig() {
  _otp_keywords = DEFAULTS.otp_keywords.slice();
  _non_otp_types = new Set(DEFAULTS.non_otp_types);
  _native_timeout_ms = DEFAULTS.native_timeout_ms;
}