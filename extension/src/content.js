import { detectOTPInputs, detectOTPSplitGroups } from "./detector.js";
import { requestOTP } from "./messaging.js";
import { fillOTPField } from "./fill.js";
import { fillSplitOTPGroup } from "./split.js";
import { observeOTPFields } from "./observer.js";
import { surfaceError, isAllowedScheme } from "./errors.js";
import { requestCooldownMs } from "./config.js";

/** Immutable request-state snapshot cell: in-flight href and cooldown. */
const state = {
  value: Object.freeze({ pendingHref: null, cooldownUntil: 0 }),
};

const updateState = (patch) => {
  state.value = Object.freeze({ ...state.value, ...patch });
};

/**
 * Best-effort autofill: detect an OTP field, request a code from the
 * native host, and fill the field with the returned code.
 */
export async function tryAutofill() {
  // Defense-in-depth: manifest.json already restricts matches to https.
  if (!isAllowedScheme(window.location.protocol)) return;

  // Split (per-character) OTP path: check before single-input path.
  const splitGroups = detectOTPSplitGroups();
  if (splitGroups.length > 0) {
    await tryAutofillSplit(splitGroups);
    return;
  }

  // Single-input path.
  const inputs = detectOTPInputs();
  if (inputs.length === 0) return;

  const firstEmpty = inputs.find((el) => el.value === "");
  if (!firstEmpty) return;

  // Cooldown: one request in-flight at a time.
  if (state.value.pendingHref) return;

  // Cooldown: suppress after a failed/empty response.
  if (Date.now() < state.value.cooldownUntil) return;

  const requestHref = window.location.href;
  updateState({ pendingHref: requestHref });

  const response = await requestOTP(window.location.hostname).finally(() =>
    updateState({ pendingHref: null }),
  );

  // Navigation cancellation: href changed while in-flight.
  if (requestHref !== window.location.href) return;

  if (!response || !response.ok) {
    surfaceError(response);
    updateState({ cooldownUntil: Date.now() + requestCooldownMs() });
    return;
  }

  // Re-check the field is still empty and in the DOM after the await.
  if (!firstEmpty.isConnected || firstEmpty.value !== "") return;

  if (!validateOTPCode(response.code)) return;

  fillOTPField(firstEmpty, response.code);
}

/**
 * Split-OTP request and fill path.
 * Selects the first group with an empty box, requests a code, and fills
 * each box left-to-right starting from the first empty.
 * @param {HTMLInputElement[][]} groups
 */
async function tryAutofillSplit(groups) {
  const group = groups[0];
  const firstEmpty = group.find((el) => el.value === "");
  if (!firstEmpty) return;

  if (state.value.pendingHref) return;

  if (Date.now() < state.value.cooldownUntil) return;

  const requestHref = window.location.href;
  updateState({ pendingHref: requestHref });

  const response = await requestOTP(window.location.hostname).finally(() =>
    updateState({ pendingHref: null }),
  );

  if (requestHref !== window.location.href) return;

  if (!response || !response.ok) {
    surfaceError(response);
    updateState({ cooldownUntil: Date.now() + requestCooldownMs() });
    return;
  }

  if (!firstEmpty.isConnected || firstEmpty.value !== "") return;

  if (!validateOTPCode(response.code)) return;

  // Re-detect the group so we fill the current DOM state.
  const freshGroups = detectOTPSplitGroups();
  if (freshGroups.length === 0) return;
  const freshGroup = freshGroups[0];

  // Fail closed: fill the whole group from index 0 only when every box
  // is empty and the code length matches exactly.
  const allEmpty = freshGroup.every((el) => el.value === "" && el.isConnected);
  if (!allEmpty) return;

  if (!fillSplitOTPGroup(freshGroup, response.code)) return;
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
  if (e.persisted) {
    updateState({ pendingHref: null, cooldownUntil: 0 });
  }
});
