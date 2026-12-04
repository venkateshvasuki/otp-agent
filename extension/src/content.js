import { detectOTPInputs } from "./detector.js";
import { requestOTP } from "./messaging.js";
import { fillOTPField } from "./fill.js";
import { observeOTPFields } from "./observer.js";
import { surfaceError } from "./errors.js";

/** One in-flight request per tab: the href at request start, or null. */
let pending = null;

/**
 * Best-effort autofill: detect an OTP field, request a code from the
 * native host, and fill the field with the returned code.
 */
export async function tryAutofill() {
  // Design §7: accept only http: and https: pages.
  if (!isAllowedScheme(window.location.protocol)) return;

  const inputs = detectOTPInputs();
  if (inputs.length === 0) return;

  // Safety: never overwrite a field that already has a value.
  const firstEmpty = inputs.find((el) => el.value === "");
  if (!firstEmpty) return;

  // Cooldown: one request in-flight at a time.
  if (pending) return;

  pending = window.location.href;
  const requestHref = pending;

  let response;
  try {
    response = await requestOTP(window.location.hostname);
  } finally {
    pending = null;
  }

  // Navigation cancellation: href changed while in-flight.
  if (requestHref !== window.location.href) return;

  if (!response || !response.ok) {
    surfaceError(response);
    return;
  }

  // Re-check the field is still empty and in the DOM after the await.
  if (!firstEmpty.isConnected || firstEmpty.value !== "") return;

  if (!validateOTPCode(response.code)) return;

  fillOTPField(firstEmpty, response.code);
}

/**
 * Design §7: accept only http: and https: pages.
 * @param {string} protocol
 * @returns {boolean}
 */
export function isAllowedScheme(protocol) {
  return protocol === "http:" || protocol === "https:";
}

/**
 * Validate an OTP code per design §4: 4–8 digits.
 * @param {unknown} code
 * @returns {code is string}
 */
export function validateOTPCode(code) {
  return typeof code === "string" && /^\d{4,8}$/.test(code);
}

tryAutofill();
observeOTPFields(() => tryAutofill());

// Reset the in-flight guard on bfcache restore so a stale pending
// value from before the freeze does not pass the check after restore.
addEventListener("pageshow", (e) => {
  if (e.persisted) pending = null;
});
