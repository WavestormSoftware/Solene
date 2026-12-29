// Whether reader view is worth offering. Looks at a bounded number of
// paragraphs, so it can run on every page. Returns true or false.
(() => {
  "use strict";
  try {
    let score = 0;
    for (const name of ["p", "pre"]) {
      const elements = document.getElementsByTagName(name);
      for (let index = 0; index < Math.min(elements.length, 300); index++) {
        const element = elements[index];
        const parent = element.parentNode;
        const place = parent ? `${parent.tagName} ${parent.getAttribute("class") || ""} ${parent.getAttribute("id") || ""}` : "";
        if (/^(LI|ASIDE|FOOTER|NAV|FORM) |comment|sidebar|footer|cookie|promo/i.test(place)) continue;
        let length = element.textContent.trim().length;
        for (const link of element.getElementsByTagName("a")) length -= link.textContent.length;
        // Chinese and Japanese say as much in fewer characters.
        if (/[\u3040-\u30ff\u3400-\u9fff]/.test(element.textContent)) length *= 2.5;
        if (length > 120) score += Math.sqrt(length - 100);
        if (score > 25) return true;
      }
    }
  } catch {
    // An unusual page is simply not offered.
  }
  return false;
})()
