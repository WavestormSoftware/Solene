// Finds the article on a page and returns it as a JSON string, or null.
//
// The idea: measure how much running text (not links, not menus) hangs below
// every element, then walk down from the body into whichever child still holds
// nearly all of it. Where the text spreads out over siblings, that is the
// article. Nothing on the page is changed.
(() => {
  "use strict";
  const MAX_NODES = 80000;
  const words = (list) => new Set(list.split(" "));
  const DROPPED = words("SCRIPT STYLE NOSCRIPT TEMPLATE LINK META HEAD TITLE BUTTON INPUT SELECT TEXTAREA IFRAME OBJECT EMBED CANVAS SVG svg AUDIO VIDEO MAP PROGRESS METER DATALIST PORTAL");
  const SUSPECT = words("NAV ASIDE FOOTER FORM DIALOG MENU");
  const SUSPECT_ROLES = words("navigation complementary banner contentinfo dialog alertdialog search menu menubar toolbar tablist");
  const SUSPECT_NAMES = /(^|[\s_-])(ads?|advert\w*|banner|breadcrumbs?|byline|comments?|cookies?|consent|disqus|footer|footnav|gdpr|hatnote|infobox|masthead|menu|modal|nav|navbar|navbox|navigation|newsletter|noprint|outbrain|overlay|pagination|pager|popup|promo\w*|recirc\w*|recommend\w*|related|share|sharing|sidebar|signup|skip|social|sponsor\w*|subscribe|subscription|taboola|tags|toc|toolbar|widget|editsection)([\s_-]|$)/i;
  const CONTAINERS = words("BODY DIV SECTION ARTICLE MAIN CENTER FORM TABLE TBODY TR TD SPAN HEADER");
  const INLINE = words("A ABBR B BDI BDO BIG CITE CODE DATA DEL DFN EM FONT I IMG INS KBD LABEL MARK MATH math NOBR PICTURE Q RUBY RB RP RT S SAMP SMALL SPAN STRIKE STRONG SUB SUP TIME TT U VAR WBR BR");
  const RENAMED = { B: "strong", STRONG: "strong", I: "em", EM: "em", CITE: "cite", CODE: "code", TT: "code", SAMP: "samp", KBD: "kbd", VAR: "var", SUB: "sub", SUP: "sup", MARK: "mark", DEL: "del", S: "del", STRIKE: "del", INS: "ins", Q: "q", ABBR: "abbr", DFN: "dfn", RUBY: "ruby", RT: "rt", RP: "rp" };

  const attribute = (element, name) => element.getAttribute(name) || "";
  const squeeze = (text) => text.replace(/\s+/g, " ").trim();
  // Chinese and Japanese say as much in fewer characters.
  const weigh = (text) => text.length + 1.5 * (text.match(/[\u3040-\u30ff\u3400-\u9fff]/g) || []).length;
  const escapeText = (text) => text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  const escapeValue = (text) => escapeText(text).replace(/"/g, "&quot;");
  const all = (name, root = document) => Array.from(root.getElementsByTagName(name));
  const metas = all("meta");
  const meta = (...names) => {
    for (const name of names) {
      for (const element of metas) {
        const key = attribute(element, "property") || attribute(element, "name") || attribute(element, "itemprop");
        const value = squeeze(attribute(element, "content"));
        if (value && key.toLowerCase() === name) return value;
      }
    }
    return "";
  };
  const absolute = (address, schemes) => {
    try {
      const url = new URL(address.trim(), document.baseURI);
      return schemes.includes(url.protocol) ? url.href : "";
    } catch {
      return "";
    }
  };

  const isHidden = (element) => {
    if (element.getAttribute("hidden") !== null) return true;
    if (attribute(element, "aria-hidden") === "true" && !all("img", element).length) return true;
    return /display\s*:\s*none|visibility\s*:\s*hidden/i.test(attribute(element, "style"));
  };
  const looksSuspect = (element) =>
    SUSPECT.has(element.tagName) ||
    SUSPECT_ROLES.has(attribute(element, "role").toLowerCase()) ||
    SUSPECT_NAMES.test(attribute(element, "class") + " " + attribute(element, "id"));

  // Running text below each element, in characters.
  const mass = new Map();
  let visited = 0;
  const measure = (element) => {
    let total = 0;
    let run = 0;
    let linked = 0;
    const isItem = /^(LI|DD|DT|TD|TH|FIGCAPTION)$/.test(element.tagName);
    const endRun = () => {
      const own = run - linked;
      if (own >= 40 || (own >= 15 && element.tagName === "P")) total += isItem ? own * 0.4 : own;
      run = linked = 0;
    };
    const inline = (node, inLink) => {
      if (++visited > MAX_NODES) throw new Error("too large");
      if (node.nodeType === 3) {
        const length = weigh(squeeze(node.nodeValue));
        run += length;
        if (inLink) linked += length;
      } else if (node.nodeType === 1 && !DROPPED.has(node.tagName) && !isHidden(node)) {
        if (INLINE.has(node.tagName)) {
          for (const child of node.childNodes) inline(child, inLink || node.tagName === "A");
        } else {
          endRun();
          total += measure(node);
        }
      }
    };
    for (const child of element.childNodes) inline(child, false);
    endRun();
    mass.set(element, total);
    return total;
  };

  const everything = () => {
    const found = [];
    const visit = (value, depth) => {
      if (!value || typeof value !== "object" || depth > 6 || found.length > 200) return;
      if (!Array.isArray(value)) found.push(value);
      for (const child of Object.values(value)) visit(child, depth + 1);
    };
    for (const script of all("script")) {
      if (attribute(script, "type").toLowerCase() !== "application/ld+json") continue;
      try {
        visit(JSON.parse(script.textContent), 0);
      } catch {
        // Broken structured data is common and optional.
      }
    }
    return found;
  };
  const structured = everything().find((item) => /Article|BlogPosting|Report$/.test([item["@type"]].flat().join(" "))) || {};
  const named = (value) =>
    [value].flat().map((item) => (typeof item === "string" ? item : item && typeof item.name === "string" ? item.name : "")).filter((name) => name && !/^https?:/.test(name)).join(", ");

  const siteName = squeeze(meta("og:site_name", "application-name") || named(structured.publisher));
  const findTitle = () => {
    const headings = all("h1").map((h) => squeeze(h.textContent)).filter(Boolean);
    const full = squeeze(document.title || "");
    const shared = meta("og:title", "twitter:title");
    const heading = headings.find((h) => h.length > 3 && (full.includes(h) || shared.includes(h)));
    if (heading) return heading;
    let title = shared || (typeof structured.headline === "string" ? squeeze(structured.headline) : "") || full;
    const parts = title.split(/\s+[|–—·»:-]\s+/);
    if (parts.length > 1) {
      const last = parts[parts.length - 1];
      const isSite = siteName && last.toLowerCase() === siteName.toLowerCase();
      const rest = title.slice(0, title.length - last.length).replace(/\s*[|–—·»:-]\s*$/, "");
      if (isSite || ((!shared || shared === full) && rest.split(" ").length >= 3 && last.split(" ").length <= 4)) title = rest;
    }
    return title || headings[0] || "";
  };
  const findByline = () => {
    let text = named(structured.author) || meta("author", "article:author", "dc.creator", "parsely-author", "sailthru.author");
    if (!text || /^https?:/.test(text)) {
      text = "";
      for (const element of [...all("a"), ...all("span"), ...all("p"), ...all("div"), ...all("address")]) {
        const isAuthor = /(^|\s)author(\s|$)/.test(attribute(element, "rel") + " " + attribute(element, "itemprop")) || /(^|[\s_-])(byline|author-name|author)([\s_-]|$)/i.test(attribute(element, "class"));
        const candidate = isAuthor ? squeeze(element.textContent) : "";
        if (candidate.length > 2 && candidate.length < 100) {
          text = candidate;
          break;
        }
      }
    }
    // `28 November 2024 · A. Writer` and the other way round.
    const people = text.split(/\s+[·•|]\s+/).filter((part) => !/\b(19|20)\d\d\b|\bmin(utes)?\b/.test(part));
    return squeeze(people.join(", ")).replace(/^(written\s+)?by[:\s]+/i, "").slice(0, 200);
  };
  const findDate = () => {
    const time = all("time").map((t) => attribute(t, "datetime")).find((value) => /^\d{4}-\d\d/.test(value));
    const own = typeof structured.datePublished === "string" ? structured.datePublished : "";
    return own || meta("article:published_time", "datepublished", "date", "dc.date", "pubdate") || time || "";
  };

  const findRoot = () => {
    const body = document.body;
    const total = measure(body);
    const isNoise = (element) => looksSuspect(element) && (mass.get(element) || 0) < total * 0.4;
    const useful = (element) => {
      let sum = mass.get(element) || 0;
      const subtract = (node) => {
        for (const child of node.childNodes) {
          if (child.nodeType !== 1 || !mass.get(child)) continue;
          if (isNoise(child)) sum -= mass.get(child);
          else subtract(child);
        }
      };
      subtract(element);
      return sum;
    };
    let root = body;
    let best = useful(body);
    if (best < 250) return null;
    const marked = [...all("article"), ...all("main"), ...all("div"), ...all("section")].filter(
      (e) => /^(ARTICLE|MAIN)$/.test(e.tagName) || attribute(e, "role") === "main" || attribute(e, "itemprop") === "articleBody",
    );
    for (const element of marked) {
      if (!mass.get(element) || isNoise(element)) continue;
      const value = useful(element);
      if (value >= best * 0.6 && root.contains(element)) [root, best] = [element, value];
    }
    for (;;) {
      let next = null;
      for (const child of root.childNodes) {
        const fits = child.nodeType === 1 && (CONTAINERS.has(child.tagName) || child.tagName.includes("-"));
        if (fits && (mass.get(child) || 0) >= best * 0.8 && useful(child) >= best * 0.8) next = child;
      }
      if (!next) return { root, isNoise };
      root = next;
      best = useful(root);
    }
  };

  const imageAddress = (image) => {
    const picture = image.parentNode && image.parentNode.tagName === "PICTURE" ? all("source", image.parentNode) : [];
    const sets = [image, ...picture].flatMap((e) => [attribute(e, "srcset"), attribute(e, "data-srcset")]);
    let widest = "";
    let width = 0;
    for (const set of sets) {
      for (const [, address, size] of set.matchAll(/(\S*[^\s,])(?:\s+([\d.]+)[wx])?\s*(?:,|$)/g)) {
        const value = parseFloat(size) || 1;
        if (value > width && value <= 2400) [widest, width] = [address, value];
      }
    }
    const lazy = ["data-src", "data-original", "data-lazy-src", "data-lazy"].map((name) => attribute(image, name)).find(Boolean);
    const plain = attribute(image, "src");
    const isPlaceholder = /^data:/.test(plain) && plain.length < 1000;
    return absolute(widest || lazy || (isPlaceholder ? "" : plain) || " ", ["http:", "https:"]) || (/^data:image\/(png|jpeg|gif|webp|avif);/.test(plain) && !isPlaceholder ? plain : "");
  };

  const write = (root, isNoise, title) => {
    const plainTitle = title.toLowerCase();
    const image = (element) => {
      const size = (name) => parseInt(attribute(element, name), 10) || 0;
      if ((size("width") && size("width") < 40) || (size("height") && size("height") < 40)) return "";
      const address = imageAddress(element);
      return address ? `<img src="${escapeValue(address)}" alt="${escapeValue(squeeze(attribute(element, "alt")))}">` : "";
    };
    const ignored = (element) => DROPPED.has(element.tagName) || isHidden(element) || isNoise(element);
    const inline = (node) => {
      if (node.nodeType === 3) return escapeText(node.nodeValue.replace(/\s+/g, " "));
      if (node.nodeType !== 1 || ignored(node)) return "";
      const tag = node.tagName;
      if (tag === "BR") return "<br>";
      if (tag === "IMG") return image(node);
      if (tag.toUpperCase() === "MATH") return `<code>${escapeText(attribute(node, "alttext") || squeeze(node.textContent))}</code>`;
      const inner = Array.from(node.childNodes, inline).join("");
      if (!inner.trim()) return inner;
      if (tag === "A") {
        const target = attribute(node, "href");
        const address = target && !target.startsWith("#") ? absolute(target, ["http:", "https:", "mailto:"]) : "";
        return address ? `<a href="${escapeValue(address)}">${inner}</a>` : inner;
      }
      const name = RENAMED[tag];
      return name ? `<${name}>${inner}</${name}>` : inner;
    };
    const paragraph = (html) => {
      const inner = html.replace(/^(\s|<br>)+|(\s|<br>)+$/g, "");
      if (!inner) return "";
      if (/^(<a [^>]*>)?<img [^>]*>(<\/a>)?$/.test(inner)) return `<figure>${inner}</figure>`;
      return `<p>${inner}</p>`;
    };
    const isInline = (node) => node.nodeType === 3 || (node.nodeType === 1 && INLINE.has(node.tagName) && !Array.from(node.childNodes).some((child) => child.nodeType === 1 && !isInline(child)));
    const linkShare = (element) => {
      const length = squeeze(element.textContent).length || 1;
      return all("a", element).reduce((sum, a) => sum + squeeze(a.textContent).length, 0) / length;
    };
    // Wrappers without a meaning of their own may span several paragraphs.
    const flatten = (element) => Array.from(element.childNodes).flatMap((child) => (/^(FONT|SPAN|BIG|SMALL|LABEL)$/.test(child.tagName) && !ignored(child) ? flatten(child) : [child]));
    const children = (element) => {
      let out = "";
      let run = "";
      for (const child of flatten(element)) {
        if (isInline(child)) {
          run += inline(child);
          if (/(<br>\s*){2,}$/.test(run)) {
            out += paragraph(run);
            run = "";
          }
        } else if (child.nodeType === 1) {
          out += paragraph(run);
          run = "";
          out += block(child);
        }
      }
      return out + paragraph(run);
    };
    // Items and cells hold text directly when they have nothing but text.
    const content = (element) => (Array.from(element.childNodes).every((n) => n.nodeType === 8 || isInline(n)) ? Array.from(element.childNodes, inline).join("").trim() : children(element));
    const elements = (element) => Array.from(element.childNodes).filter((child) => child.nodeType === 1 && !ignored(child));
    const block = (element) => {
      if (ignored(element)) return "";
      const tag = element.tagName;
      if (/^H[1-6]$/.test(tag)) {
        const text = squeeze(element.textContent);
        const level = tag === "H1" ? 2 : tag[1];
        const isTitle = text.toLowerCase() === plainTitle;
        return text && !isTitle ? `<h${level}>${Array.from(element.childNodes, inline).join("").replace(/<img [^>]*>/g, "").trim()}</h${level}>` : "";
      }
      if (tag === "PRE") return `<pre><code>${escapeText(element.textContent)}</code></pre>`;
      if (tag === "HR") return "<hr>";
      if (tag === "UL" || tag === "OL") {
        const items = elements(element);
        if (items.length > 2 && linkShare(element) > 0.9) return "";
        const inner = items.map((item) => content(item)).filter(Boolean).map((html) => `<li>${html}</li>`).join("");
        const start = parseInt(attribute(element, "start"), 10);
        const name = tag.toLowerCase();
        return inner && `<${name}${tag === "OL" && start > 1 ? ` start="${start}"` : ""}>${inner}</${name}>`;
      }
      if (tag === "DL") {
        const inner = elements(element).flatMap((e) => (e.tagName === "DIV" ? elements(e) : [e])).filter((e) => /^D[TD]$/.test(e.tagName)).map((e) => `<${e.tagName.toLowerCase()}>${content(e)}</${e.tagName.toLowerCase()}>`).join("");
        return inner && `<dl>${inner}</dl>`;
      }
      if (tag === "BLOCKQUOTE" || tag === "FIGURE") {
        const inner = children(element).replace(/<\/?figure>/g, "");
        return inner && `<${tag.toLowerCase()}>${inner}</${tag.toLowerCase()}>`;
      }
      if (tag === "FIGCAPTION") {
        const inner = content(element);
        return inner && `<figcaption>${inner}</figcaption>`;
      }
      if (tag === "TABLE") {
        const rows = all("tr", element);
        const cells = rows.map((row) => elements(row).filter((cell) => /^T[DH]$/.test(cell.tagName)));
        const isLayout = attribute(element, "role") === "presentation" || all("table", element).length > 0 || cells.every((row) => row.length < 2) || rows.length < 2;
        if (isLayout) return cells.flat().filter((cell) => cell.parentNode && closestTable(cell) === element).map(children).join("");
        const span = (cell, name) => (parseInt(attribute(cell, name), 10) > 1 ? ` ${name}="${parseInt(attribute(cell, name), 10)}"` : "");
        return `<table>${cells.filter((row) => row.length).map((row) => `<tr>${row.map((cell) => `<${cell.tagName.toLowerCase()}${span(cell, "colspan")}${span(cell, "rowspan")}>${content(cell)}</${cell.tagName.toLowerCase()}>`).join("")}</tr>`).join("")}</table>`;
      }
      // Teasers for other pages: short and mostly links.
      const length = squeeze(element.textContent).length;
      if (tag !== "P" && length > 0 && length < 400 && all("a", element).length > 1 && linkShare(element) > 0.7) return "";
      return children(element);
    };
    const closestTable = (cell) => {
      let node = cell.parentNode;
      while (node && node.tagName !== "TABLE") node = node.parentNode;
      return node;
    };
    // A picture or an introduction often stands just above the text itself.
    let opening = "";
    let node = root;
    for (let level = 0; level < 4 && !/^(BODY|ARTICLE|MAIN)$/.test(node.tagName); level++) {
      const siblings = Array.from(node.parentNode.childNodes);
      const above = siblings.slice(0, siblings.indexOf(node)).filter((e) => /^(FIGURE|PICTURE|IMG)$/.test(e.tagName) || (e.tagName === "P" && squeeze(e.textContent).length > 60));
      opening = above.map((e) => (isInline(e) ? paragraph(inline(e)) : block(e))).join("") + opening;
      node = node.parentNode;
    }
    return opening + children(root);
  };

  try {
    const found = document.body && findRoot();
    if (!found) return null;
    const title = findTitle();
    const content = write(found.root, found.isNoise, title);
    const text = content.replace(/<[^>]*>/g, " ");
    const wide = (text.match(/[\u3040-\u30ff\u3400-\u9fff]/g) || []).length;
    const wordCount = (text.replace(/[\u3040-\u30ff\u3400-\u9fff]/g, " ").match(/[^\s]*[\p{L}\p{N}][^\s]*/gu) || []).length + Math.round(wide / 2);
    if (wordCount < 60) return null;
    const language = attribute(document.documentElement, "lang") || meta("og:locale").replace("_", "-");
    let direction = "";
    for (let node = found.root; node && node.getAttribute && !direction; node = node.parentNode) direction = attribute(node, "dir").toLowerCase();
    if (direction !== "rtl" && direction !== "ltr") direction = /^(ar|he|fa|ur|ps|sd|ug|yi|dv)\b/i.test(language) ? "rtl" : "ltr";
    return JSON.stringify({
      title,
      byline: findByline(),
      siteName,
      language,
      direction,
      published: findDate(),
      excerpt: meta("og:description", "description", "twitter:description"),
      url: document.baseURI,
      content,
      wordCount,
    });
  } catch {
    return null;
  }
})()
