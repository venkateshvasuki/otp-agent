import { nonOTPTypes } from "./config.js";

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
  if (nonOTPTypes().has(type)) return false;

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
  return OTP_KEYWORDS.some((kw) => {
    let idx = str.indexOf(kw);
    while (idx !== -1) {
      const before = idx === 0 || !isLetter(str[idx - 1]);
      const after = idx + kw.length === str.length || !isLetter(str[idx + kw.length]);
      if (before && after) return true;
      idx = str.indexOf(kw, idx + 1);
    }
    return false;
  });
}

// Digits and underscores count as token boundaries.
function isLetter(ch) {
  return ch >= "a" && ch <= "z";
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
    for (const refId of labelledBy.split(/\s+/).filter(Boolean)) {
      const el = resolveById(root, refId);
      if (el && keywordMatch(el.textContent.toLowerCase())) return true;
    }
  }

  return false;
}

function resolveById(root, id) {
  if (!id) return null;
  if (root.getElementById) {
    return root.getElementById(id);
  }
  return root.querySelector("[id=" + CSS.escape(id) + "]");
}

/**
 * Group adjacent single-character inputs into candidate split-OTP groups.
 *
 * A group is returned only when:
 * 1. Its size is 4–8 (OTP length range).
 * 2. Every input passes the non-OTP type filter.
 * 3. Every input accepts at most one character (maxlength=1 or size ≤ 2).
 * 4. Inputs share a common name base (same prefix with trailing digits, or identical name).
 * 5. At least one input in the group has OTP context (keyword in name/id,
 *    autocomplete, or label).
 *
 * Returns an array of arrays, each inner array a left-to-right group of
 * HTMLInputElement siblings that form one logical OTP field.
 *
 * @param {Document | Element} root
 * @returns {HTMLInputElement[][]}
 */
export function detectOTPSplitGroups(root = document) {
  const inputs = Array.from(
    root.querySelectorAll("input:not([type='hidden'])"),
  ).filter((el) => !nonOTPTypes().has((el.type || "text").toLowerCase()));

  const candidateInputs = inputs.filter(isSingleCharInput);

  if (candidateInputs.length < 4) return [];

  const groups = [];
  let current = [candidateInputs[0]];

  for (let i = 1; i < candidateInputs.length; i++) {
    const prev = candidateInputs[i - 1];
    const cur = candidateInputs[i];
    if (sameNameBase(prev, cur) && areSiblings(prev, cur)) {
      current.push(cur);
    } else {
      if (current.length >= 4 && current.length <= 8) {
        groups.push(current);
      }
      current = [cur];
    }
  }
  if (current.length >= 4 && current.length <= 8) {
    groups.push(current);
  }

  return groups.filter((g) => g.some((el) => isOTPInput(el, root)));
}

/** True when the input is designed for a single character. */
function isSingleCharInput(el) {
  const ml = el.getAttribute("maxlength");
  if (ml === "1") return true;
  const sz = el.getAttribute("size");
  if (sz !== null && Number(sz) <= 2) return true;
  const w = el.style.width;
  if (w && /^1\.?\d?(em|ch|rem)$/.test(w)) return true;
  return false;
}

/**
 * True when two inputs share a name base.
 * Uses the name attribute; falls back to id when name is empty.
 * A base is the identifier with a trailing-digit suffix stripped
 * (e.g. "pin-0" → "pin-").  If neither contains a trailing digit
 * the identifiers must be identical.
 */
function sameNameBase(a, b) {
  const baseA = getBaseIdent(a);
  const baseB = getBaseIdent(b);
  return baseA === baseB && baseA.length > 0;
}

function getBaseIdent(el) {
  const raw = el.name || el.id || "";
  return raw.replace(/_\d+$|-\d+$|\d+$/, "");
}

/** True when two elements have the same immediate parent. */
function areSiblings(a, b) {
  return a.parentElement === b.parentElement;
}
