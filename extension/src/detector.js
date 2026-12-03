const OTP_KEYWORDS = [
  "otp",
  "one-time",
  "verification",
  "2fa",
  "mfa",
  "token",
  "pin",
  "passcode",
];

const NON_OTP_TYPES = new Set([
  "password",
  "checkbox",
  "radio",
  "submit",
  "button",
  "file",
  "image",
  "reset",
  "color",
  "range",
]);

/**
 * Returns all OTP-relevant input elements in `root`.
 *
 * Detection priority (first match wins):
 * 1. `autocomplete="one-time-code"`
 * 2. name, id, or placeholder contains an OTP keyword (case-insensitive)
 * 3. accessible label (aria-label, <label for>, aria-labelledby) contains a keyword
 */
export function detectOTPInputs(root = document) {
  const inputs = root.querySelectorAll("input:not([type='hidden'])");
  return Array.from(inputs).filter(isOTPInput);
}

function isOTPInput(input) {
  const type = (input.type || "text").toLowerCase();
  if (NON_OTP_TYPES.has(type)) return false;

  if (input.autocomplete === "one-time-code") return true;

  const name = (input.name || "").toLowerCase();
  const id = (input.id || "").toLowerCase();
  const placeholder = (input.placeholder || "").toLowerCase();
  if (keywordMatch(name) || keywordMatch(id) || keywordMatch(placeholder)) {
    return true;
  }

  return hasOTPLabel(input);
}

function keywordMatch(str) {
  return OTP_KEYWORDS.some((kw) => str.includes(kw));
}

function hasOTPLabel(input) {
  const ariaLabel = (input.getAttribute("aria-label") || "").toLowerCase();
  if (keywordMatch(ariaLabel)) return true;

  if (input.labels) {
    for (const label of input.labels) {
      if (keywordMatch(label.textContent.toLowerCase())) return true;
    }
  }

  const labelledBy = input.getAttribute("aria-labelledby");
  if (labelledBy) {
    for (const refId of labelledBy.split(/\s+/)) {
      const el = document.getElementById(refId);
      if (el && keywordMatch(el.textContent.toLowerCase())) return true;
    }
  }

  return false;
}
