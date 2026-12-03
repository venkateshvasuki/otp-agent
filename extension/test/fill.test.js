import { describe, it, expect, vi, beforeEach } from "vitest";
import { fillOTPField } from "../src/fill.js";

describe("fillOTPField", () => {
  /** @type {HTMLInputElement} */
  let input;

  beforeEach(() => {
    document.body.innerHTML = '<input id="otp" autocomplete="one-time-code" />';
    input = document.getElementById("otp");
  });

  it("fills the correct field with the returned code", () => {
    fillOTPField(input, "123456");
    expect(input.value).toBe("123456");
  });

  it("dispatches input and change events", () => {
    const inputSpy = vi.fn();
    const changeSpy = vi.fn();

    input.addEventListener("input", inputSpy);
    input.addEventListener("change", changeSpy);

    fillOTPField(input, "789012");

    expect(inputSpy).toHaveBeenCalledTimes(1);
    expect(changeSpy).toHaveBeenCalledTimes(1);
  });

  it("dispatches events with bubbles: true", () => {
    const events = [];
    const originalDispatch = input.dispatchEvent.bind(input);
    vi.spyOn(input, "dispatchEvent").mockImplementation((e) => {
      events.push(e);
      return originalDispatch(e);
    });

    fillOTPField(input, "456789");

    expect(events).toHaveLength(2);
    expect(events[0].type).toBe("input");
    expect(events[0].bubbles).toBe(true);
    expect(events[1].type).toBe("change");
    expect(events[1].bubbles).toBe(true);
  });

  it("never calls form.submit", () => {
    document.body.innerHTML =
      '<form id="login"><input id="otp" autocomplete="one-time-code" /></form>';
    input = document.getElementById("otp");
    const form = document.getElementById("login");
    const submitSpy = vi.spyOn(form, "submit");

    fillOTPField(input, "123456");

    expect(submitSpy).not.toHaveBeenCalled();
  });
});