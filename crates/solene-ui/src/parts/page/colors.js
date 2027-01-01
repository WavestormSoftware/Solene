// What colors does this page show? Runs beside the page, which can't see it.
// Answers [stage, plain, theme, top, page, [[color, weight], ..]] with colors as
// 0xrrggbb, and null for what it can't tell. Stage 1 still loads and 2 is done.
// Plain means that the page paints no ground of its own, or not yet.
(() => {
  const root = document.documentElement;
  if (!root || !document.body) return null;
  // Before the first picture the styles are missing, and everything looks white.
  const done = document.readyState === "complete";
  if (!done && performance.getEntriesByType("paint").length === 0) return null;

  // Many pages are white and empty until their scripts run.
  const empty = [0.1, 0.3, 0.5, 0.7, 0.9].every((down) =>
    [0.1, 0.35, 0.65, 0.9].every((along) => {
      const at = document.elementFromPoint(innerWidth * along, innerHeight * down);
      return !at || at === root || at === document.body;
    }),
  );
  if (empty && !document.body.innerText.trim()) return null;

  let pen;
  // [0xrrggbb, opacity] of any CSS color.
  const read = (text) => {
    if (!text || text === "transparent") return null;
    const plain = /^rgba?\((\d+), (\d+), (\d+)(?:, ([\d.]+))?\)$/.exec(text);
    if (plain) {
      const [r, g, b] = plain.slice(1, 4).map(Number);
      return [(r << 16) | (g << 8) | b, plain[4] === undefined ? 1 : Number(plain[4])];
    }
    if (!CSS.supports("color", text)) return null;
    if (pen === undefined) {
      const canvas = document.createElement("canvas");
      canvas.width = canvas.height = 1;
      pen = canvas.getContext("2d", { willReadFrequently: true });
    }
    if (!pen) return null;
    pen.clearRect(0, 0, 1, 1);
    pen.fillStyle = text;
    pen.fillRect(0, 0, 1, 1);
    const [r, g, b, a] = pen.getImageData(0, 0, 1, 1).data;
    return [(r << 16) | (g << 8) | b, a / 255];
  };
  const over = ([color, alpha], under) => {
    const part = (shift) =>
      Math.round(((color >> shift) & 255) * alpha + ((under >> shift) & 255) * (1 - alpha)) << shift;
    return part(16) | part(8) | part(0);
  };

  // What an element paints behind its text. A picture could be any color.
  const paint = (style) => {
    const image = style.backgroundImage;
    if (image && image !== "none") {
      const first = /gradient\(.*?((?:rgba?|oklch|oklab|lab|lch|color)\([^()]*\))/.exec(image);
      return first ? read(first[1]) : "picture";
    }
    return read(style.backgroundColor);
  };

  const rootStyle = getComputedStyle(root);
  const named = document.querySelector('meta[name="color-scheme" i]')?.content ?? "";
  const scheme = /light|dark/.test(rootStyle.colorScheme) ? rootStyle.colorScheme : named;
  const dark =
    /dark/.test(scheme) &&
    (!/light/.test(scheme) || matchMedia("(prefers-color-scheme: dark)").matches);
  let page = dark ? 0x121212 : 0xffffff;
  let plain = !dark;
  for (const style of [rootStyle, getComputedStyle(document.body)]) {
    const own = paint(style);
    if (own && own !== "picture" && own[1] > 0) {
      page = over(own, page);
      plain = false;
    }
  }

  // The color behind a point, through everything that is see-through.
  const behind = (x, y) => {
    const layers = [];
    for (let at = document.elementFromPoint(x, y); at; at = at.parentElement) {
      // A video or picture says nothing of the site's own colors.
      if (/^(img|video|canvas|iframe|picture)$/i.test(at.localName)) return null;
      const style = getComputedStyle(at);
      const own = paint(style);
      if (own === "picture") return null;
      if (!own || own[1] === 0) continue;
      layers.push([own[0], own[1] * Number(style.opacity)]);
      if (layers.at(-1)[1] > 0.97) break;
    }
    if (layers.length > 0) plain = false;
    return layers.reduceRight((under, layer) => over(layer, under), page);
  };
  const votes = new Map();
  for (const part of [0.04, 0.25, 0.5, 0.75, 0.96]) {
    const color = behind(innerWidth * part, 3);
    if (color !== null) votes.set(color, (votes.get(color) ?? 0) + 1);
  }
  const winner = [...votes].sort((a, b) => b[1] - a[1])[0];
  const top = winner && winner[1] >= 2 ? winner[0] : null;

  let theme = null;
  for (const meta of document.querySelectorAll('meta[name="theme-color" i]')) {
    if (meta.media && !matchMedia(meta.media).matches) continue;
    // The style spells out names and short codes, and refuses what is no color.
    const probe = document.createElement("i").style;
    probe.color = meta.content;
    const color = read(probe.color);
    if (color) {
      theme = over(color, page);
      break;
    }
  }

  // Buttons and links in view, for the accent.
  const marks = new Map();
  const mark = (color, weight) => {
    if (color && color[1] > 0.6) marks.set(color[0], (marks.get(color[0]) ?? 0) + weight);
  };
  const controls = document.querySelectorAll(
    'button, [role="button"], input[type="submit"], [aria-current], [aria-selected="true"], a[href]',
  );
  let looked = 0;
  for (const control of controls) {
    if (looked >= 120) break;
    const box = control.getBoundingClientRect();
    if (box.width < 4 || box.height < 4 || box.bottom < 0 || box.top > innerHeight) continue;
    looked++;
    const style = getComputedStyle(control);
    const filled = paint(style);
    if (filled && filled !== "picture") mark(filled, Math.min(box.width * box.height, 20000) / 4000);
    mark(read(style.color), 0.3);
  }
  return [done ? 2 : 1, plain, theme, top, page, [...marks].sort((a, b) => b[1] - a[1]).slice(0, 32)];
})()
