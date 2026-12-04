import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { isKnownError, surfaceError } from "../src/errors.js";
import { isAllowedScheme } from "../src/content.js";

describe("isKnownError", () => {
  const known = [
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
  ];

  it.each(known)("recognises '%s'", (msg) => {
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
  let debugSpy;

  beforeEach(() => {
    debugSpy = vi.spyOn(console, "debug").mockImplementation(() => {});
  });

  afterEach(() => {
    debugSpy.mockRestore();
  });

  it("logs the error message from a valid error response", () => {
    surfaceError({ ok: false, message: "no_matching_otp" });
    expect(debugSpy).toHaveBeenCalledWith("OTP Agent:", "no_matching_otp");
  });

  it("logs 'unknown_error' for a response without a message", () => {
    surfaceError({ ok: false });
    expect(debugSpy).toHaveBeenCalledWith("OTP Agent:", "unknown_error");
  });

  it("logs 'unknown_error' for null", () => {
    surfaceError(null);
    expect(debugSpy).toHaveBeenCalledWith("OTP Agent:", "unknown_error");
  });

  it("does not throw for any known error message", () => {
    const messages = [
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
    ];

    for (const msg of messages) {
      let threw = false;
      try {
        surfaceError({ ok: false, message: msg });
      } catch {
        threw = true;
      }
      expect(threw).toBe(false);
    }
  });

  it("logs without throwing for every error response shape", () => {
    const shapes = [
      { ok: false, message: "invalid_request" },
      { ok: false, message: "invalid_domain" },
      { ok: false, message: "domain_not_configured" },
      { ok: false, message: "messages_db_unavailable" },
      { ok: false, message: "mail_unavailable" },
      { ok: false, message: "access_denied" },
      { ok: false, message: "no_matching_otp" },
      { ok: false, message: "ambiguous_otp" },
      { ok: false, message: "otp_expired" },
      { ok: false, message: "timeout" },
      { ok: false },
      null,
    ];

    for (const shape of shapes) {
      let threw = false;
      try {
        surfaceError(shape);
      } catch {
        threw = true;
      }
      expect(threw).toBe(false);
    }
  });
});

describe("isAllowedScheme", () => {
  it("accepts http: and https:", () => {
    expect(isAllowedScheme("http:")).toBe(true);
    expect(isAllowedScheme("https:")).toBe(true);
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
  /** @type {() => Promise<void>} */
  let tryAutofill;

  beforeEach(async () => {
    document.body.innerHTML = "";
    vi.resetModules();

    vi.doMock("../src/observer.js", () => ({
      observeOTPFields: vi.fn(),
    }));

    globalThis.chrome = {
      runtime: { sendNativeMessage: vi.fn() },
    };

    const mod = await import("../src/content.js");
    tryAutofill = mod.tryAutofill;
  });

  afterEach(() => {
    delete globalThis.chrome;
  });

  it("does not request an OTP on a chrome:// page", async () => {
    Object.defineProperty(window, "location", {
      value: {
        hostname: "",
        href: "chrome://extensions",
        protocol: "chrome:",
      },
      writable: true,
      configurable: true,
    });

    const input = document.createElement("input");
    input.autocomplete = "one-time-code";
    document.body.appendChild(input);

    await tryAutofill();

    expect(chrome.runtime.sendNativeMessage).not.toHaveBeenCalled();
  });

  it("does not request an OTP on a file:// page", async () => {
    Object.defineProperty(window, "location", {
      value: {
        hostname: "",
        href: "file:///Users/test/page.html",
        protocol: "file:",
      },
      writable: true,
      configurable: true,
    });

    const input = document.createElement("input");
    input.autocomplete = "one-time-code";
    document.body.appendChild(input);

    await tryAutofill();

    expect(chrome.runtime.sendNativeMessage).not.toHaveBeenCalled();
  });

  it("does not request an OTP on an about: page", async () => {
    Object.defineProperty(window, "location", {
      value: {
        hostname: "",
        href: "about:blank",
        protocol: "about:",
      },
      writable: true,
      configurable: true,
    });

    const input = document.createElement("input");
    input.autocomplete = "one-time-code";
    document.body.appendChild(input);

    await tryAutofill();

    expect(chrome.runtime.sendNativeMessage).not.toHaveBeenCalled();
  });
});

describe("non-empty field not overwritten", () => {
  /** @type {() => Promise<void>} */
  let tryAutofill;

  beforeEach(async () => {
    document.body.innerHTML = "";
    vi.resetModules();

    vi.doMock("../src/observer.js", () => ({
      observeOTPFields: vi.fn(),
    }));

    globalThis.chrome = {
      runtime: { sendNativeMessage: vi.fn() },
    };

    Object.defineProperty(window, "location", {
      value: {
        hostname: "example.com",
        href: "https://example.com/login",
        protocol: "https:",
      },
      writable: true,
      configurable: true,
    });

    const mod = await import("../src/content.js");
    tryAutofill = mod.tryAutofill;
  });

  afterEach(() => {
    delete globalThis.chrome;
  });

  it("does not overwrite a field that already has a value", async () => {
    chrome.runtime.sendNativeMessage.mockResolvedValue({
      ok: true,
      code: "123456",
    });

    const input = document.createElement("input");
    input.autocomplete = "one-time-code";
    input.value = "existing-value";
    document.body.appendChild(input);

    await tryAutofill();

    // Not called because every field is non-empty — no request issued.
    expect(chrome.runtime.sendNativeMessage).not.toHaveBeenCalled();
    expect(input.value).toBe("existing-value");
  });
});
