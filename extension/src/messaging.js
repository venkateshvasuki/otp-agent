const HOST_NAME = "com.otpagent.host";

/**
 * Send an OTP request to the native host over Native Messaging.
 * Returns the parsed response, or null if the request fails.
 */
export async function requestOTP(domain) {
  try {
    const response = await chrome.runtime.sendNativeMessage(HOST_NAME, {
      action: "get_otp",
      domain,
    });
    return response;
  } catch (err) {
    console.debug("OTP Agent: native host unreachable", err.message);
    return null;
  }
}