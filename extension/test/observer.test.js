import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { observeOTPFields } from "../src/observer.js";

describe("observeOTPFields", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
  });

  it("detects a late-rendered OTP field via MutationObserver", async () => {
    const spy = vi.fn();
    const stop = observeOTPFields(spy);

    const input = document.createElement("input");
    input.autocomplete = "one-time-code";
    document.body.appendChild(input);

    // MutationObserver callbacks are microtasks.
    await new Promise((resolve) => queueMicrotask(resolve));

    stop();
    expect(spy).toHaveBeenCalledTimes(1);
  });

  it("does not fire on unrelated DOM mutations", async () => {
    const spy = vi.fn();
    const stop = observeOTPFields(spy);

    document.body.appendChild(document.createElement("div"));

    await new Promise((resolve) => queueMicrotask(resolve));

    stop();
    expect(spy).not.toHaveBeenCalled();
  });
});

describe("request cooldown and navigation cancellation", () => {
  /** @type {() => void} */
  let resolveSend;
  /** @type {() => Promise<void>} */
  let tryAutofill;

  beforeEach(async () => {
    document.body.innerHTML = "";
    vi.resetModules();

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
      value: { hostname: "example.com" },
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

  it("invalidates an in-flight request when hostname changes", async () => {
    const input = document.createElement("input");
    input.autocomplete = "one-time-code";
    document.body.appendChild(input);

    const promise = tryAutofill();

    Object.defineProperty(window, "location", {
      value: { hostname: "other.example.com" },
      writable: true,
      configurable: true,
    });

    resolveSend({ ok: true, code: "123456" });
    await promise;

    expect(input.value).toBe("");
  });
});
