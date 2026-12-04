import { describe, it, expect, vi, beforeEach } from "vitest";
import { observeOTPFields } from "../src/observer.js";

describe("observeOTPFields", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
  });

  it("fires on an added element (MutationObserver)", async () => {
    const spy = vi.fn();
    const stop = observeOTPFields(spy);

    document.body.appendChild(document.createElement("input"));

    // MutationObserver callback fires as a microtask; coalescing
    // schedules an inner queueMicrotask.  Yield twice.
    await Promise.resolve();
    await Promise.resolve();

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
    await Promise.resolve();

    stop();
    expect(spy).toHaveBeenCalledTimes(1);
  });
});