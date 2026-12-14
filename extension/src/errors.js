// Error messages from design §5 error catalog.
// Only catalog strings reach the log; anything else is suppressed.

export const KNOWN = Object.freeze([
  "invalid_request",
  "invalid_domain",
  "domain_not_configured",
  "messages_db_unavailable",
  "mail_unavailable",
  "access_denied",
  "no_matching_otp",
  "ambiguous_otp",
  "otp_expired",
  "timeout",
]);

/**
 * True when `msg` is a known error from the design catalog.
 * @param {unknown} msg
 * @returns {boolean}
 */
export function isKnownError(msg) {
  return typeof msg === "string" && KNOWN.includes(msg);
}

/**
 * Surface a host error response to the console without throwing.
 * Only catalog messages are logged; unknown or missing messages
 * use a non-code sentinel. The typed `error` field wins; `message`
 * is the fallback for hosts that predate it.
 * @param {{ ok?: boolean, error?: unknown, message?: unknown } | null | undefined} response
 */
export function surfaceError(response) {
  const raw = response && (response.error ?? response.message);
  const msg = isKnownError(raw) ? raw : "unknown_error";
  console.debug("OTP Agent:", msg);
}

/**
 * Design §7: accept only http: and https: pages.
 * @param {string} protocol
 * @returns {boolean}
 */
export function isAllowedScheme(protocol) {
  return protocol === "http:" || protocol === "https:";
}
