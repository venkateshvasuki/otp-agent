import { detectOTPInputs } from "./detector.js";
import { requestOTP } from "./messaging.js";
import { fillOTPField } from "./fill.js";
import { observeOTPFields } from "./observer.js";

/** One in-flight request tracked per tab. */
let pending = null;

/**
 * Best-effort autofill: detect an OTP field, request a code from the
 * native host, and fill the field with the returned code.
 */
export async function tryAutofill() {
  const inputs = detectOTPInputs();
  if (inputs.length === 0) return;

  const firstEmpty = inputs.find((el) => el.value === "");
  if (!firstEmpty) return;

  const domain = window.location.hostname;

  // Cooldown: one in-flight request at a time.
  // If a request is already in flight and we are called from the
  // observer (another DOM mutation), skip.  If called from the
  // initial load we also skip because tryAutofill() already ran.
  if (pending) return;

  pending = domain;

  const response = await requestOTP(domain);

  // Navigation cancellation: hostname changed while request was in
  // flight.  Drop the stale response.
  if (pending !== window.location.hostname) {
    pending = null;
    return;
  }

  pending = null;

  if (!response || !response.ok) {
    if (response && response.message) {
      console.debug("OTP Agent:", response.message);
    }
    return;
  }

  // Re-check the field is still empty and in the DOM after the await.
  if (!firstEmpty.isConnected || firstEmpty.value !== "") return;

  if (!validateOTPCode(response.code)) return;

  fillOTPField(firstEmpty, response.code);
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
observeOTPFields(() => tryAutofill({ fromObserver: true }));
