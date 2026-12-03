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
  "search",
  "color",
  "range",
]);

/**
 * Returns all OTP-relevant input elements in `root`.
 *
 * Detection filters, applied in order (fail-closed):
 * 1. Type filter: non-OTP input types are rejected immediately.
 * 2. `autocomplete` token list contains "one-time-code" (case-insensitive).
 * 3. name, id, or placeholder contains an OTP keyword (case-insensitive).
 * 4. Accessible label (aria-label, <label for>, aria-labelledby) contains a keyword.
 *
 * When `root` is an Element, label lookups are scoped to `root`.
 * When `root` is the document, label lookups are document-global.
 */
export function detectOTPInputs(root = document) {
  const inputs = root.querySelectorAll("input:not([type='hidden'])");
  return Array.from(inputs).filter((input) => isOTPInput(input, root));
}

function isOTPInput(input, root) {
  const type = (input.type || "text").toLowerCase();
  if (NON_OTP_TYPES.has(type)) return false;

  const autocomplete = (input.autocomplete || "").toLowerCase();
  if (autocomplete.split(/\s+/).includes("one-time-code")) return true;

  const name = (input.name || "").toLowerCase();
  const id = (input.id || "").toLowerCase();
  const placeholder = (input.placeholder || "").toLowerCase();
  if (keywordMatch(name) || keywordMatch(id) || keywordMatch(placeholder)) {
    return true;
  }

  return hasOTPLabel(input, root);
}

function keywordMatch(str) {
  return OTP_KEYWORDS.some((kw) => str.includes(kw));
}

function hasOTPLabel(input, root) {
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
      const el = resolveById(root, refId);
      if (el && keywordMatch(el.textContent.toLowerCase())) return true;
    }
  }

  return false;
}

function resolveById(root, id) {
  if (root.getElementById) {
    return root.getElementById(id);
  }
  return root.querySelector('[id="' + id + '"]');
}
