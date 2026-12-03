/**
 * Fill an OTP input with the given code and dispatch the events
 * that React, Vue and other frameworks need to react.
 *
 * Never calls form.submit() or clicks a submit control.
 *
 * @param {HTMLInputElement} input
 * @param {string} code
 */
export function fillOTPField(input, code) {
  const nativeSetter = Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    "value",
  ).set;
  nativeSetter.call(input, code);

  input.dispatchEvent(new Event("input", { bubbles: true }));
  input.dispatchEvent(new Event("change", { bubbles: true }));
}
