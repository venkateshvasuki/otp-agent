import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

describe("background service worker", () => {
  /** @type {{ listener: (message: unknown, sender: unknown, sendResponse: (r: unknown) => void) => boolean }} */
  const harness = { listener: null };

  beforeEach(async () => {
    globalThis.chrome = {
      runtime: {
        onMessage: {
          addListener: vi.fn((fn) => { harness.listener = fn; }),
        },
        sendNativeMessage: vi.fn(),
      },
    };
    await import("../src/background.js");
  });

  afterEach(() => {
    delete globalThis.chrome;
  });

  /** Helper: call the listener and collect the response. */
  function callListener(message, senderOverrides = {}) {
    const sender = {
      origin: "https://example.com",
      frameId: 0,
      ...senderOverrides,
    };
    return new Promise((resolve) => {
      harness.listener(message, sender, resolve);
    });
  }

  describe("forwarding valid requests", () => {
    it("forwards a valid request to sendNativeMessage", async () => {
      chrome.runtime.sendNativeMessage.mockResolvedValue({
        ok: true,
        code: "123456",
      });

      const resp = await callListener({
        action: "get_otp",
        domain: "example.com",
      });

      expect(chrome.runtime.sendNativeMessage).toHaveBeenCalledWith(
        "com.otpagent.host",
        { action: "get_otp", domain: "example.com" },
      );
      expect(resp).toEqual({ ok: true, code: "123456" });
    });

    it("passes through wait_seconds", async () => {
      chrome.runtime.sendNativeMessage.mockResolvedValue({ ok: true, code: "123456" });

      await callListener({
        action: "get_otp",
        domain: "example.com",
        wait_seconds: 30,
      });

      expect(chrome.runtime.sendNativeMessage).toHaveBeenCalledWith(
        "com.otpagent.host",
        { action: "get_otp", domain: "example.com", wait_seconds: 30 },
      );
    });

    it("ignores negative wait_seconds", async () => {
      chrome.runtime.sendNativeMessage.mockResolvedValue({ ok: true, code: "123456" });

      await callListener({
        action: "get_otp",
        domain: "example.com",
        wait_seconds: -1,
      });

      expect(chrome.runtime.sendNativeMessage).toHaveBeenCalledWith(
        "com.otpagent.host",
        { action: "get_otp", domain: "example.com" },
      );
    });

    it("drops non-numeric wait_seconds", async () => {
      chrome.runtime.sendNativeMessage.mockResolvedValue({ ok: true, code: "123456" });

      await callListener({
        action: "get_otp",
        domain: "example.com",
        wait_seconds: "30",
      });

      expect(chrome.runtime.sendNativeMessage).toHaveBeenCalledWith(
        "com.otpagent.host",
        { action: "get_otp", domain: "example.com" },
      );
    });

    it("works with sender.url fallback when origin is missing", async () => {
      chrome.runtime.sendNativeMessage.mockResolvedValue({ ok: true, code: "123456" });

      const resp = await callListener(
        { action: "get_otp", domain: "example.com" },
        { origin: undefined, url: "https://example.com/page", frameId: 0 },
      );

      expect(resp).toEqual({ ok: true, code: "123456" });
    });
  });

  describe("sender rejection", () => {
    it("rejects non-http origin (chrome-extension)", async () => {
      const resp = await callListener(
        { action: "get_otp", domain: "example.com" },
        { origin: "chrome-extension://abc123" },
      );
      expect(resp).toEqual({ ok: false, error: "invalid_request", message: "invalid_request" });
      expect(chrome.runtime.sendNativeMessage).not.toHaveBeenCalled();
    });

    it("rejects file: origin", async () => {
      const resp = await callListener(
        { action: "get_otp", domain: "example.com" },
        { origin: "file://" },
      );
      expect(resp).toEqual({ ok: false, error: "invalid_request", message: "invalid_request" });
    });

    it("rejects missing origin with no url", async () => {
      const resp = await callListener(
        { action: "get_otp", domain: "example.com" },
        { origin: undefined, url: undefined },
      );
      expect(resp).toEqual({ ok: false, error: "invalid_request", message: "invalid_request" });
    });

    it("rejects malformed sender.url fallback", async () => {
      const resp = await callListener(
        { action: "get_otp", domain: "example.com" },
        { origin: undefined, url: "not-a-valid-url", frameId: 0 },
      );
      expect(resp).toEqual({ ok: false, error: "invalid_request", message: "invalid_request" });
    });

    it("rejects subframe (frameId !== 0)", async () => {
      const resp = await callListener(
        { action: "get_otp", domain: "example.com" },
        { frameId: 1 },
      );
      expect(resp).toEqual({ ok: false, error: "invalid_request", message: "invalid_request" });
    });

    it("treats missing frameId as 0 (top-level)", async () => {
      chrome.runtime.sendNativeMessage.mockResolvedValue({ ok: true, code: "123456" });

      const resp = await callListener(
        { action: "get_otp", domain: "example.com" },
        { frameId: undefined },
      );
      expect(resp).toEqual({ ok: true, code: "123456" });
    });
  });

  describe("bad actions and message shapes", () => {
    it("rejects wrong action", async () => {
      const resp = await callListener({
        action: "other",
        domain: "example.com",
      });
      expect(resp).toEqual({ ok: false, error: "invalid_request", message: "invalid_request" });
    });

    it("rejects missing action", async () => {
      const resp = await callListener({ domain: "example.com" });
      expect(resp).toEqual({ ok: false, error: "invalid_request", message: "invalid_request" });
    });

    it("rejects non-object message", async () => {
      const resp = await callListener("string");
      expect(resp).toEqual({ ok: false, error: "invalid_request", message: "invalid_request" });
    });

    it("rejects null message", async () => {
      const resp = await callListener(null);
      expect(resp).toEqual({ ok: false, error: "invalid_request", message: "invalid_request" });
    });

    it("rejects missing domain", async () => {
      const resp = await callListener({ action: "get_otp" });
      expect(resp).toEqual({ ok: false, error: "invalid_request", message: "invalid_request" });
    });
  });

  describe("domain validation", () => {
    it("rejects empty domain", async () => {
      const resp = await callListener({ action: "get_otp", domain: "" });
      expect(resp).toEqual({ ok: false, error: "invalid_domain", message: "invalid_domain" });
    });

    it("rejects overly long domain", async () => {
      const resp = await callListener({ action: "get_otp", domain: "a".repeat(254) });
      expect(resp).toEqual({ ok: false, error: "invalid_domain", message: "invalid_domain" });
    });

    it("rejects domain with whitespace", async () => {
      const resp = await callListener({ action: "get_otp", domain: "exa mple.com" });
      expect(resp).toEqual({ ok: false, error: "invalid_domain", message: "invalid_domain" });
    });

    it("rejects URL-like domain (contains /)", async () => {
      const resp = await callListener({ action: "get_otp", domain: "example.com/path" });
      expect(resp).toEqual({ ok: false, error: "invalid_domain", message: "invalid_domain" });
    });

    it("rejects domain with scheme (contains :)", async () => {
      const resp = await callListener({ action: "get_otp", domain: "https://example.com" });
      expect(resp).toEqual({ ok: false, error: "invalid_domain", message: "invalid_domain" });
    });

    it("rejects domain with query", async () => {
      const resp = await callListener({ action: "get_otp", domain: "example.com?q=1" });
      expect(resp).toEqual({ ok: false, error: "invalid_domain", message: "invalid_domain" });
    });

    it("rejects domain with fragment", async () => {
      const resp = await callListener({ action: "get_otp", domain: "example.com#section" });
      expect(resp).toEqual({ ok: false, error: "invalid_domain", message: "invalid_domain" });
    });
  });

  describe("sendNativeMessage failure", () => {
    it("returns null when native host is unreachable", async () => {
      const debug = vi.spyOn(console, "debug");
      chrome.runtime.sendNativeMessage.mockRejectedValue(new Error("host not found"));

      const resp = await callListener({ action: "get_otp", domain: "example.com" });

      expect(resp).toBeNull();
      expect(debug).toHaveBeenCalledWith("OTP Agent: native host error", "host not found");
      debug.mockRestore();
    });
  });
});
