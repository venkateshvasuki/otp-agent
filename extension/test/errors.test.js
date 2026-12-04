import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { isKnownError, surfaceError, KNOWN, isAllowedScheme } from "../src/errors.js";

describe("isKnownError", () => {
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
  let debugSpy;

  beforeEach(() => {
    debugSpy = vi.spyOn(console, "debug").mockImplementation(() => {});
  });

  afterEach(() => {
    debugSpy.mockRestore();
  });

  it.each(KNOWN)("logs known message '%s' without throwing", (msg) => {
    let threw = false;
    try {
      surfaceError({ ok: false, message: msg });
    } catch {
      threw = true;
    }
    expect(threw).toBe(false);
    expect(debugSpy).toHaveBeenCalledWith("OTP Agent:", msg);
  });

  it("uses sentinel for an unknown message string", () => {
    surfaceError({ ok: false, message: "x123456" });
    expect(debugSpy).toHaveBeenCalledWith("OTP Agent:", "<no message>");
  });

  it("uses sentinel for a response without a message", () => {
    surfaceError({ ok: false });
    expect(debugSpy).toHaveBeenCalledWith("OTP Agent:", "<no message>");
  });

  it("uses sentinel for null", () => {
    surfaceError(null);
    expect(debugSpy).toHaveBeenCalledWith("OTP Agent:", "<no message>");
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

  it.each([
    ["chrome:", "chrome://extensions"],
    ["file:", "file:///Users/test/page.html"],
    ["about:", "about:blank"],
  ])("does not request an OTP on a %s page", async (protocol, href) => {
    Object.defineProperty(window, "location", {
      value: { hostname: "", href, protocol },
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

describe("host error response in tryAutofill", () => {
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

    vi.spyOn(console, "debug").mockImplementation(() => {});

    const mod = await import("../src/content.js");
    tryAutofill = mod.tryAutofill;
  });

  afterEach(() => {
    delete globalThis.chrome;
    console.debug.mockRestore();
  });

  it("does not fill the field on an error response", async () => {
    chrome.runtime.sendNativeMessage.mockResolvedValue({
      ok: false,
      message: "no_matching_otp",
    });

    const input = document.createElement("input");
    input.autocomplete = "one-time-code";
    document.body.appendChild(input);

    await tryAutofill();

    expect(input.value).toBe("");
    expect(chrome.runtime.sendNativeMessage).toHaveBeenCalledTimes(1);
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

    expect(chrome.runtime.sendNativeMessage).not.toHaveBeenCalled();
    expect(input.value).toBe("existing-value");
  });
});
