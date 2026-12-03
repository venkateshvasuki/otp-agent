import { describe, it, expect, beforeEach } from "vitest";
import { detectOTPInputs } from "../src/detector.js";

beforeEach(() => {
  document.body.innerHTML = "";
});

function setBody(html) {
  document.body.innerHTML = html;
}

describe("detectOTPInputs", () => {
  describe("autocomplete", () => {
    it("detects an input with autocomplete='one-time-code'", () => {
      setBody('<input autocomplete="one-time-code" />');
      const result = detectOTPInputs();
      expect(result).toHaveLength(1);
      expect(result[0].autocomplete).toBe("one-time-code");
    });
  });

  describe("name / id / placeholder", () => {
    it("detects an input with name containing 'otp'", () => {
      setBody('<input name="otp_code" />');
      expect(detectOTPInputs()).toHaveLength(1);
    });

    it("detects an input with id containing 'verification'", () => {
      setBody('<input id="verification-token" />');
      expect(detectOTPInputs()).toHaveLength(1);
    });

    it("detects an input with placeholder containing 'token'", () => {
      setBody('<input placeholder="Enter 2FA token" />');
      expect(detectOTPInputs()).toHaveLength(1);
    });
  });

  describe("accessible label", () => {
    it("detects an input with aria-label containing a keyword", () => {
      setBody('<input aria-label="One-time password" />');
      expect(detectOTPInputs()).toHaveLength(1);
    });

    it("detects an input with an associated <label> element", () => {
      setBody('<label for="pin">PIN code</label><input id="pin" />');
      expect(detectOTPInputs()).toHaveLength(1);
    });

    it("detects an input with aria-labelledby", () => {
      setBody(
        '<span id="lbl">MFA code</span><input aria-labelledby="lbl" />',
      );
      expect(detectOTPInputs()).toHaveLength(1);
    });
  });

  describe("non-detection of ordinary text inputs", () => {
    it("does not detect a standard text input", () => {
      setBody(
        '<input type="text" name="username" placeholder="Enter username" />',
      );
      expect(detectOTPInputs()).toHaveLength(0);
    });

    it("does not detect a search input", () => {
      setBody('<input type="search" name="q" />');
      expect(detectOTPInputs()).toHaveLength(0);
    });

    it("does not detect a password input", () => {
      setBody('<input type="password" autocomplete="one-time-code" />');
      expect(detectOTPInputs()).toHaveLength(0);
    });

    it("does not detect a hidden input", () => {
      setBody('<input type="hidden" name="otp" />');
      expect(detectOTPInputs()).toHaveLength(0);
    });
  });
});
