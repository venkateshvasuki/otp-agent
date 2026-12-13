import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

describe("timeout messages", () => {
  beforeEach(async () => {
    globalThis.chrome = {
      runtime: {
        sendNativeMessage: vi.fn(),
      },
    };
  });

  afterEach(() => {
    delete globalThis.chrome;
  });

  it("surfaces timeout error through the known-error pipeline", async () => {
    const { requestOTP } = await import("../src/messaging.js");
    const { isKnownError } = await import("../src/errors.js");

    chrome.runtime.sendNativeMessage.mockResolvedValue({
      ok: false,
      code: null,
      source: null,
      message: "timeout",
    });

    const result = await requestOTP("example.com");
    expect(result.ok).toBe(false);
    expect(result.message).toBe("timeout");
    expect(isKnownError("timeout")).toBe(true);
  });

  it("surfaces otp_expired through the known-error pipeline", async () => {
    const { requestOTP } = await import("../src/messaging.js");
    const { isKnownError } = await import("../src/errors.js");

    chrome.runtime.sendNativeMessage.mockResolvedValue({
      ok: false,
      code: null,
      source: null,
      message: "otp_expired",
    });

    const result = await requestOTP("example.com");
    expect(result.ok).toBe(false);
    expect(result.message).toBe("otp_expired");
    expect(isKnownError("otp_expired")).toBe(true);
  });

  it("sends wait_seconds in the request payload", async () => {
    const { requestOTP } = await import("../src/messaging.js");

    chrome.runtime.sendNativeMessage.mockResolvedValue({
      ok: true,
      code: "112233",
    });

    await requestOTP("example.com");

    const call = chrome.runtime.sendNativeMessage.mock.calls[0];
    expect(call[1].wait_seconds).toBeGreaterThan(0);
  });
});
