import { nativeTimeoutMs, waitSeconds, applyHostConfig } from "./config.js";

/**
 * Send an OTP request through the background service worker.
 * Returns the parsed response, or null if the request fails.
 */
export async function requestOTP(domain) {
  let timeoutId;
  const timeout = new Promise((_, reject) => {
    timeoutId = setTimeout(() => reject(new Error("timeout")), nativeTimeoutMs());
  });

  try {
    const response = await Promise.race([
      chrome.runtime.sendMessage({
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
    console.debug("OTP Agent: background unreachable", err.message);
    return null;
  }
}
