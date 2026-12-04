// Error messages from design §5 error catalog.
// The extension must not invent codes.

const KNOWN = Object.freeze([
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
 * @param {{ ok: boolean, message?: string } | null} response
 */
export function surfaceError(response) {
  const msg = response && response.message ? response.message : "unknown_error";
  console.debug("OTP Agent:", msg);
}
