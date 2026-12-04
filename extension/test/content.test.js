import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

describe("request cooldown and navigation cancellation", () => {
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

  it("does not issue a second request while one is in flight", async () => {
    let resolve1;
    chrome.runtime.sendNativeMessage.mockImplementation(
      () => new Promise((r) => { resolve1 = r; }),
    );

    const input = document.createElement("input");
    input.autocomplete = "one-time-code";
    document.body.appendChild(input);

    const p1 = tryAutofill();
    const p2 = tryAutofill();

    resolve1({ ok: true, code: "123456" });

    await p1;
    await p2;

    expect(chrome.runtime.sendNativeMessage).toHaveBeenCalledTimes(1);
  });

  it("invalidates an in-flight request when location.href changes", async () => {
    let resolve1;
    chrome.runtime.sendNativeMessage.mockImplementation(
      () => new Promise((r) => { resolve1 = r; }),
    );

    const input = document.createElement("input");
    input.autocomplete = "one-time-code";
    document.body.appendChild(input);

    const promise = tryAutofill();

    Object.defineProperty(window, "location", {
      value: {
        hostname: "example.com",
        href: "https://example.com/dashboard",
        protocol: "https:",
      },
      writable: true,
      configurable: true,
    });

    resolve1({ ok: true, code: "123456" });
    await promise;

    expect(input.value).toBe("");
    expect(chrome.runtime.sendNativeMessage).toHaveBeenCalledTimes(1);
  });

  it("fills the field on a successful round-trip", async () => {
    let resolve1;
    chrome.runtime.sendNativeMessage.mockImplementation(
      () => new Promise((r) => { resolve1 = r; }),
    );

    const input = document.createElement("input");
    input.autocomplete = "one-time-code";
    document.body.appendChild(input);

    const promise = tryAutofill();
    resolve1({ ok: true, code: "123456" });
    await promise;

    expect(input.value).toBe("123456");
    expect(chrome.runtime.sendNativeMessage).toHaveBeenCalledTimes(1);
  });
});
