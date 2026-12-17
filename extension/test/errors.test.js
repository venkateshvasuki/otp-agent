import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { isKnownError, surfaceError, KNOWN, isAllowedScheme } from "../src/errors.js";

/**
 * Set up jsdom + mocks for a `tryAutofill` test that needs the content-script entry.
 * Returns the imported `tryAutofill` function.
 * @returns {Promise<() => Promise<void>>}
 */
async function setupContentScript({ protocol = "https:", href = "https://example.com/login", hostname = "example.com" } = {}) {
  document.body.innerHTML = "";
  vi.resetModules();

  vi.doMock("../src/observer.js", () => ({
    observeOTPFields: vi.fn(),
  }));

  globalThis.chrome = {
    runtime: { sendMessage: vi.fn() },
  };

  Object.defineProperty(window, "location", {
    value: { hostname, href, protocol },
    writable: true,
    configurable: true,
  });

  const mod = await import("../src/content.js");
  return mod.tryAutofill;
}

describe("isKnownError", () => {
  it("matches the design §5 catalog exactly", () => {
    expect(KNOWN).toEqual([
      "invalid_request",
      "invalid_domain",
      "domain_not_configured",
      "messages_db_unavailable",
      "mail_unavailable",
      "access_denied",
      "no_matching_otp",
      "ambiguous_otp",
      "otp_expired",
      "timeout",
    ]);
  });

  it.each(KNOWN)("recognises '%s'", (msg) => {
    expect(isKnownError(msg)).toBe(true);
  });

  it("returns false for an unknown message", () => {
    expect(isKnownError("not_a_code")).toBe(false);
  });

  it("returns false for a non-string", () => {
    expect(isKnownError(null)).toBe(false);
    expect(isKnownError(42)).toBe(false);
    expect(isKnownError({})).toBe(false);
    expect(isKnownError(undefined)).toBe(false);
  });
});

describe("surfaceError", () => {
  const harness = { debugSpy: null };

  beforeEach(() => {
    harness.debugSpy = vi.spyOn(console, "debug").mockImplementation(() => {});
  });

  afterEach(() => {
    harness.debugSpy.mockRestore();
  });

  it.each(KNOWN)("logs known message '%s' without throwing", (msg) => {
    expect(() => surfaceError({ ok: false, message: msg })).not.toThrow();
    expect(harness.debugSpy).toHaveBeenCalledWith("OTP Agent:", msg);
  });

  it("uses sentinel for an unknown message string", () => {
    surfaceError({ ok: false, message: "x123456" });
    expect(harness.debugSpy).toHaveBeenCalledWith("OTP Agent:", "unknown_error");
  });

  it("uses sentinel for a response without a message", () => {
    surfaceError({ ok: false });
    expect(harness.debugSpy).toHaveBeenCalledWith("OTP Agent:", "unknown_error");
  });

  it("uses sentinel for null", () => {
    surfaceError(null);
    expect(harness.debugSpy).toHaveBeenCalledWith("OTP Agent:", "unknown_error");
  });

  it("prefers the typed error field over message", () => {
    surfaceError({ ok: false, error: "timeout", message: "ignored" });
    expect(harness.debugSpy).toHaveBeenCalledWith("OTP Agent:", "timeout");
  });

  it("falls back to message when the typed error is absent", () => {
    surfaceError({ ok: false, message: "timeout" });
    expect(harness.debugSpy).toHaveBeenCalledWith("OTP Agent:", "timeout");
  });
});

describe("isAllowedScheme", () => {
  it("accepts https:", () => {
    expect(isAllowedScheme("https:")).toBe(true);
  });

  it("rejects http:", () => {
    expect(isAllowedScheme("http:")).toBe(false);
  });

  it("rejects chrome:", () => {
    expect(isAllowedScheme("chrome:")).toBe(false);
  });

  it("rejects file:", () => {
    expect(isAllowedScheme("file:")).toBe(false);
  });

  it("rejects about:", () => {
    expect(isAllowedScheme("about:")).toBe(false);
  });
});

describe("scheme validation in tryAutofill", () => {
  afterEach(() => {
    delete globalThis.chrome;
  });

  it.each([
    ["http:", "http://example.com/login"],
    ["chrome:", "chrome://extensions"],
    ["file:", "file:///Users/test/page.html"],
    ["about:", "about:blank"],
  ])("does not request an OTP on a %s page", async (protocol, href) => {
    const tryAutofill = await setupContentScript({ protocol, href, hostname: "" });

    const input = document.createElement("input");
    input.autocomplete = "one-time-code";
    document.body.appendChild(input);

    await tryAutofill();

    expect(chrome.runtime.sendMessage).not.toHaveBeenCalled();
  });
});

describe("host error response in tryAutofill", () => {
  const harness = { debugSpy: null };

  beforeEach(async () => {
    harness.debugSpy = vi.spyOn(console, "debug").mockImplementation(() => {});
  });

  afterEach(() => {
    harness.debugSpy.mockRestore();
    delete globalThis.chrome;
  });

  it("does not fill the field and surfaces the error", async () => {
    const tryAutofill = await setupContentScript();

    chrome.runtime.sendMessage.mockResolvedValue({
      ok: false,
      message: "no_matching_otp",
    });

    const input = document.createElement("input");
    input.autocomplete = "one-time-code";
    document.body.appendChild(input);

    await tryAutofill();

    expect(input.value).toBe("");
    expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(1);
    expect(harness.debugSpy).toHaveBeenCalledWith("OTP Agent:", "no_matching_otp");
  });
});

describe("non-empty field not overwritten", () => {
  afterEach(() => {
    delete globalThis.chrome;
  });

  it("does not overwrite a field that already has a value", async () => {
    const tryAutofill = await setupContentScript();

    chrome.runtime.sendMessage.mockResolvedValue({
      ok: true,
      code: "123456",
    });

    const input = document.createElement("input");
    input.autocomplete = "one-time-code";
    input.value = "existing-value";
    document.body.appendChild(input);

    await tryAutofill();

    expect(chrome.runtime.sendMessage).not.toHaveBeenCalled();
    expect(input.value).toBe("existing-value");
  });
});
