/**
 * Fill a split (per-character) OTP group: one digit per box, left to right.
 *
 * Dispatches `input` + `change` per box, then moves focus to the next box.
 * Never calls form.submit() or clicks a submit control.  If the code is
 * longer than the group, trailing digits are dropped; if it is shorter,
 * only that many boxes are filled.
 *
 * @param {HTMLInputElement[]} boxes - left-to-right ordered sibling inputs
 * @param {string} code - the OTP digits to fill
 */
export function fillSplitOTPGroup(boxes, code) {
  const nativeSetter = Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    "value",
  ).set;

  for (let i = 0; i < boxes.length && i < code.length; i++) {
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
}
