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
  if (!response || !response.ok) return;

  fillOTPField(firstEmpty, response.code);
}

tryAutofill();