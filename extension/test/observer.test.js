import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { observeOTPFields } from "../src/observer.js";

describe("observeOTPFields", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
  });

  it("fires on an added non-hidden input", async () => {
    const spy = vi.fn();
    const stop = observeOTPFields(spy);

    document.body.appendChild(document.createElement("input"));
    await new Promise((resolve) => queueMicrotask(resolve));

    stop();
    expect(spy).toHaveBeenCalledTimes(1);
  });

  it("coalesces multiple mutations into one callback per tick", async () => {
    const spy = vi.fn();
    const stop = observeOTPFields(spy);

    document.body.appendChild(document.createElement("div"));
    document.body.appendChild(document.createElement("span"));
    document.body.appendChild(document.createElement("input"));
    await new Promise((resolve) => queueMicrotask(resolve));

    stop();
    expect(spy).toHaveBeenCalledTimes(1);
  });

  it("does not fire on non-input mutations", async () => {
    const spy = vi.fn();
    const stop = observeOTPFields(spy);

    document.body.appendChild(document.createElement("div"));
    await new Promise((resolve) => queueMicrotask(resolve));

    stop();
    expect(spy).not.toHaveBeenCalled();
  });

  it("fires for an input nested in a container", async () => {
    const spy = vi.fn();
    const stop = observeOTPFields(spy);

    const div = document.createElement("div");
    div.innerHTML = '<input autocomplete="one-time-code">';
    document.body.appendChild(div);
    await new Promise((resolve) => queueMicrotask(resolve));

    stop();
    expect(spy).toHaveBeenCalledTimes(1);
  });

  it("does not fire for a hidden input", async () => {
    const spy = vi.fn();
    const stop = observeOTPFields(spy);

    const input = document.createElement("input");
    input.type = "hidden";
    document.body.appendChild(input);
    await new Promise((resolve) => queueMicrotask(resolve));

    stop();
    expect(spy).not.toHaveBeenCalled();
  });
});

describe("request cooldown and navigation cancellation", () => {
  /** @type {(value: unknown) => void} */
  let resolveSend;
  /** @type {() => Promise<void>} */
  let tryAutofill;

  beforeEach(async () => {
    document.body.innerHTML = "";
    vi.resetModules();

    // Prevent content.js's module-level side effects from registering
    // a real MutationObserver (which interferes with other tests).
    vi.doMock("../src/observer.js", () => ({
      observeOTPFields: vi.fn(),
    }));

    globalThis.chrome = {
      runtime: {
        sendNativeMessage: vi.fn(
          () =>
            new Promise((resolve) => {
              resolveSend = resolve;
            }),
        ),
      },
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
    const input = document.createElement("input");
    input.autocomplete = "one-time-code";
    document.body.appendChild(input);

    const p1 = tryAutofill();
    const p2 = tryAutofill();

    resolveSend({ ok: true, code: "123456" });

    await p1;
    await p2;

    expect(chrome.runtime.sendNativeMessage).toHaveBeenCalledTimes(1);
  });

  it("invalidates an in-flight request when location.href changes", async () => {
    const input = document.createElement("input");
    input.autocomplete = "one-time-code";
    document.body.appendChild(input);

    const promise = tryAutofill();

    Object.defineProperty(window, "location", {
      value: {
        hostname: "example.com",
        href: "https://example.com/dashboard",
      },
      writable: true,
      configurable: true,
    });

    resolveSend({ ok: true, code: "123456" });
    await promise;

    expect(input.value).toBe("");
    expect(chrome.runtime.sendNativeMessage).toHaveBeenCalledTimes(1);
  });

  it("fills the field on a successful round-trip", async () => {
    const input = document.createElement("input");
    input.autocomplete = "one-time-code";
    document.body.appendChild(input);

    const promise = tryAutofill();
    resolveSend({ ok: true, code: "123456" });
    await promise;

    expect(input.value).toBe("123456");
    expect(chrome.runtime.sendNativeMessage).toHaveBeenCalledTimes(1);
  });
});
