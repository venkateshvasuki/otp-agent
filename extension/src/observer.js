/**
 * Watch the document for late-rendered input fields via MutationObserver.
 * Debounces `onFound()` so rapid DOM mutations issue only a single scan.
 *
 * Returns a stop function that disconnects the observer.
 *
 * @param {() => void} onFound
 * @param {number} [debounceMs]
 * @returns {() => void}
 */
export function observeOTPFields(onFound, debounceMs = 300) {
  let timer = null;

  const observer = new MutationObserver((mutations) => {
    for (const m of mutations) {
      for (const node of m.addedNodes) {
        if (node.nodeType !== Node.ELEMENT_NODE) continue;
        if (containsInput(node)) {
          if (timer !== null) clearTimeout(timer);
          timer = setTimeout(() => {
            timer = null;
            onFound();
          }, debounceMs);
          return;
        }
      }
    }
  });

  observer.observe(document.body, { childList: true, subtree: true });

  return () => {
    if (timer !== null) clearTimeout(timer);
    observer.disconnect();
  };
}

function containsInput(el) {
  if (el.tagName === "INPUT" && el.type !== "hidden") return true;
  if (!el.querySelectorAll) return false;
  return el.querySelectorAll("input:not([type='hidden'])").length > 0;
}
