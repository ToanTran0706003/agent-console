import { afterEach, expect, test, vi } from "vitest";
import { en, vi as viDict, t, setLanguage, settingsEn, settingsVi, resolveLanguage, type Key } from "./index";
import { vi as baseVi } from "./vi";

const allEnglish = import.meta.glob<{ default: Record<string, string> }>("./**/*.en.ts", { eager: true });
const allVietnamese = import.meta.glob<{ default: Record<string, string> }>("./**/*.vi.ts", { eager: true });

// S-VI-8: include the lazy Database dictionaries, not only the eager settings.
test("vi_strings_follow_the_glossary", () => {
  const rules: { pattern: RegExp; use: string; allow?: Key[] }[] = [
    { pattern: /phiên agent/iu, use: "phiên" },
    { pattern: /đang làm/iu, use: "Đang chạy" },
    { pattern: /đang chờ bạn/iu, use: "Cần bạn" },
    { pattern: /quyền thực thi|chế độ (?:khởi động|khởi chạy)|bắt đầu ở chế độ/iu, use: "Chế độ quyền" },
    { pattern: /kho (?:mã|git)/iu, use: "repo" },
    { pattern: /máy chủ(?! SSH)/iu, use: "máy; máy chủ SSH", allow: [
      "notice.codex_elicitation_declined", "db.query.writeWarning", "db.conn.host", "db.conn.ssl.verify-full",
      "db.conn.writeConfirm", "db.error.connect", "db.error.server",
      "m33.unhostedReply", // The terminal host process, not a machine.
    ] }, // MCP and Database servers are not the app's hosts.
    { pattern: /(?<![\p{L}\p{N}_])app(?![\p{L}\p{N}_])/iu, use: "ứng dụng" },
    { pattern: /(?<![\p{L}\p{N}_./-])file(?![\p{L}\p{N}_-]|\.\p{L})/iu, use: "tệp" },
    { pattern: /mô hình/iu, use: "model" },
    { pattern: /(?<![\p{L}\p{N}_])branch(?![\p{L}\p{N}_])/iu, use: "nhánh", allow: ["create.branchNamePh", "settings.g1.commit_messageTemplateDescription"] }, // Branch-name examples and template variables stay literal.
    { pattern: /gộp/iu, use: "merge", allow: ["addProject.groupText", "settings.s.projectLimit"] }, // Grouping is not Git merging.
    { pattern: /đẩy/iu, use: "push" },
    { pattern: /(?:đã|đang|chưa|hãy|cần|gỡ|khi|để|trình|terminal|được|danh sách) cài đặt/iu, use: "cài (cài đặt names Settings)", allow: ["settings.bg.error.save", "error.background.save"] }, // Saving settings is not installing a program.
    { pattern: /yêu cầu đầu tiên/iu, use: "tin nhắn đầu tiên" },
    { pattern: /khởi động(?! lại)/iu, use: "khởi chạy", allow: [
      "op14.stopped", "op15.description", "op15.start", "op15.kind.distro_start", "op15.error.distro_not_stopped",
      "op15.error.distro_start_failed", "op15.starting", "ub21.startWsl", "ub21.startWslAll", "ub21.startWslTeam",
      "vm09.stoppedDescription", "vm22.startWsl", "error.code.wsl_changes_host_not_running", "error.code.wsl_files_host_not_running",
      "wsl27.start",
    ] }, // Machines boot; programs launch.
    { pattern: /chạy lại (?:ứng dụng|agent|WSL|máy)/iu, use: "khởi động lại" },
    { pattern: /ẩn bớt/iu, use: "Thu gọn" },
    { pattern: /thu gọn cơ sở dữ liệu/iu, use: "Thu gọn dữ liệu" },
    { pattern: /khôi phục (?:phím|mặc định|cài đặt)/iu, use: "Đặt lại" },
    { pattern: /(?:[òóỏõọ][ae]|[ùúủũụ]y)(?!\p{L})/iu, use: "huỷ, xoá, tuỳ, khoẻ, thuỷ, khoá" },
    { pattern: /[«»]/u, use: "“ ”" },
    { pattern: /Ctrl(?:\s+(?:Shift|Alt))*\s+[A-Z0-9]/iu, use: "Ctrl+K" },
  ];
  const tables = { "./vi.ts": baseVi, ...Object.fromEntries(Object.entries(allVietnamese).map(([path, module]) => [path, module.default])) };
  const violations = Object.entries(tables).flatMap(([path, table]) => Object.entries(table).flatMap(([key, value]) =>
    rules.filter(rule => !rule.allow?.includes(key) && rule.pattern.test(value.replace(/\{\w+\}/g, "")))
      .map(rule => `${path}: ${key}: ${value} → ${rule.use}`)));
  expect(violations).toEqual([]);
  expect(baseVi["create.title"]).toBe("Phiên mới");
  expect(baseVi["create.modeMessages"]).toBe("Chat");
  expect(baseVi["state.starting"]).toBe("Đang khởi chạy");
  expect(baseVi["state.needs_permission"]).toBe("Cần cho phép");
  expect(viDict["settings.a.chat"]).toBe("Chat");
  expect(viDict["settings.a.install"]).toBe("Cài {agent}");
});

afterEach(() => vi.restoreAllMocks());

