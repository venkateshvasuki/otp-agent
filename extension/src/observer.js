/**
 * Watch the document for late-rendered input fields via MutationObserver.
 * Calls `onFound()` synchronously when an added node is or contains a
 * non-hidden `<input>` element. The callback runs the real OTP detector.
 *
 * Returns a stop function that disconnects the observer.
 *
 * @param {() => void} onFound
 * @returns {() => void}
 */
export function observeOTPFields(onFound) {
  const observer = new MutationObserver((mutations) => {
    for (const m of mutations) {
      for (const node of m.addedNodes) {
        if (node.nodeType !== Node.ELEMENT_NODE) continue;
        if (containsInput(node)) {
          onFound();
          return;
        }
      }
    }
  });

  observer.observe(document.body, { childList: true, subtree: true });

  return () => observer.disconnect();
}

function containsInput(el) {
  if (el.tagName === "INPUT" && el.type !== "hidden") return true;
  if (!el.querySelectorAll) return false;
  return el.querySelectorAll("input:not([type='hidden'])").length > 0;
}
