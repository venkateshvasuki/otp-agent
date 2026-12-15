import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

describe("requestOTP", () => {
  /** @type {import("../src/messaging.js").requestOTP} */
  let requestOTP;

  beforeEach(async () => {
    globalThis.chrome = {
      runtime: {
        sendMessage: vi.fn(),
      },
    };
    const mod = await import("../src/messaging.js");
    requestOTP = mod.requestOTP;
  });

  afterEach(() => {
    delete globalThis.chrome;
  });

  it("calls sendMessage with the hostname as domain", async () => {
    chrome.runtime.sendMessage.mockResolvedValue({
      ok: true,
      code: "123456",
      source: "messages",
    });

    await requestOTP("accounts.example.com");

    expect(chrome.runtime.sendMessage).toHaveBeenCalledWith({
      action: "get_otp",
      domain: "accounts.example.com",
      wait_seconds: 15,
    });
  });

  it("returns null when sendMessage rejects", async () => {
    chrome.runtime.sendMessage.mockRejectedValue(
      new Error("background unreachable"),
    );

    const result = await requestOTP("example.com");

    expect(result).toBeNull();
  });

  it("passes the domain through unchanged", async () => {
    chrome.runtime.sendMessage.mockResolvedValue({
      ok: true,
      code: "456789",
    });

    await requestOTP("login.example.com");

    const call = chrome.runtime.sendMessage.mock.calls[0];
    expect(call[0].domain).toBe("login.example.com");
    expect(call[0].wait_seconds).toBe(15);
  });

  it("applies host config from the response", async () => {
    const { nativeTimeoutMs, _resetConfig } = await import(
      "../src/config.js"
    );
    _resetConfig();
    chrome.runtime.sendMessage.mockResolvedValue({
      ok: true,
      code: "112233",
      config: { native_timeout_ms: 75_000 },
    });

    await requestOTP("example.com");

    expect(nativeTimeoutMs()).toBe(75_000);
  });
});
