const HOST_NAME = "com.otpagent.host";

chrome.runtime.onMessage.addListener((message, sender, sendResponse) => {
  const origin = sender.origin ?? (sender.url ? tryParseOrigin(sender.url) : null);
  if (!origin) {
    sendResponse({ ok: false, error: "invalid_request", message: "invalid_request" });
    return false;
  }
  const senderProto = origin.startsWith("https://") ? "https:" : origin.startsWith("http://") ? "http:" : null;
  if (!senderProto) {
    sendResponse({ ok: false, error: "invalid_request", message: "invalid_request" });
    return false;
  }

  // frameId may be absent in some Chrome versions; treat as top-level.
  const frameId = sender.frameId ?? 0;
  if (frameId !== 0) {
    sendResponse({ ok: false, error: "invalid_request", message: "invalid_request" });
    return false;
  }

  if (!message || typeof message !== "object" || message.action !== "get_otp" || typeof message.domain !== "string") {
    sendResponse({ ok: false, error: "invalid_request", message: "invalid_request" });
    return false;
  }

  const domain = message.domain;

  if (!domain || /\s/.test(domain) || domain.includes("/") || domain.includes(":") || domain.includes("?") || domain.includes("#")) {
    sendResponse({ ok: false, error: "invalid_domain", message: "invalid_domain" });
    return false;
  }

  const nativePayload = { action: "get_otp", domain };
  if (typeof message.wait_seconds === "number" && message.wait_seconds > 0) {
    nativePayload.wait_seconds = message.wait_seconds;
  }

  chrome.runtime.sendNativeMessage(HOST_NAME, nativePayload)
    .then((response) => sendResponse(response))
    .catch((err) => {
      console.debug("OTP Agent: native host error", err?.message);
      sendResponse(null);
    });

  return true;
});

/** Try to extract the origin from a URL string. Returns null on failure. */
function tryParseOrigin(url) {
  try {
    return new URL(url).origin;
  } catch {
    return null;
  }
}
