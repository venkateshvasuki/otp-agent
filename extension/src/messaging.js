const HOST_NAME = "com.otpagent.host";
const NATIVE_TIMEOUT_MS = 30_000;

/**
 * Send an OTP request to the native host over Native Messaging.
 * Returns the parsed response, or null if the request fails.
 */
export async function requestOTP(domain) {
  let timeoutId;
  const timeout = new Promise((_, reject) => {
    timeoutId = setTimeout(() => reject(new Error("timeout")), NATIVE_TIMEOUT_MS);
  });

  try {
    const response = await Promise.race([
      chrome.runtime.sendNativeMessage(HOST_NAME, {
        action: "get_otp",
        domain,
      }),
      timeout,
    ]);
    clearTimeout(timeoutId);
    return response;
  } catch (err) {
    clearTimeout(timeoutId);
    console.debug("OTP Agent: native host unreachable", err.message);
    return null;
  }
}
