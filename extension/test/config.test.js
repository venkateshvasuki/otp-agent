import { describe, it, expect, beforeEach } from "vitest";
import {
  applyHostConfig,
  nonOTPTypes,
  nativeTimeoutMs,
  waitSeconds,
  requestCooldownMs,
  _resetConfig,
} from "../src/config.js";

describe("config", () => {
  beforeEach(() => {
    _resetConfig();
  });

  describe("built-in defaults", () => {
    it("has the expected default non-OTP types", () => {
      const types = nonOTPTypes();
      expect(types.has("password")).toBe(true);
      expect(types.has("submit")).toBe(true);
      expect(types.has("text")).toBe(false);
    });

    it("has the expected default timeout", () => {
      expect(nativeTimeoutMs()).toBe(30_000);
    });

    it("has the expected default wait", () => {
      expect(waitSeconds()).toBe(15);
    });

    it("has the expected default cooldown", () => {
      expect(requestCooldownMs()).toBe(5_000);
    });
  });

  describe("applyHostConfig", () => {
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

    it("applies custom wait from host config", () => {
      applyHostConfig({
        wait_seconds: 20,
      });
      expect(waitSeconds()).toBe(20);
    });

    it("applies custom cooldown from host config", () => {
      applyHostConfig({
        request_cooldown_ms: 10_000,
      });
      expect(requestCooldownMs()).toBe(10_000);
    });

    it("applies all config values at once", () => {
      applyHostConfig({
        non_otp_types: ["date"],
        native_timeout_ms: 10_000,
        wait_seconds: 25,
        request_cooldown_ms: 8_000,
      });
      expect(nonOTPTypes().has("date")).toBe(true);
      expect(nativeTimeoutMs()).toBe(10_000);
      expect(waitSeconds()).toBe(25);
      expect(requestCooldownMs()).toBe(8_000);
    });
  });

  describe("fallback to defaults", () => {
    it("keeps default non_otp_types when host config has none", () => {
      applyHostConfig({
        native_timeout_ms: 10_000,
      });
      expect(nonOTPTypes().has("password")).toBe(true);
    });

    it("keeps default timeout when host config has none", () => {
      applyHostConfig({ non_otp_types: ["date"] });
      expect(nativeTimeoutMs()).toBe(30_000);
    });

    it("ignores null/undefined config", () => {
      applyHostConfig(null);
      applyHostConfig(undefined);
      expect(nonOTPTypes().has("password")).toBe(true);
      expect(nativeTimeoutMs()).toBe(30_000);
    });

    it("ignores empty arrays", () => {
      applyHostConfig({
        non_otp_types: [],
      });
      expect(nonOTPTypes().has("password")).toBe(true);
    });

    it("ignores zero or negative timeout", () => {
      applyHostConfig({ native_timeout_ms: 0 });
      expect(nativeTimeoutMs()).toBe(30_000);
      applyHostConfig({ native_timeout_ms: -1 });
      expect(nativeTimeoutMs()).toBe(30_000);
    });

    it("ignores zero or negative wait", () => {
      applyHostConfig({ wait_seconds: 0 });
      expect(waitSeconds()).toBe(15);
      applyHostConfig({ wait_seconds: -1 });
      expect(waitSeconds()).toBe(15);
    });

    it("ignores zero or negative cooldown", () => {
      applyHostConfig({ request_cooldown_ms: 0 });
      expect(requestCooldownMs()).toBe(5_000);
      applyHostConfig({ request_cooldown_ms: -1 });
      expect(requestCooldownMs()).toBe(5_000);
    });
  });
});
