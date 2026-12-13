import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

describe("timeout handling", () => {
  /** @type {import("../src/messaging.js").requestOTP} */
  let requestOTP;

  beforeEach(async () => {
    globalThis.chrome = {
      runtime: {
        sendNativeMessage: vi.fn(),
      },
    };
    const mod = await import("../src/messaging.js");
    requestOTP = mod.requestOTP;
  });

  afterEach(() => {
    delete globalThis.chrome;
  });

  it("returns null on native messaging timeout", async () => {
    // Simulate a timeout by never resolving.
    chrome.runtime.sendNativeMessage.mockImplementation(
      () =>
        new Promise(() => {
          /* never settles */
        }),
    );

    // The requestOTP function applies its own timeout via Promise.race.
    // We speed this up by temporarily lowering the timeout.
    const { nativeTimeoutMs, _resetConfig } = await import(
      "../src/config.js"
    );
    const { applyHostConfig } = await import("../src/config.js");
    _resetConfig();
    applyHostConfig({ native_timeout_ms: 100 });

    const result = await requestOTP("example.com");

    expect(result).toBeNull();
  });

  it("surfaces timeout catalog message from host error", async () => {
    chrome.runtime.sendNativeMessage.mockResolvedValue({
      ok: false,
      code: null,
      source: null,
      message: "timeout",
    });

    const result = await requestOTP("example.com");

    expect(result).not.toBeNull();
    expect(result.ok).toBe(false);
    expect(result.message).toBe("timeout");
  });

  it("surfaces otp_expired message from host error", async () => {
    chrome.runtime.sendNativeMessage.mockResolvedValue({
      ok: false,
      code: null,
      source: null,
      message: "otp_expired",
    });

    const result = await requestOTP("example.com");

    expect(result).not.toBeNull();
    expect(result.ok).toBe(false);
    expect(result.message).toBe("otp_expired");
  });
});