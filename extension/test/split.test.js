import { describe, it, expect, vi, beforeEach } from "vitest";
import { detectOTPSplitGroups } from "../src/detector.js";
import { fillSplitOTPGroup } from "../src/split.js";

beforeEach(() => {
  document.body.innerHTML = "";
});

function setBody(html) {
  document.body.innerHTML = html;
}

describe("detectOTPSplitGroups", () => {
  it("detects a 6-box group with name pattern otp-N and OTP keyword", () => {
    setBody(`
      <div>
        <input name="otp-0" maxlength="1" />
        <input name="otp-1" maxlength="1" />
        <input name="otp-2" maxlength="1" />
        <input name="otp-3" maxlength="1" />
        <input name="otp-4" maxlength="1" />
        <input name="otp-5" maxlength="1" />
      </div>
    `);
    const groups = detectOTPSplitGroups();
    expect(groups).toHaveLength(1);
    expect(groups[0]).toHaveLength(6);
    expect(groups[0].every((el) => el.name.startsWith("otp-"))).toBe(true);
  });

  it("detects a 6-box group with size=1 and keyword in id", () => {
    setBody(`
      <div>
        <input id="pin0" size="1" />
        <input id="pin1" size="1" />
        <input id="pin2" size="1" />
        <input id="pin3" size="1" />
        <input id="pin4" size="1" />
        <input id="pin5" size="1" />
      </div>
    `);
    const groups = detectOTPSplitGroups();
    expect(groups).toHaveLength(1);
    expect(groups[0]).toHaveLength(6);
  });

  it("detects a 4-box group", () => {
    setBody(`
      <div>
        <input name="otp_0" maxlength="1" />
        <input name="otp_1" maxlength="1" />
        <input name="otp_2" maxlength="1" />
        <input name="otp_3" maxlength="1" />
      </div>
    `);
    const groups = detectOTPSplitGroups();
    expect(groups).toHaveLength(1);
    expect(groups[0]).toHaveLength(4);
  });

  it("detects an 8-box group", () => {
    setBody(`
      <div>
        <input name="token0" maxlength="1" /> <input name="token1" maxlength="1" />
        <input name="token2" maxlength="1" /> <input name="token3" maxlength="1" />
        <input name="token4" maxlength="1" /> <input name="token5" maxlength="1" />
        <input name="token6" maxlength="1" /> <input name="token7" maxlength="1" />
      </div>
    `);
    const groups = detectOTPSplitGroups();
    expect(groups).toHaveLength(1);
    expect(groups[0]).toHaveLength(8);
  });

  it("detects a group with autocomplete=one-time-code", () => {
    setBody(`
      <div>
        <input name="a0" maxlength="1" autocomplete="one-time-code" />
        <input name="a1" maxlength="1" />
        <input name="a2" maxlength="1" />
        <input name="a3" maxlength="1" />
        <input name="a4" maxlength="1" />
        <input name="a5" maxlength="1" />
      </div>
    `);
    const groups = detectOTPSplitGroups();
    expect(groups).toHaveLength(1);
    expect(groups[0]).toHaveLength(6);
  });

  it("does not detect groups smaller than 4", () => {
    setBody(`
      <div>
        <input name="otp-0" maxlength="1" />
        <input name="otp-1" maxlength="1" />
        <input name="otp-2" maxlength="1" />
      </div>
    `);
    expect(detectOTPSplitGroups()).toHaveLength(0);
  });

  it("does not detect groups larger than 8", () => {
    setBody(`
      <div>
        <input name="otp-0" maxlength="1" /> <input name="otp-1" maxlength="1" />
        <input name="otp-2" maxlength="1" /> <input name="otp-3" maxlength="1" />
        <input name="otp-4" maxlength="1" /> <input name="otp-5" maxlength="1" />
        <input name="otp-6" maxlength="1" /> <input name="otp-7" maxlength="1" />
        <input name="otp-8" maxlength="1" />
      </div>
    `);
    expect(detectOTPSplitGroups()).toHaveLength(0);
  });

  it("does not detect inputs without OTP context", () => {
    setBody(`
      <div>
        <input name="qty-0" maxlength="1" />
        <input name="qty-1" maxlength="1" />
        <input name="qty-2" maxlength="1" />
        <input name="qty-3" maxlength="1" />
      </div>
    `);
    expect(detectOTPSplitGroups()).toHaveLength(0);
  });

  it("omits non-OTP type inputs from the group", () => {
    setBody(`
      <div>
        <input name="otp-0" maxlength="1" />
        <input name="otp-1" maxlength="1" type="password" />
        <input name="otp-2" maxlength="1" />
        <input name="otp-3" maxlength="1" />
        <input name="otp-4" maxlength="1" />
        <input name="otp-5" maxlength="1" />
      </div>
    `);
    const groups = detectOTPSplitGroups();
    expect(groups).toHaveLength(1);
    // The password input is excluded; the remaining 5 form a valid group.
    expect(groups[0]).toHaveLength(5);
  });

  it("keeps separate parent containers as separate groups", () => {
    setBody(`
      <div id="a">
        <input name="otp-0" maxlength="1" />
        <input name="otp-1" maxlength="1" />
        <input name="otp-2" maxlength="1" />
        <input name="otp-3" maxlength="1" />
        <input name="otp-4" maxlength="1" />
        <input name="otp-5" maxlength="1" />
      </div>
      <div id="b">
        <input name="otp-0" maxlength="1" />
        <input name="otp-1" maxlength="1" />
        <input name="otp-2" maxlength="1" />
        <input name="otp-3" maxlength="1" />
        <input name="otp-4" maxlength="1" />
        <input name="otp-5" maxlength="1" />
      </div>
    `);
    const groups = detectOTPSplitGroups();
    expect(groups).toHaveLength(2);
    expect(groups[0]).toHaveLength(6);
    expect(groups[1]).toHaveLength(6);
  });

  it("detects identical-name pattern (no digit suffix)", () => {
    setBody(`
      <div>
        <input name="otp" maxlength="1" autocomplete="one-time-code" />
        <input name="otp" maxlength="1" />
        <input name="otp" maxlength="1" />
        <input name="otp" maxlength="1" />
      </div>
    `);
    const groups = detectOTPSplitGroups();
    expect(groups).toHaveLength(1);
    expect(groups[0]).toHaveLength(4);
  });
});

