import { detectOTPInputs } from "./detector.js";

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

/**
 * Watch the document for late-rendered OTP input fields via MutationObserver.
 * Calls `onFound()` synchronously when an added node is or contains a
 * likely OTP field.
 *
 * Returns a stop function that disconnects the observer.
 *
 * @param {() => void} onFound
 * @returns {() => void}
 */
export function observeOTPFields(onFound) {
  const observer = new MutationObserver((mutations) => {
    for (const m of mutations) {
      for (const node of m.addedNodes) {
        if (node.nodeType !== Node.ELEMENT_NODE) continue;
        if (containsOTPField(node)) {
          onFound();
          return;
        }
      }
    }
  });

  observer.observe(document.body, { childList: true, subtree: true });

  return () => observer.disconnect();
}

function containsOTPField(el) {
  // Check the element itself.
  if (el.tagName === "INPUT" && el.type !== "hidden" && hasOTPSignal(el)) {
    return true;
  }

  // Check descendants.
  if (!el.querySelectorAll) return false;
  for (const child of el.querySelectorAll("input:not([type='hidden'])")) {
    if (hasOTPSignal(child)) return true;
  }

  return false;
}

function hasOTPSignal(input) {
  const autocomplete = (input.autocomplete || "").toLowerCase();
  if (autocomplete.split(/\s+/).includes("one-time-code")) return true;

  const vals = [
    (input.name || "").toLowerCase(),
    (input.id || "").toLowerCase(),
    (input.placeholder || "").toLowerCase(),
  ];
  return OTP_KEYWORDS.some((kw) => vals.some((v) => v.includes(kw)));
}
