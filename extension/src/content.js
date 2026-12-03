import { detectOTPInputs } from "./detector.js";
import { requestOTP } from "./messaging.js";
import { fillOTPField } from "./fill.js";

async function tryAutofill() {
  const inputs = detectOTPInputs();
  if (inputs.length === 0) return;

  const firstEmpty = inputs.find((el) => el.value === "");
  if (!firstEmpty) return;

  const domain = window.location.hostname;
  const response = await requestOTP(domain);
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

