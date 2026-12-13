import { describe, it, expect, beforeEach } from "vitest";
import {
  applyHostConfig,
  otpKeywords,
  nonOTPTypes,
  nativeTimeoutMs,
  _resetConfig,
} from "../src/config.js";

describe("config", () => {
  beforeEach(() => {
    _resetConfig();
  });

  describe("built-in defaults", () => {
    it("has the expected default keywords", () => {
      const kw = otpKeywords();
      expect(kw).toContain("otp");
      expect(kw).toContain("verification");
      expect(kw).not.toContain("custom-keyword");
    });

    it("has the expected default non-OTP types", () => {
      const types = nonOTPTypes();
      expect(types.has("password")).toBe(true);
      expect(types.has("submit")).toBe(true);
      expect(types.has("text")).toBe(false);
    });

    it("has the expected default timeout", () => {
      expect(nativeTimeoutMs()).toBe(30_000);
    });
  });

  describe("applyHostConfig", () => {
    it("applies custom keywords from host config", () => {
      applyHostConfig({
        otp_keywords: ["custom-kw", "auth-token"],
      });
      const kw = otpKeywords();
      expect(kw).toContain("custom-kw");
      expect(kw).toContain("auth-token");
      expect(kw).not.toContain("otp");
    });

    it("applies custom non_otp_types from host config", () => {
      applyHostConfig({
        non_otp_types: ["hidden", "tel"],
      });
      const types = nonOTPTypes();
      expect(types.has("hidden")).toBe(true);
      expect(types.has("tel")).toBe(true);
      expect(types.has("password")).toBe(false);
    });

    it("applies custom timeout from host config", () => {
      applyHostConfig({
        native_timeout_ms: 60_000,
      });
      expect(nativeTimeoutMs()).toBe(60_000);
    });

    it("applies all three config values at once", () => {
      applyHostConfig({
        otp_keywords: ["new-kw"],
        non_otp_types: ["date"],
        native_timeout_ms: 10_000,
      });
      expect(otpKeywords()).toContain("new-kw");
      expect(nonOTPTypes().has("date")).toBe(true);
      expect(nativeTimeoutMs()).toBe(10_000);
    });
  });

  describe("fallback to defaults", () => {
    it("keeps default keywords when host config has no otp_keywords", () => {
      applyHostConfig({
        native_timeout_ms: 10_000,
      });
      const kw = otpKeywords();
      expect(kw).toContain("otp");
      expect(kw).toContain("verification");
    });

    it("keeps default non_otp_types when host config has none", () => {
      applyHostConfig({
        otp_keywords: ["only-kw"],
      });
      expect(nonOTPTypes().has("password")).toBe(true);
    });

    it("keeps default timeout when host config has none", () => {
      applyHostConfig({ otp_keywords: ["abc"] });
      expect(nativeTimeoutMs()).toBe(30_000);
    });

    it("ignores null/undefined config", () => {
      applyHostConfig(null);
      applyHostConfig(undefined);
      expect(otpKeywords()).toContain("otp");
      expect(nonOTPTypes().has("password")).toBe(true);
      expect(nativeTimeoutMs()).toBe(30_000);
    });

    it("ignores empty arrays", () => {
      applyHostConfig({
        otp_keywords: [],
        non_otp_types: [],
      });
      expect(otpKeywords()).toContain("otp");
      expect(nonOTPTypes().has("password")).toBe(true);
    });

    it("ignores zero or negative timeout", () => {
      applyHostConfig({ native_timeout_ms: 0 });
      expect(nativeTimeoutMs()).toBe(30_000);
      applyHostConfig({ native_timeout_ms: -1 });
      expect(nativeTimeoutMs()).toBe(30_000);
    });
  });
});