import { detectOTPInputs } from "./detector.js";

const inputs = detectOTPInputs();
if (inputs.length > 0) {
  console.debug("OTP Agent: detected OTP input(s)");
}
