import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

/** Resolve from outside while keeping all bindings immutable. */
function makeDeferred() {
  const cell = {};
  const promise = new Promise((resolve) => {
    cell.resolve = resolve;
  });
  return { promise, resolve: cell.resolve };
}

describe("request cooldown and navigation cancellation", () => {
  /** @type {() => Promise<void>} */
  const harness = { tryAutofill: null };

  beforeEach(async () => {
    document.body.innerHTML = "";
    vi.resetModules();
    vi.useFakeTimers();

    vi.doMock("../src/observer.js", () => ({
      observeOTPFields: vi.fn(),
    }));

    globalThis.chrome = {
      runtime: { sendMessage: vi.fn() },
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
    harness.tryAutofill = mod.tryAutofill;
  });

  afterEach(() => {
    delete globalThis.chrome;
    vi.useRealTimers();
  });

  it("does not issue a second request while one is in flight", async () => {
    const deferred = makeDeferred();
    chrome.runtime.sendMessage.mockImplementation(() => deferred.promise);

    const input = document.createElement("input");
    input.autocomplete = "one-time-code";
    document.body.appendChild(input);

    const p1 = harness.tryAutofill();
    const p2 = harness.tryAutofill();

    deferred.resolve({ ok: true, code: "123456" });

    await p1;
    await p2;

    expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(1);
  });

  it("invalidates an in-flight request when location.href changes", async () => {
    const deferred = makeDeferred();
    chrome.runtime.sendMessage.mockImplementation(() => deferred.promise);

    const input = document.createElement("input");
    input.autocomplete = "one-time-code";
    document.body.appendChild(input);

    const promise = harness.tryAutofill();

    Object.defineProperty(window, "location", {
      value: {
        hostname: "example.com",
        href: "https://example.com/dashboard",
        protocol: "https:",
      },
      writable: true,
      configurable: true,
    });

    deferred.resolve({ ok: true, code: "123456" });
    await promise;

    expect(input.value).toBe("");
    expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(1);
  });

  it("fills the field on a successful round-trip", async () => {
    const deferred = makeDeferred();
    chrome.runtime.sendMessage.mockImplementation(() => deferred.promise);

    const input = document.createElement("input");
    input.autocomplete = "one-time-code";
    document.body.appendChild(input);

    const promise = harness.tryAutofill();
    deferred.resolve({ ok: true, code: "123456" });
    await promise;

    expect(input.value).toBe("123456");
    expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(1);
  });

  it("suppresses requests during cooldown after a failed response", async () => {
    // First request: fail.
    chrome.runtime.sendMessage.mockResolvedValue({ ok: false, error: "unavailable" });

    const input = document.createElement("input");
    input.autocomplete = "one-time-code";
    document.body.appendChild(input);

    await harness.tryAutofill();
    expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(1);

    // Second call within cooldown: no request.
    await harness.tryAutofill();
    expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(1);

    // Advance past cooldown.
    vi.advanceTimersByTime(6_000);

    // New request should go out.
    const deferred = makeDeferred();
    chrome.runtime.sendMessage.mockImplementation(() => deferred.promise);

    const p3 = harness.tryAutofill();
    deferred.resolve({ ok: true, code: "999999" });
    await p3;

    expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(2);
  });

  it("suppresses requests during cooldown after an empty (null) response", async () => {
    chrome.runtime.sendMessage.mockResolvedValue(null);

    const input = document.createElement("input");
    input.autocomplete = "one-time-code";
    document.body.appendChild(input);

    await harness.tryAutofill();
    expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(1);

    // Within cooldown.
    await harness.tryAutofill();
    expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(1);

    // After cooldown.
    vi.advanceTimersByTime(6_000);

    const deferred = makeDeferred();
    chrome.runtime.sendMessage.mockImplementation(() => deferred.promise);

    const p3 = harness.tryAutofill();
    deferred.resolve({ ok: true, code: "888888" });
    await p3;

    expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(2);
  });

  it("allows a new request once the cooldown elapses", async () => {
    // First fail: sets cooldown.
    chrome.runtime.sendMessage.mockResolvedValue({ ok: false, error: "timeout" });
    const input = document.createElement("input");
    input.autocomplete = "one-time-code";
    document.body.appendChild(input);

    await harness.tryAutofill();
    expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(1);

    // Wait past cooldown.
    vi.advanceTimersByTime(6_000);

    // Now succeed.
    const deferred = makeDeferred();
    chrome.runtime.sendMessage.mockImplementation(() => deferred.promise);
    const p2 = harness.tryAutofill();
    deferred.resolve({ ok: true, code: "777777" });
    await p2;

    expect(input.value).toBe("777777");
    expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(2);
  });
});

describe("tryAutofill split-OTP path", () => {
  /** @type {() => Promise<void>} */
  const harness = { tryAutofill: null };

  beforeEach(async () => {
    document.body.innerHTML = "";
    vi.resetModules();

    vi.doMock("../src/observer.js", () => ({
      observeOTPFields: vi.fn(),
    }));

    globalThis.chrome = {
      runtime: { sendMessage: vi.fn() },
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
    harness.tryAutofill = mod.tryAutofill;
  });

  afterEach(() => {
    delete globalThis.chrome;
  });

  function setSplitBody() {
    document.body.innerHTML = `
      <div>
        <input name="otp-0" maxlength="1" />
        <input name="otp-1" maxlength="1" />
        <input name="otp-2" maxlength="1" />
        <input name="otp-3" maxlength="1" />
        <input name="otp-4" maxlength="1" />
        <input name="otp-5" maxlength="1" />
      </div>
    `;
    return Array.from(document.querySelectorAll("input"));
  }

  it("does not issue a second split request while one is in flight", async () => {
    const deferred = makeDeferred();
    chrome.runtime.sendMessage.mockImplementation(() => deferred.promise);

    setSplitBody();

    const p1 = harness.tryAutofill();
    const p2 = harness.tryAutofill();

    deferred.resolve({ ok: true, code: "123456" });

    await p1;
    await p2;

    expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(1);
  });

  it("aborts a split fill when location.href changes while in-flight", async () => {
    const deferred = makeDeferred();
    chrome.runtime.sendMessage.mockImplementation(() => deferred.promise);

    const boxes = setSplitBody();

    const promise = harness.tryAutofill();

    Object.defineProperty(window, "location", {
      value: {
        hostname: "example.com",
        href: "https://example.com/dashboard",
        protocol: "https:",
      },
      writable: true,
      configurable: true,
    });

    deferred.resolve({ ok: true, code: "123456" });
    await promise;

    expect(boxes.every((b) => b.value === "")).toBe(true);
    expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(1);
  });

  it("aborts a split fill when a box goes stale (removed from DOM)", async () => {
    const deferred = makeDeferred();
    chrome.runtime.sendMessage.mockImplementation(() => deferred.promise);

    const boxes = setSplitBody();
    // Remove one box after detection but before fill
    boxes[0].remove();

    const promise = harness.tryAutofill();

    // freshGroup.every(el => el.isConnected) fails → abort
    deferred.resolve({ ok: true, code: "123456" });
    await promise;

    expect(boxes.slice(1).every((b) => b.value === "")).toBe(true);
    expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(1);
  });

  it("aborts a split fill when re-detection returns zero groups", async () => {
    const deferred = makeDeferred();
    chrome.runtime.sendMessage.mockImplementation(() => deferred.promise);

    const boxes = setSplitBody();

    const promise = harness.tryAutofill();

    // Clear the DOM before resolve so re-detection finds nothing.
    document.body.innerHTML = "";
    deferred.resolve({ ok: true, code: "123456" });
    await promise;

    expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(1);
  });

  it("aborts a split fill when a box is pre-filled (allEmpty fails)", async () => {
    const deferred = makeDeferred();
    chrome.runtime.sendMessage.mockImplementation(() => deferred.promise);

    const boxes = setSplitBody();
    boxes[2].value = "3";

    const promise = harness.tryAutofill();
    deferred.resolve({ ok: true, code: "123456" });
    await promise;

    // boxes were not changed
    expect(boxes[0].value).toBe("");
    expect(boxes[1].value).toBe("");
    expect(boxes[2].value).toBe("3"); // unchanged, left as-is
    expect(boxes[3].value).toBe("");
    expect(boxes[4].value).toBe("");
    expect(boxes[5].value).toBe("");
    expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(1);
  });

  it("suppresses a split request during cooldown after failure", async () => {
    vi.useFakeTimers();
    try {
      chrome.runtime.sendMessage.mockResolvedValue({ ok: false, error: "no_matching_otp" });
      const boxes = setSplitBody();

      await harness.tryAutofill();
      expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(1);

      await harness.tryAutofill();
      expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(1);

      vi.advanceTimersByTime(6_000);

      const deferred = makeDeferred();
      chrome.runtime.sendMessage.mockImplementation(() => deferred.promise);
      const p = harness.tryAutofill();
      deferred.resolve({ ok: true, code: "123456" });
      await p;

      expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(2);
      expect(boxes[0].value).toBe("1");
    } finally {
      vi.useRealTimers();
    }
  });

  it("aborts a split fill when code length mismatches boxes (fail-closed)", async () => {
    const deferred = makeDeferred();
    chrome.runtime.sendMessage.mockImplementation(() => deferred.promise);

    const boxes = setSplitBody();

    const promise = harness.tryAutofill();
    // 8-digit code, 6-box group → fillSplitOTPGroup returns false
    deferred.resolve({ ok: true, code: "12345678" });
    await promise;

    expect(boxes.every((b) => b.value === "")).toBe(true);
    expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(1);
  });

  it("fills a 6-box split group left-to-right on exact match", async () => {
    const deferred = makeDeferred();
    chrome.runtime.sendMessage.mockImplementation(() => deferred.promise);

    const boxes = setSplitBody();

    const promise = harness.tryAutofill();
    deferred.resolve({ ok: true, code: "123456" });
    await promise;

    expect(boxes[0].value).toBe("1");
    expect(boxes[1].value).toBe("2");
    expect(boxes[2].value).toBe("3");
    expect(boxes[3].value).toBe("4");
    expect(boxes[4].value).toBe("5");
    expect(boxes[5].value).toBe("6");
    expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(1);
  });

  it("takes the split path over the single-input path when both exist", async () => {
    const deferred = makeDeferred();
    chrome.runtime.sendMessage.mockImplementation(() => deferred.promise);

    // Split group
    const boxes = setSplitBody();
    // Also add a single-input field
    const single = document.createElement("input");
    single.autocomplete = "one-time-code";
    document.body.appendChild(single);

    const promise = harness.tryAutofill();
    deferred.resolve({ ok: true, code: "123456" });
    await promise;

    // Split group was filled
    expect(boxes[0].value).toBe("1");
    // Single input was NOT filled (split path returned early)
    expect(single.value).toBe("");
    expect(chrome.runtime.sendMessage).toHaveBeenCalledTimes(1);
  });
});
