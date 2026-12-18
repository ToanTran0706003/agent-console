import ts from "typescript";
import { expect, it } from "vitest";

const sources = import.meta.glob<string>(["./**/*.css", "./**/*.tsx", "!./**/*.test.tsx"], {
  query: "?raw", import: "default", eager: true,
});

it("documents the design scale before screens use it", () => {
  expect(Object.keys(import.meta.glob("./*.md"))).toContain("./DESIGN-RULES.md");
});

it("checks every screen against the design rules", () => {
  for (const [path, source] of Object.entries(sources)) {
    expect(violations(path, source), path).toEqual([]);
  }
});

it.each(["color: #abc", "fill:rgb(1 2 3)", "padding: 3px", "width: 43px",
  "font-size: 14px", "font: 400 15px/20px sans-serif", "z-index: 4",
  "<div style={{color: ink}} />", "<div style={styles} />"])("rejects %s", source => {
  expect(violations(source.startsWith("<") ? "./example.tsx" : "./example.css", source)).not.toEqual([]);
});

it.each([
  ["./tokens.css", "--radius-control: 7px"], ["./a.css", "border-radius: 12px"],
  ["./tokens.css", "--space-2: 6px"], ["./a.css", "padding: 10px"],
  ["./a.css", "height: 22px"], ["./a.css", "font-size: 13.5px"],
  ["./a.css", "height: 26px"], ["./a.css", "min-height: 30px"], ["./a.css", "max-height: 34px"],
  ["./a.css", "height: 18px"], ["./tokens.css", "--row-height: 30px"],
  ["./a.css", "font-size: 12.5px"], ["./a.css", "font-size: var(--unknown)"],
  ["./a.css", "font: 400 13.5px/20px sans-serif"], ["./a.css", "font-size: 20px"],
  ["./a.css", "height: 2rem"], ["./a.css", "height: var(--random)"],
  ["./a.css", "@import url(https://example.test/font.css)"],
  ["./tokens.css", "--other: #abc"], ["./tokens.css", "--layer-menu: 5"],
  ["./a.css", "@media screen { a { margin: 0\n 11px } }"],
  ["./a.css", "padding: var(--x, 30px)"], ["./a.css", "color: var(--ink, #fff)"],
  ["./a.css", "font-size: 2rem"], ["./a.css", "z-index: var(--layer-wrong)"],
  ["./a.tsx", '<svg fill="#123456" />'], ["./a.tsx", "<div style={{...x}}/>"],
  ["./a.tsx", "<div style={{width: 32}}/>"], ["./a.tsx", "<div {...props}/>"],
])("reports file, line and property in %s for %s", (path, source) => {
  expect(violations(path, source)[0]).toMatch(/^\.\/\S+:\d+: .+/);
});

it.each([
  ["./tokens.css", "--ink: #dce0e5; --layer-menu: 30"],
  ["./a.css", "font-size: 13px; height: 32px; max-height: 100%"],
  ["./a.css", "font: 500 16px/24px sans-serif; height: 36px"],
  ["./frame.css", "--window-controls: 184px; width: 46px; --pane-gap: 6px; margin: 0 var(--pane-gap) var(--pane-gap) 0"],
  ["./a.css", "/* color: #fff */ a { padding: 4px 8px; z-index: var(--layer-menu) }"],
  ["./a.tsx", "<div style={{flexGrow: node.fraction}} />"],
])("allows %s with %s", (path, source) => {
  expect(violations(path, source)).toEqual([]);
});


