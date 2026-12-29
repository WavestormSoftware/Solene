// Just enough of a DOM to run the reader scripts under Node in tests.
// Usage: node minidom.js page.html script.js
"use strict";
const fs = require("fs");
const EMPTY = new Set(["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"]);
const RAW = new Set(["script", "style", "textarea", "title", "noscript"]);
const ENTITIES = { amp: "&", lt: "<", gt: ">", quot: '"', nbsp: "\u00a0" };
const decode = (text) => text.replace(/&(#\d+|\w+);/g, (all, name) => (name[0] === "#" ? String.fromCodePoint(+name.slice(1)) : ENTITIES[name] || all));

class Text {
  constructor(value, type = 3) {
    this.nodeType = type;
    this.nodeValue = value;
    this.childNodes = [];
    this.parentNode = null;
  }
  get textContent() {
    return this.nodeValue;
  }
}
class Element {
  constructor(name) {
    this.nodeType = 1;
    this.tagName = name.toUpperCase();
    this.attributes = new Map();
    this.childNodes = [];
    this.parentNode = null;
  }
  append(node) {
    node.parentNode = this;
    this.childNodes.push(node);
  }
  getAttribute(name) {
    return this.attributes.has(name) ? this.attributes.get(name) : null;
  }
  get textContent() {
    return this.childNodes.filter((n) => n.nodeType !== 8).map((n) => n.textContent).join("");
  }
  contains(node) {
    for (; node; node = node.parentNode) if (node === this) return true;
    return false;
  }
  getElementsByTagName(name) {
    return this.childNodes.filter((n) => n.nodeType === 1).flatMap((n) => [...(n.tagName === name.toUpperCase() ? [n] : []), ...n.getElementsByTagName(name)]);
  }
}

const parse = (html) => {
  const root = new Element("#document");
  let open = root;
  const token = /<!--[\s\S]*?-->|<![^>]*>|<\/([\w-]+)\s*>|<([\w-]+)((?:\s+[^\s=>\/]+(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+))?)*)\s*\/?>|[^<]+|</g;
  for (let match; (match = token.exec(html)); ) {
    const [all, closing, opening, attributes] = match;
    if (closing) {
      let node = open;
      while (node && node.tagName !== closing.toUpperCase()) node = node.parentNode;
      if (node) open = node.parentNode;
    } else if (opening) {
      const name = opening.toLowerCase();
      const element = new Element(name);
      for (const [, key, a, b, c] of attributes.matchAll(/([^\s=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?/g)) element.attributes.set(key.toLowerCase(), decode(a ?? b ?? c ?? ""));
      if ((name === "p" || name === "li") && open.tagName === name.toUpperCase()) open = open.parentNode;
      open.append(element);
      if (RAW.has(name)) {
        const end = html.toLowerCase().indexOf(`</${name}`, token.lastIndex);
        element.append(new Text(html.slice(token.lastIndex, end)));
        token.lastIndex = html.indexOf(">", end) + 1;
      } else if (!EMPTY.has(name)) open = element;
    } else if (!all.startsWith("<!")) open.append(new Text(decode(all)));
  }
  return root;
};

const [page, script] = process.argv.slice(2).map((path) => fs.readFileSync(path, "utf8"));
const root = parse(page);
const first = (name) => root.getElementsByTagName(name)[0];
global.document = {
  documentElement: first("html"),
  body: first("body"),
  title: first("title") ? first("title").textContent : "",
  baseURI: "https://news.example/world/story.html",
  getElementsByTagName: (name) => root.getElementsByTagName(name),
};
process.stdout.write(String((0, eval)(script)));
