import { act, render } from "@testing-library/react";
import { createElement } from "react";
import { expect, it } from "vitest";

const files = import.meta.glob("./background.css", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const css = () => files["./background.css"] ?? "";
const rules = () => [...css().replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)];

// S-BG-4
it("isolates one fixed decorative layer without permanent compositor promotion", () => {
  expect(css().split("\n")[0]).toBe("/* @scale-checked */");
  const layer = rules().find(([, selector]) => selector?.trim() === ".app-bg")?.[2] ?? "";
  for (const declaration of ["position: fixed", "inset: 0", "z-index: -1", "pointer-events: none", "contain: strict", "opacity: 0"]) expect(layer).toContain(declaration);
  expect(layer).toContain("transition: opacity var(--dur-slow)");
  expect(css()).not.toMatch(/backdrop-filter|background-attachment|(?:^|[;{\s])animation\s*:/);
  const promoted = rules().filter(([, , body]) => body?.includes("will-change"));
  expect(promoted).toHaveLength(1);
  expect(promoted[0]?.[1]).toContain('html[data-bg="on"][data-bg-animated="on"]');
  expect(css()).toMatch(/data-bg-blur="on"[^{}]*\{[^}]*filter: blur\(var\(--bg-blur-radius\)\)/);
  expect(css()).toMatch(/data-bg-blur="on"[^{}]*\{[^}]*inset: calc\(-1 \* var\(--bg-blur-radius\)\)/);
  expect(css()).toContain("var(--bg-image");
  for (const variable of ["size", "position", "repeat", "dim"]) expect(css()).toContain(`var(--bg-${variable}`);
});

// S-BG-4
it("dims with the theme window colour and never changes the terminal or its WebGL canvas", () => {
  const scrim = rules().find(([, selector]) => selector?.trim() === ".app-bg::after")?.[2] ?? "";
  expect(scrim).toContain("background: color-mix(in srgb, var(--background) var(--bg-dim, 40%), transparent)");
  expect(scrim).toContain("position: absolute");
  expect(scrim).toContain("inset: 0");
  for (const [, selector] of rules()) expect(selector).not.toMatch(/\.term\b|canvas/);
});

// S-BG-5
it("hides the picture for forced colours and reduced transparency, and removes motion", () => {
  for (const media of ["forced-colors: active", "prefers-reduced-transparency: reduce"]) {
    expect(css()).toContain(`(${media})`);
    expect(css()).toMatch(new RegExp(`${media}\\)[^{]*\\{\\s*\\.app-bg\\s*\\{[^}]*display: none`));
  }
  expect(css()).toMatch(/prefers-reduced-motion: reduce\)\s*\{\s*\.app-bg\s*\{[^}]*transition: none/);
});

// S-BG-4
it("wallpaper OFF applies no surface override, ON activates every plate rule", () => {
  const surfaceRules = rules().filter(([, , body]) => /background:\s*(?:var\(--bg-panel-|transparent)/.test(body ?? ""));
  expect(surfaceRules.length).toBeGreaterThanOrEqual(4);
  const host = document.createElement("div");
  host.innerHTML = '<div class="app"><main class="main"><section class="chat chat-column"><header class="ch"></header><div class="tr-list"></div><div class="composer"></div></section></main><header class="titlebar"><div class="brand"></div><div class="tb-right"></div></header><aside class="sidebar"><div class="side-scroll"></div><div class="side-bottom"></div></aside><footer class="statusbar"><div class="slot"></div></footer><aside class="details"></aside><div class="settings-main"><header class="settings-header"></header><div class="settings-column"></div></div></div>';
  document.body.append(host);
  try {
    document.documentElement.removeAttribute("data-bg");
    for (const [, selector] of surfaceRules) {
      expect(selector?.trim().startsWith('html[data-bg="on"] ')).toBe(true);
      expect(host.querySelector(selector!.trim())).toBeNull();
    }
    document.documentElement.dataset.bg = "on";
    for (const [, selector] of surfaceRules) expect(host.querySelector(selector!.trim())).not.toBeNull();
  } finally { host.remove(); document.documentElement.removeAttribute("data-bg"); }
});

// S-BG-4: only text-free gutters are cleared, never a text-bearing ancestor chain.
it("moves exactly one canvas plate onto chat and Settings columns and keeps other views covered", () => {
  expect(css()).toContain('html[data-bg="on"] .main:has(> .chat-column)');
  expect(css()).toContain('html[data-bg="on"] .chat-column :is(.ch, .tr-list, .composer)');
  expect(css()).toContain('html[data-bg="on"] :is(.settings-header, .settings-column)');
  const host = document.createElement("div");
  host.innerHTML = `<div class="app">
    <main class="main"><section class="chat chat-column"><header class="ch">header</header><div class="chat-panel"><div class="chat-body"><div class="tr"><div class="tr-list">message</div></div><div class="composer">composer</div></div></div></section></main>
    <div class="settings-view-shell"><aside class="settings-sidebar">nav</aside><div class="settings-main"><header class="settings-header">window controls</header><div class="settings-content"><div class="settings-column">settings</div></div></div></div>
    ${["vw", "file-page", "chat-slot", "main-empty"].map(name => `<main class="main"><div class="${name}">content</div></main>`).join("")}
  </div>`;
  document.body.append(host);
  document.documentElement.dataset.bg = "on";
  const fill = (element: Element) => {
    let value = "";
    for (const [, selector, body] of rules()) {
      const background = /(?:^|;)\s*background:\s*([^;]+)/.exec(body ?? "")?.[1];
      if (background && element.matches(selector!.trim())) value = background.trim();
    }
    return value;
  };
  try {
    for (const element of host.querySelectorAll(".ch, .tr-list, .composer, .settings-header, .settings-column, .settings-sidebar, .vw, .file-page, .chat-slot, .main-empty")) {
      const plates: Element[] = [];
      for (let ancestor: Element | null = element; ancestor && ancestor !== host; ancestor = ancestor.parentElement) {
        if (fill(ancestor).startsWith("var(--bg-panel-")) plates.push(ancestor);
      }
      expect(plates, element.className).toHaveLength(1);
    }
    for (const element of host.querySelectorAll(".main:has(> .chat-column), .settings-main, .chat-column, .chat-panel, .chat-body, .tr, .settings-content")) {
      expect(["", "transparent"], element.className).toContain(fill(element));
    }
  } finally { host.remove(); document.documentElement.removeAttribute("data-bg"); }
});

// S-BG-4: padding is inside the shared column width, without a second translucent shadow.
it("keeps a 12 px plate inset around message text and aligns the composer inset", () => {
  for (const selector of [".tr-list", ".composer"]) {
    const inset = rules().find(([, rule, body]) => rule?.includes(`.chat-column ${selector}`) && body?.includes("padding-inline"))?.[2] ?? "";
    expect(inset).toContain("padding-inline: 12px");
  }
});

// S-BG-4: the real component gates the column marker on the transcript branch.
it("marks only the chat transcript branch for gutter reveal", async () => {
  const { ChatView } = await import("../chat/ChatView");
  const { useSessions } = await import("../../state/sessions");
  const { useUi } = await import("../../state/ui");
  const { mkSession } = await import("../../test/factories");
  const { renderWithApi } = await import("../../test/render");
  const session = mkSession({ id: "bg-chat", mode: "chat" });
  const result = renderWithApi(createElement(ChatView, { sessionId: session.id }));
  act(() => useSessions.setState({ byId: { [session.id]: session } }));
  expect(result.container.querySelector(".chat")).toHaveClass("chat-column");
  for (const kind of ["diff", "file"] as const) {
    act(() => useUi.setState({ viewer: kind === "file" ? { kind, sessionId: session.id, path: "README.md" } : { kind, sessionId: session.id, path: "README.md", group: "changes" } }));
    expect(result.container.querySelector(".chat")).not.toHaveClass("chat-column");
  }
  act(() => {
    useUi.setState({ viewer: null });
    useSessions.setState({ byId: { [session.id]: { ...session, mode: "terminal" } } });
  });
  expect(result.container.querySelector(".chat")).not.toHaveClass("chat-column");
  result.rerender(createElement(ChatView, { sessionId: "missing" }));
  expect(result.container.querySelector(".chat-column")).toBeNull();
});

// S-BG-4
it("renders only an aria-hidden noninteractive div and mounts it first in the app", async () => {
  const { BackgroundLayer } = await import("./BackgroundLayer");
  const { container } = render(createElement(BackgroundLayer));
  expect(container.innerHTML).toBe('<div class="app-bg" aria-hidden="true"></div>');
  const app = await import("../../app/App.tsx?raw");
  expect(app.default).toMatch(/<div className=\{`app[^\n]*\n\s*<BackgroundLayer \/>/);
});
