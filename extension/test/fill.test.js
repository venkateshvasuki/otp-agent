import { describe, it, expect, vi } from "vitest";
import { fillOTPField } from "../src/fill.js";
import { validateOTPCode } from "../src/content.js";

function setup(html = '<input id="otp" autocomplete="one-time-code" />') {
  document.body.innerHTML = html;
  return document.getElementById("otp");
}

describe("fillOTPField", () => {
  it("fills the correct field with the returned code", () => {
    const input = setup();
    fillOTPField(input, "123456");
    expect(input.value).toBe("123456");
  });

  it("dispatches input and change events", () => {
    const input = setup();
    const inputSpy = vi.fn();
    const changeSpy = vi.fn();

    input.addEventListener("input", inputSpy);
    input.addEventListener("change", changeSpy);

    fillOTPField(input, "789012");

    expect(inputSpy).toHaveBeenCalledTimes(1);
    expect(changeSpy).toHaveBeenCalledTimes(1);
  });

  it("dispatches events with bubbles: true", () => {
    const input = setup();
    const inputSpy = vi.fn();
    const changeSpy = vi.fn();
    input.addEventListener("input", inputSpy);
    input.addEventListener("change", changeSpy);

    fillOTPField(input, "456789");

    expect(inputSpy).toHaveBeenCalledTimes(1);
    expect(changeSpy).toHaveBeenCalledTimes(1);
    expect(inputSpy.mock.calls[0][0].type).toBe("input");
    expect(inputSpy.mock.calls[0][0].bubbles).toBe(true);
    expect(changeSpy.mock.calls[0][0].type).toBe("change");
    expect(changeSpy.mock.calls[0][0].bubbles).toBe(true);
  });

  it("never calls form.submit", () => {
    const input = setup(
      '<form id="login"><input id="otp" autocomplete="one-time-code" /></form>',
    );
    const form = document.getElementById("login");
    const submitSpy = vi.spyOn(form, "submit");

    fillOTPField(input, "123456");

    expect(submitSpy).not.toHaveBeenCalled();
  });
});

describe("validateOTPCode", () => {
  it("accepts 4–8 digit strings", () => {
    expect(validateOTPCode("1234")).toBe(true);
    expect(validateOTPCode("12345678")).toBe(true);
  });

  it("rejects non-string codes", () => {
    expect(validateOTPCode(undefined)).toBe(false);
    expect(validateOTPCode(null)).toBe(false);
    expect(validateOTPCode(123456)).toBe(false);
    expect(validateOTPCode({})).toBe(false);
  });

  it("rejects strings that are not 4–8 digits", () => {
    expect(validateOTPCode("abc")).toBe(false);
    expect(validateOTPCode("123")).toBe(false);
    expect(validateOTPCode("123456789")).toBe(false);
    expect(validateOTPCode("1234a")).toBe(false);
    expect(validateOTPCode("12 45")).toBe(false);
    expect(validateOTPCode("12-45")).toBe(false);
  });

  it("rejects an empty string", () => {
    expect(validateOTPCode("")).toBe(false);
  });
});