const layers: Record<string, number> = {
  base: 0, content: 1, seam: 2, chrome: 5, floating: 6, drop: 19, insertion: 20,
  drag: 21, menu: 30, overlay: 40, notice: 999,
};
const palette = /^--(frame|base|pane|panel|bar|pop|raised|ink|soft|mute|faint|rule|rule-strong|selection|selection-ring|attention|running|done|error|added|removed|modified|claude|codex)$/;
const glow = /^--glow-(claude|codex|focus|attention)$/;
const literal = /#[\da-f]{3,8}\b|\brgba?\s*\(/i;
const spacing = [0, 4, 8, 12, 16];
const type = [12, 13, 16];
const geometry = [0, 1, 2, 4, 6, 8, 12, 14, 16, 18, 20, 24, 28, 32, 36, 40, 46, 76, 164, 184, 200, 256, 264, 420];
const chatGeometry: Record<string, Record<string, string>> = {
  ".tr-list": { "padding-block-start": "26px", "padding-inline": "10px" },
  ".tr-row.first": { "margin-top": "14px" },
  ".chat-composer-dock": { padding: "8px 14px 0" },
  ".compose": { padding: "6px", "border-radius": "14px" },
  ".compose-input": { padding: "6px 8px 12px" },
  ".tr-row.mine .bub": { "border-radius": "14px", padding: "10px 14px" },
  ".md :is(p, ul, ol, blockquote):not(:last-child)": { "margin-bottom": "6px" },
  ".md :not(pre) > code": { "border-radius": "5px" },
  ".composer-location .prompt-line": { height: "22px", "font-size": "11px" },
  ".composer-location .prompt-location": { gap: "6px" },
  ".composer-location .prompt-location > span": { "border-radius": "6px" },
  ".composer-location .prompt-location:has(.prompt-branch)::before": { height: "10px" },
  ".tg-line": { "min-height": "26px", "margin-inline": "-6px", padding: "0 6px" },
};
it("allows the chat geometry only on the specified selectors", () => {
  expect(violations("./Chat.css", 'body[data-ui="next"] .chat .tg-line { min-height: 26px; }')).toEqual([]);
  expect(violations("./Chat.css", 'body[data-ui="next"] .chat .other { min-height: 26px; }')).not.toEqual([]);
  expect(violations("./other.css", 'body[data-ui="next"] .chat .tg-line { min-height: 26px; }')).not.toEqual([]);
});

