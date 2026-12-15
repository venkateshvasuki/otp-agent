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

    it("detects an input with uppercase autocomplete", () => {
      setBody('<input autocomplete="ONE-TIME-CODE" />');
      expect(detectOTPInputs()).toHaveLength(1);
    });

    it("detects an input with compound autocomplete token", () => {
      setBody('<input autocomplete="section-billing one-time-code" />');
      expect(detectOTPInputs()).toHaveLength(1);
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

    it("detects an input wrapped in a <label> element", () => {
      setBody('<label>OTP code <input /></label>');
      expect(detectOTPInputs()).toHaveLength(1);
    });

    it("does not detect input with aria-labelledby pointing to missing id", () => {
      setBody('<input aria-labelledby="missing" />');
      expect(detectOTPInputs()).toHaveLength(0);
    });
  });

  describe("numeric and telephone OTP inputs", () => {
    it("detects OTP on a type=number input with autocomplete", () => {
      setBody('<input type="number" autocomplete="one-time-code" />');
      expect(detectOTPInputs()).toHaveLength(1);
    });

    it("detects OTP on a type=tel input with autocomplete", () => {
      setBody('<input type="tel" autocomplete="one-time-code" />');
      expect(detectOTPInputs()).toHaveLength(1);
    });
  });

  describe("token-boundary matching", () => {
    it("detects true positive passcode", () => {
      setBody('<input name="passcode" />');
      expect(detectOTPInputs()).toHaveLength(1);
    });

    it("detects true positive 2fa in name", () => {
      setBody('<input name="2fa_code" />');
      expect(detectOTPInputs()).toHaveLength(1);
    });

    it("rejects false positive shipping (contains 'pin' but not as token)", () => {
      setBody('<input name="shipping" />');
      expect(detectOTPInputs()).toHaveLength(0);
    });

    it("rejects false positive typing", () => {
      setBody('<input name="typing" />');
      expect(detectOTPInputs()).toHaveLength(0);
    });

    it("rejects false positive spinning", () => {
      setBody('<input name="spinning" />');
      expect(detectOTPInputs()).toHaveLength(0);
    });

    it("detects a true token after an earlier embedded occurrence", () => {
      setBody('<input placeholder="unpin your pin" />');
      expect(detectOTPInputs()).toHaveLength(1);
    });
  });

  describe("aria-labelledby special characters", () => {
    it("does not throw and does not match with quote in id", () => {
      setBody(
        '<span id="lbl">hello</span><input aria-labelledby="id&quot;" />',
      );
      expect(() => detectOTPInputs()).not.toThrow();
      expect(detectOTPInputs()).toHaveLength(0);
    });

    it("does not throw and does not match with backslash in id", () => {
      setBody(
        '<span id="extras">otp</span><input aria-labelledby="id\\x" />',
      );
      expect(() => detectOTPInputs()).not.toThrow();
      expect(detectOTPInputs()).toHaveLength(0);
    });

    it("does not throw on whitespace-only aria-labelledby for element root", () => {
      setBody(
        '<div id="root"><span id="lbl">otp</span><input aria-labelledby=" " /></div>',
      );
      const root = document.getElementById("root");
      expect(() => detectOTPInputs(root)).not.toThrow();
      expect(detectOTPInputs(root)).toHaveLength(0);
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
