import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { observeOTPFields } from "../src/observer.js";

describe("observeOTPFields", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("fires on an added non-hidden input", async () => {
    const spy = vi.fn();
    const stop = observeOTPFields(spy);

    document.body.appendChild(document.createElement("input"));
    // Flush microtask (MutationObserver) then run the debounce timer.
    await Promise.resolve();
    vi.runAllTimers();

    stop();
    expect(spy).toHaveBeenCalledTimes(1);
  });

  it("coalesces multiple mutations into one callback per tick", async () => {
    const spy = vi.fn();
    const stop = observeOTPFields(spy);

    document.body.appendChild(document.createElement("div"));
    document.body.appendChild(document.createElement("span"));
    document.body.appendChild(document.createElement("input"));
    await Promise.resolve();
    vi.runAllTimers();

    stop();
    expect(spy).toHaveBeenCalledTimes(1);
  });

  it("does not fire on non-input mutations", async () => {
    const spy = vi.fn();
    const stop = observeOTPFields(spy);

    document.body.appendChild(document.createElement("div"));
    await Promise.resolve();
    vi.runAllTimers();

    stop();
    expect(spy).not.toHaveBeenCalled();
  });

  it("fires for an input nested in a container", async () => {
    const spy = vi.fn();
    const stop = observeOTPFields(spy);

    const div = document.createElement("div");
    div.innerHTML = '<input autocomplete="one-time-code">';
    document.body.appendChild(div);
    await Promise.resolve();
    vi.runAllTimers();

    stop();
    expect(spy).toHaveBeenCalledTimes(1);
  });

  it("does not fire for a hidden input", async () => {
    const spy = vi.fn();
    const stop = observeOTPFields(spy);

    const input = document.createElement("input");
    input.type = "hidden";
    document.body.appendChild(input);
    await Promise.resolve();
    vi.runAllTimers();

    stop();
    expect(spy).not.toHaveBeenCalled();
  });

  it("debounces handlers without losing a later OTP input", async () => {
    const spy = vi.fn();
    const stop = observeOTPFields(spy, 300);

    document.body.appendChild(document.createElement("input"));
    await Promise.resolve();
    // Advance partway — timer is still pending.
    vi.advanceTimersByTime(200);

    // Second mutation resets the timer.
    document.body.appendChild(document.createElement("input"));
    await Promise.resolve();
    // Advance past the original deadline but not the reset.
    vi.advanceTimersByTime(200);
    // spy should not have fired yet.
    expect(spy).toHaveBeenCalledTimes(0);
    // Now advance past the new deadline.
    vi.advanceTimersByTime(200);

    stop();
    expect(spy).toHaveBeenCalledTimes(1);
  });
});