// The approved look v2 tab strip has its own geometry and neutral fills.
const tabStripExceptions = new Set([
  '.strip { gap: 2px',
  '.strip { padding: 0 4px 0 6px',
  '.strip > [role="tablist"] { gap: 2px',
  '.strip :is(.strip-new-tab, .strip-pane-actions) { width: 26px',
  '.strip :is(.strip-new-tab, .strip-pane-actions) { height: 26px',
  '.tab { height: 26px',
  '.tab { min-width: 96px',
  '.tab:hover { background: rgba(255,255,255,.06)',
  '.tab[data-active="true"] { background: rgba(255,255,255,.05)',
  '.pane[data-focused="true"] .tab[data-active="true"] { box-shadow: inset 0 0 0 1px rgba(255,255,255,.05)',
  '.tab [role="tab"] { gap: 6px',
  '.tab-state { height: 6px',
  '.tab-action { height: 16px',
  '.tab-action { border-radius: 5px',
]);
// The approved sessions board reserves 44 px of controls, 34 px card headers and a 6 px gutter.
const boardExceptions = new Set([
  '.session-board { margin: 0 6px 6px 0',
  '.session-board { gap: 6px',
  '.board-grid { gap: 6px',
  '.board-grid { grid-auto-rows: minmax(228px, 1fr)',
  '.board-controls { height: 44px',
  '.board-card-head { height: 34px',
  '.board-tail { font-size: 11.5px',
]);
it("allows the approved 26px tab height only in the tab strip", () => {
  expect(violations("./frame.css", 'body[data-ui="next"] .tab { height: 26px; }')).toEqual([]);
  expect(violations("./frame.css", 'body[data-ui="next"] .pane-body { height: 26px; }')).not.toEqual([]);
  expect(violations("./frame.css", 'body[data-ui="next"] .tab { height: 22px; }')).not.toEqual([]);
});
it("allows the approved 96px minimum width only in the tab strip", () => {
  expect(violations("./frame.css", 'body[data-ui="next"] .tab { min-width: 96px; }')).toEqual([]);
  expect(violations("./frame.css", 'body[data-ui="next"] .pane-body { min-width: 96px; }')).not.toEqual([]);
});
function violations(path: string, source: string): string[] {
  const errors: string[] = [];
  const report = (index: number, property: string) =>
    errors.push(path + ":" + source.slice(0, index).split("\n").length + ": " + property);
  const text = source.replace(/\/\*[\s\S]*?\*\//g, comment => comment.replace(/[^\n]/g, " "));
  if (path.endsWith(".tsx")) {
    const jsx = text.replace(/\/\/[^\n]*/g, comment => " ".repeat(comment.length));
    const syntax = ts.createSourceFile(path, jsx, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
    function visit(node: ts.Node) {
      if (ts.isJsxSpreadAttribute(node)) report(node.getStart(syntax), "{...");
      ts.forEachChild(node, visit);
    }
    visit(syntax);
    for (const match of jsx.matchAll(/#[\da-f]{3,8}\b|\brgba?\s*\(|\bstyle\s*=/gi)) {
      if (/^style/i.test(match[0]) && /^style\s*=\s*\{\{\s*(flexGrow|width|height|flexBasis):\s*[a-z_$][\w$]*(\.[\w$]+)*\s*\}\}/i.test(jsx.slice(match.index))) continue;
      report(match.index!, match[0]);
    }
    return errors;
  }
  const imports = path === "./tokens.css" ? text.replace('@import "../styles/fonts.css";', match => " ".repeat(match.length)) : text;
  for (const match of imports.matchAll(/@import|@font-face|url\(\s*["']?https?:/gi)) report(match.index!, match[0]);
  for (const match of text.matchAll(/([\w-]+)\s*:\s*([^;{}]+)/g)) {
    const [, property = "", raw = ""] = match;
    const value = raw.trim();
    const tokens = path === "./tokens.css";
    if (path === "./Chat.css") {
      const start = text.lastIndexOf("{", match.index!);
      const selector = text.slice(text.lastIndexOf("}", start) + 1, start).trim();
      const chatSelector = selector.replace(/^body\[data-ui="next"\] \.chat /, "");
      if (chatSelector !== selector && chatGeometry[chatSelector]?.[property] === value) continue;
    }
    const bad = () => report(match.index!, property);
    if (path === "./frame.css" || path === "./Board.css") {
      const open = text.lastIndexOf("{", match.index!);
      const prefix = 'body[data-ui="next"] ';
      const selector = text.slice(text.lastIndexOf("}", open) + 1, open).trim();
      if (selector.startsWith(prefix) &&
          (path === "./frame.css" ? tabStripExceptions : boardExceptions).has(`${selector.slice(prefix.length)} { ${property}: ${value}`)) continue;
    }
    if (tokens && property === "--active-tab" && value === "rgba(255,255,255,.085)") continue;
    if (literal.test(value) && !(tokens && (glow.test(property) ||
      palette.test(property) && /^(?:#[\da-f]{6}|rgba\(255,255,255,\.\d+\))$/i.test(value)))) bad();
    if (property.startsWith("--layer-") && (!tokens || String(layers[property.slice(8)]) !== value)) bad();
    if (property === "z-index" && !Object.keys(layers).some(key => value === "var(--layer-" + key + ")")) bad();
    if (property === "font-size" && !/^(?:1[236]px|var\(--(?:body|secondary|footer|heading)-size\))$/.test(value)) bad();
    if (property === "font" && value !== "inherit" && !/\b(?:12px\/16|13px\/20|16px\/24)px\b/.test(value)) bad();
    if (/(^|-)height$/.test(property) && property !== "line-height" &&
        !/^(?:0|auto|none|100%|100vh|(?:20|28|32|36)px|var\(--(?:row|toolbar|footer|button|field|close)-height\))$/.test(value)) bad();
    const allowed = /^(margin|padding|gap|row-gap|column-gap|--space-)/.test(property) ? spacing
      : /radius/.test(property) ? (tokens ? [0, 8, 11, 13, 16] : [0, 4, 8])
      : tokens && glow.test(property) ? [0, 1, 10, 14, 18, 32, 44]
      : property === "height" ? [0, 20, 28, 32, 36]
      : /^(font-size|--.*-size)$/.test(property) ? type
      : property === "font" ? [...type, 20, 24] : geometry;
    for (const px of value.matchAll(/(\d*\.?\d+)px\b/g)) {
      if (!allowed.includes(Number(px[1]))) bad();
    }
  }
  return errors;
}

it("uses the primary token for an enabled Settings switch", () => {
  const onSwitch = sources["./Settings.css"]?.match(/\.switch\[aria-checked="true"\] \{([^}]+)\}/)?.[1];
  expect(onSwitch).toMatch(/background:\s*var\(--primary\)/);
  expect(onSwitch).not.toContain("--attention");
  expect(sources["./tokens.css"]).toMatch(/--primary:\s*var\(--ink\)/);
});

it("keeps the Machines dialog fixed while list and details scroll independently", () => {
  const css = sources["./Machines.css"];
  expect(css).toContain("block-size: 80vh");
  expect(css).toMatch(/machines .machine-method[^}]*height: 36px; flex: none/);
  expect(css).toMatch(/machine-columns > .machine-stack[^}]*overflow: auto/);
});
