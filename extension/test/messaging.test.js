import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

describe("requestOTP", () => {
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

  it("calls sendNativeMessage with the hostname as domain", async () => {
    const { _resetConfig } = await import("../src/config.js");
    _resetConfig();
    chrome.runtime.sendNativeMessage.mockResolvedValue({
      ok: true,
      code: "123456",
      source: "messages",
    });

    await requestOTP("accounts.example.com");

    expect(chrome.runtime.sendNativeMessage).toHaveBeenCalledWith(
      "com.otpagent.host",
      { action: "get_otp", domain: "accounts.example.com", wait_seconds: 15 },
    );
  });

  it("returns null when sendNativeMessage rejects", async () => {
    chrome.runtime.sendNativeMessage.mockRejectedValue(
      new Error("host not found"),
    );

    const result = await requestOTP("example.com");

    expect(result).toBeNull();
  });

  it("passes the domain through unchanged", async () => {
    const { _resetConfig } = await import("../src/config.js");
    _resetConfig();
    chrome.runtime.sendNativeMessage.mockResolvedValue({
      ok: true,
      code: "456789",
    });

    await requestOTP("login.example.com");

    const call = chrome.runtime.sendNativeMessage.mock.calls[0];
    expect(call[1].domain).toBe("login.example.com");
    expect(call[1].wait_seconds).toBe(15);
  });

  it("applies host config from the response", async () => {
    const { nativeTimeoutMs, _resetConfig } = await import(
      "../src/config.js"
    );
    _resetConfig();
    chrome.runtime.sendNativeMessage.mockResolvedValue({
      ok: true,
      code: "112233",
      config: { native_timeout_ms: 75_000 },
    });

    await requestOTP("example.com");

    expect(nativeTimeoutMs()).toBe(75_000);
  });
});