describe("fillSplitOTPGroup", () => {
  let boxes;

  beforeEach(() => {
    setBody(`
      <form id="login">
        <input name="otp-0" maxlength="1" />
        <input name="otp-1" maxlength="1" />
        <input name="otp-2" maxlength="1" />
        <input name="otp-3" maxlength="1" />
        <input name="otp-4" maxlength="1" />
        <input name="otp-5" maxlength="1" />
      </form>
    `);
    boxes = Array.from(document.querySelectorAll("input"));
  });

  it("fills a 6-box form left-to-right", () => {
    fillSplitOTPGroup(boxes, "123456");

    expect(boxes[0].value).toBe("1");
    expect(boxes[1].value).toBe("2");
    expect(boxes[2].value).toBe("3");
    expect(boxes[3].value).toBe("4");
    expect(boxes[4].value).toBe("5");
    expect(boxes[5].value).toBe("6");
  });

  it("dispatches input and change events per box", () => {
    const events = [];
    for (const box of boxes) {
      box.addEventListener("input", () => events.push({ type: "input", name: box.name }));
      box.addEventListener("change", () => events.push({ type: "change", name: box.name }));
    }

    fillSplitOTPGroup(boxes, "123456");

    expect(events).toHaveLength(12);
    for (let i = 0; i < 6; i++) {
      expect(events[i * 2]).toEqual({ type: "input", name: "otp-" + i });
      expect(events[i * 2 + 1]).toEqual({ type: "change", name: "otp-" + i });
    }
  });

  it("dispatches events with bubbles: true", () => {
    const bubbled = [];
    for (const box of boxes) {
      const orig = box.dispatchEvent.bind(box);
      vi.spyOn(box, "dispatchEvent").mockImplementation((e) => {
        bubbled.push({ type: e.type, bubbles: e.bubbles });
        return orig(e);
      });
    }

    fillSplitOTPGroup(boxes, "123456");

    expect(bubbled).toHaveLength(12);
    bubbled.forEach((ev) => expect(ev.bubbles).toBe(true));
  });

  it("never calls form.submit", () => {
    const form = document.getElementById("login");
    const submitSpy = vi.spyOn(form, "submit");

    fillSplitOTPGroup(boxes, "123456");

    expect(submitSpy).not.toHaveBeenCalled();
  });

  it("returns false and fills nothing when code is longer than the group", () => {
    const result = fillSplitOTPGroup(boxes, "12345678");

    expect(result).toBe(false);
    expect(boxes.every((b) => b.value === "")).toBe(true);
  });

  it("returns false and fills nothing when code is shorter than the group", () => {
    const result = fillSplitOTPGroup(boxes, "12");

    expect(result).toBe(false);
    expect(boxes.every((b) => b.value === "")).toBe(true);
  });

  it("moves focus to the next box after filling each digit", () => {
    fillSplitOTPGroup(boxes, "123456");

    // After filling, the last-focused element should be the last box.
    expect(document.activeElement).toBe(boxes[5]);
  });

  it("returns true after a successful exact-length fill", () => {
    const result = fillSplitOTPGroup(boxes, "123456");

    expect(result).toBe(true);
    expect(boxes[0].value).toBe("1");
    expect(boxes[5].value).toBe("6");
  });

  it("returns false when called with a sliced (shortened) box array", () => {
    boxes[0].value = "1";
    boxes[1].value = "2";

    // The production caller passes the full group and the full code,
    // never a sliced array.  This test asserts the new fail-closed
    // contract: mismatched lengths abort.
    const result = fillSplitOTPGroup(boxes.slice(2), "123456");

    expect(result).toBe(false);
    // No boxes beyond the already-filled ones were touched.
    expect(boxes[2].value).toBe("");
    expect(boxes[3].value).toBe("");
    expect(boxes[4].value).toBe("");
    expect(boxes[5].value).toBe("");
  });
});