// S-SE-8
test.each([["vi-VN", "vi"], ["en-US", "en"], ["fr", "en"]] as const)("resolves System for %s to %s and preserves explicit choices", (locale, expected) => {
  vi.spyOn(navigator, "language", "get").mockReturnValue(locale);
  expect(resolveLanguage("system")).toBe(expected);
  expect(resolveLanguage("vi")).toBe("vi");
  expect(resolveLanguage("en")).toBe("en");
});

// S-GL-1
test("Vietnamese tables use Agent terminology and no table names the reference app", () => {
  const fragments = import.meta.glob<{ default: Record<string, string> }>("./**/*.vi.ts", { eager: true });
  const tables = { "./vi.ts": baseVi, ...Object.fromEntries(Object.entries(fragments).map(([path, module]) => [path, module.default])) };
  const violations = Object.entries(tables).flatMap(([path, table]) => Object.entries(table)
    .filter(([, value]) => /tác tử|tác nhân|orca/i.test(value)).map(([key, value]) => `${path}: ${key}: ${value}`));
  expect(violations).toEqual([]);
  for (const [path, table] of Object.entries({ en, ...Object.fromEntries(Object.entries(allEnglish).map(([path, module]) => [path, module.default])) })) {
    expect(Object.entries(table).filter(([, value]) => /orca/i.test(value)), path).toEqual([]);
  }
});

// S-GL-1
test("S-SE-2 vi and en including settings fragments have identical key sets", () => {
  const baseKeys = (dictionary: Record<string, string>) => Object.keys(dictionary).filter(key => !key.endsWith(".one")).sort();
  const placeholders = (text: string) => [...new Set(text.match(/\{\w+\}/g) ?? [])].sort();
  const checkSingular = (dictionary: Record<string, string>) => {
    for (const key of Object.keys(dictionary).filter(key => key.endsWith(".one"))) {
      const base = dictionary[key.slice(0, -4)] ?? dictionary[`${key.slice(0, -4)}.other`];
      expect(base, key).toBeDefined();
      // A singular may spell the count as literal 1; all other placeholders still match.
      const singular = dictionary[key]!;
      const normalized = placeholders(base!).includes("{n}") && !singular.includes("{n}")
        ? singular.replace(/\b1\b/, "{n}") : singular;
      expect(placeholders(normalized)).toEqual(placeholders(base!));
    }
  };
  expect(baseKeys(viDict)).toEqual(baseKeys(en));
  checkSingular(en);
  checkSingular(viDict);
  expect(Object.keys(settingsEn).map(p => p.replace(".en.ts", "")).sort()).toEqual(Object.keys(settingsVi).map(p => p.replace(".vi.ts", "")).sort());
  for (const [path, fragment] of Object.entries(settingsEn)) {
    expect(baseKeys(fragment.default)).toEqual(baseKeys(settingsVi[path.replace(".en.ts", ".vi.ts")]!.default));
    checkSingular(fragment.default);
  }
  // S-DB-10: lazy fragments keep the same parity and placeholder checks as eager settings.
  expect(Object.keys(allEnglish).map(p => p.replace(".en.ts", "")).sort()).toEqual(Object.keys(allVietnamese).map(p => p.replace(".vi.ts", "")).sort());
  for (const [path, fragment] of Object.entries(allEnglish)) {
    const translated = allVietnamese[path.replace(".en.ts", ".vi.ts")]!.default;
    expect(baseKeys(fragment.default), path).toEqual(baseKeys(translated));
    checkSingular(fragment.default);
    checkSingular(translated);
    for (const key of baseKeys(fragment.default)) {
      expect(placeholders(fragment.default[key]!), `${path}: ${key}`).toEqual(placeholders(translated[key]!));
    }
  }
});
// S-VI-14: the visible product name comes from APP_NAME in both dictionaries.
test("t interpolates and switches language", () => {
  setLanguage("en");
  expect(t("app.name")).toBe("Termplex");
  expect(t("accounts.import.removeBody")).toContain("from Termplex.");
  expect(t("accounts.import.removeBody", { app: "Test App" })).toBe("Remove it from Test App. Its sign-in folder stays where it is, untouched.");
  setLanguage("vi");
  expect(t("sidebar.hiddenProjects", { n: 2 })).toBe("Hiện 2 dự án đã ẩn");
});

// S-AC-9 S-AC-15: removing a Codex account deletes its folder, sign-in and settings; the shared history stays.
test("the Codex Remove text keeps the shared history", () => {
  setLanguage("en");
  expect(t("accounts.codex.removeBody", { app: "Termplex" })).toBe("Termplex deletes this account's Codex folder, its sign-in and its settings from this computer. Codex history shared with System default stays. If it is selected, the next Codex you start uses System default.");
  setLanguage("vi");
  expect(t("accounts.codex.removeBody", { app: "Termplex" })).toBe("Termplex xoá thư mục Codex, đăng nhập và cài đặt của tài khoản này khỏi máy. Lịch sử Codex dùng chung với Mặc định của hệ thống được giữ lại. Nếu đang chọn tài khoản này, Codex sẽ dùng Mặc định của hệ thống ở lần khởi chạy tiếp theo.");
});

// S-AC-13
test("no user-visible copy names the reference app; account keys use accounts", () => {
  const whitelist = new Set<string>(); // the app never names the reference app to the user
  for (const dictionary of [en, viDict]) {
    expect(Object.keys(dictionary).filter(key => key.startsWith("orca."))).toEqual([]);
    expect(Object.entries(dictionary).filter(([key, value]) => /orca/i.test(value) && !whitelist.has(key))).toEqual([]);
  }
});
