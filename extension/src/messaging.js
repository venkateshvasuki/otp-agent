import { nativeTimeoutMs, waitSeconds, applyHostConfig } from "./config.js";

const HOST_NAME = "com.otpagent.host";

/**
 * Send an OTP request to the native host over Native Messaging.
 * Returns the parsed response, or null if the request fails.
 */
export async function requestOTP(domain) {
  let timeoutId;
  const timeout = new Promise((_, reject) => {
    timeoutId = setTimeout(() => reject(new Error("timeout")), nativeTimeoutMs());
  });

  try {
    const response = await Promise.race([
      chrome.runtime.sendNativeMessage(HOST_NAME, {
        action: "get_otp",
        domain,
        wait_seconds: waitSeconds(),
      }),
      timeout,
    ]);
    clearTimeout(timeoutId);
    // Apply host config if present in the response.
    if (response && response.config) {
      applyHostConfig(response.config);
    }
    return response;
  } catch (err) {
    clearTimeout(timeoutId);
    console.debug("OTP Agent: native host unreachable", err.message);
    return null;
  }
}
