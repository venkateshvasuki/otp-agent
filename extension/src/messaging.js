import { nativeTimeoutMs, waitSeconds, applyHostConfig } from "./config.js";

/**
 * Send an OTP request through the background service worker.
 * Returns the parsed response, or null if the request fails.
 */
export async function requestOTP(domain) {
  const timer = { handle: undefined };
  const timeout = new Promise((_, reject) => {
    timer.handle = setTimeout(
      () => reject(new Error("timeout")),
      nativeTimeoutMs(),
    );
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
    // Apply host config if present in the response.
    if (response && response.config) {
      applyHostConfig(response.config);
    }
    return response;
  } catch (err) {
    console.debug("OTP Agent: background unreachable", err.message);
    return null;
  } finally {
    clearTimeout(timer.handle);
  }
}
