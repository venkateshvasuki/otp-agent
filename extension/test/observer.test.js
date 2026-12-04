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
