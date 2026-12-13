/**
 * Fill a split (per-character) OTP group: one digit per box, left to right.
 *
 * Dispatches `input` + `change` per box, then moves focus to the next box.
 * Never calls form.submit() or clicks a submit control.
 *
 * Fills only when code.length === boxes.length (fail-closed).  On a
 * mismatch the function returns false and fills nothing.
 *
 * @param {HTMLInputElement[]} boxes - left-to-right ordered sibling inputs
 * @param {string} code - the OTP digits to fill
 * @returns {boolean} true when every box was filled
 */
export function fillSplitOTPGroup(boxes, code) {
  if (code.length !== boxes.length) return false;

  const nativeSetter = Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    "value",
  ).set;

  for (let i = 0; i < boxes.length; i++) {
    const digit = code[i];
    const box = boxes[i];

    nativeSetter.call(box, digit);

    box.dispatchEvent(new Event("input", { bubbles: true }));
    box.dispatchEvent(new Event("change", { bubbles: true }));

    // Step focus to next box so frameworks that track focus see the
    // natural left-to-right flow.
    if (i + 1 < boxes.length) {
      boxes[i + 1].focus();
    }
  }

  return true;
}
