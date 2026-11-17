import type { AddProjectInput } from "../bindings/AddProjectInput";
import type { AppInfo } from "../bindings/AppInfo";
import type { Host } from "../bindings/Host";
import type { Project } from "../bindings/Project";
import type { ProjectKind } from "../bindings/ProjectKind";
import type { ProjectPatch } from "../bindings/ProjectPatch";
import type { ScanResult } from "../bindings/ScanResult";
import type { ScannedRepo } from "../bindings/ScannedRepo";
import type { Settings } from "../bindings/Settings";
import type { SettingsPatch } from "../bindings/SettingsPatch";
import { PROJECT_COLORS } from "../features/sidebar/colors";
import type { Api, EventName, EventPayload } from "./api";
import { defaultSeed, type Seed } from "./seed";

/** Mirror of `repo_name_from_url` in `crates/ac-core/src/projects.rs`: the last segment of a URL or path, without `.git`. */
function repoNameFromUrl(url: string): string | null {
  const last = url.trim().replace(/[/\\]+$/, "").split(/[/:\\]/).pop() ?? "";
  const name = last.endsWith(".git") ? last.slice(0, -4) : last;
  return name === "" ? null : name;
}

/** Mirror of the core's check: not empty, no `<>:"/\|?*` or control characters, not ending in a dot. */
function validProjectName(name: string): boolean {
  return name !== "" && !name.endsWith(".") && !/[<>:"/\\|?*\u0000-\u001f]/.test(name);
}

/**
 * In-memory `Api`: the browser dev server (`npm --prefix ui run dev`) and every UI test run on it.
 * Each command is appended to `calls`; subscriptions (`on`) and the `emit` helper are not commands, so
 * `calls.at(-1)` always names the last thing a component asked for.
 */
export class FakeApi implements Api {
  readonly seed: Seed;
  calls: { name: string; args: unknown[] }[] = [];
  /** What `pickFolder` resolves with. Stays set until a test changes it. */
  nextFolder: string | null = null;
  private listeners = new Map<EventName, Set<(payload: never) => void>>();
  private nextProjectId = 1;

  constructor(seed: Seed = defaultSeed()) {
    this.seed = seed;
  }

  async appInfo(): Promise<AppInfo> {
    this.log("appInfo");
    return structuredClone(this.seed.appInfo);
  }

  async settingsGet(): Promise<Settings> {
    this.log("settingsGet");
    return structuredClone(this.seed.settings);
  }

  /** Same contract as the Rust side: an absent key keeps the value, `null` clears a path. */
  async settingsSet(patch: SettingsPatch): Promise<Settings> {
    this.log("settingsSet", patch);
    const settings: Record<string, unknown> = this.seed.settings;
    for (const [key, value] of Object.entries(patch)) {
      if (value !== undefined) settings[key] = value;
    }
    this.emit("settings-changed", structuredClone(this.seed.settings));
    return structuredClone(this.seed.settings);
  }

  async pickFolder(): Promise<string | null> {
    this.log("pickFolder");
    return this.nextFolder;
  }

  async windowMinimize(): Promise<void> {
    this.log("windowMinimize");
  }

  async windowToggleMaximize(): Promise<void> {
    this.log("windowToggleMaximize");
  }

  async windowClose(): Promise<void> {
    this.log("windowClose");
  }

  async projectsList(): Promise<Project[]> {
    this.log("projectsList");
    return structuredClone(this.seed.projects);
  }

  async projectScanFolder(path: string): Promise<ScanResult> {
    this.log("projectScanFolder", path);
    return structuredClone(this.scanOf(path));
  }

  /** The same rules as the Rust `ProjectService::add`: mode must fit the scan, names are unique ignoring case. */
  async projectAdd(input: AddProjectInput): Promise<Project[]> {
    this.log("projectAdd", input);
    const scan = this.scanOf(input.path);
    const several = scan.kind === "multi_repo";
    const draft = (name: string, root_path: string, kind: ProjectKind, repos: ScannedRepo[]) => ({ name, root_path, kind, repos });
    if (input.mode === "repo" && scan.kind !== "repo") throw new Error(`Not a single Git repository: ${scan.path}`);
    if ((input.mode === "group" || input.mode === "separate") && !several) {
      throw new Error(`Not a folder with several Git repositories: ${scan.path}`);
    }
    const [first] = scan.repos;
    const drafts =
      input.mode === "repo" && first
        ? [draft(first.name, first.path, "repo", [first])]
        : input.mode === "group"
          ? [draft(scan.name, scan.path, "group", scan.repos)]
          : input.mode === "separate"
            ? scan.repos.map(r => draft(r.name, r.path, "repo", [r]))
            : [draft(scan.name, scan.path, "folder", [])];
    return this.insertProjects(drafts);
  }

  /** A URL with "missing" in it fails like a repository that does not exist; any other becomes a Repo project named after the URL. */
  async projectClone(url: string, destDir: string): Promise<Project> {
    this.log("projectClone", url, destDir);
    const name = repoNameFromUrl(url);
    if (!name) throw new Error("Invalid Git URL");
    if (url.includes("missing")) throw new Error("fatal: repository not found");
    return this.insertNewRepo(name, `${destDir}\\${name}`);
  }

  async projectCreate(name: string, parentDir: string): Promise<Project> {
    this.log("projectCreate", name, parentDir);
    const clean = name.trim();
    if (!validProjectName(clean)) throw new Error("Invalid project name");
    return this.insertNewRepo(clean, `${parentDir}\\${clean}`);
  }

  async hostsList(): Promise<Host[]> {
    this.log("hostsList");
    return structuredClone(this.seed.hosts);
  }

  /** The fake finds no new distros. */
  async hostsDetect(): Promise<Host[]> {
    this.log("hostsDetect");
    return structuredClone(this.seed.hosts);
  }

  /** The same checks as the Rust `ProjectService::update`: all of the patch or none of it. */
  async projectUpdate(id: string, patch: ProjectPatch): Promise<Project> {
    this.log("projectUpdate", id, patch);
    const project = this.projectById(id);
    const name = patch.name?.trim();
    if (name === "") throw new Error("Project name is required");
    if (name !== undefined && this.seed.projects.some(p => p.id !== id && p.name.toLowerCase() === name.toLowerCase())) {
      throw new Error(`A project named "${name}" already exists`);
    }
    if (patch.color !== undefined && !(PROJECT_COLORS as readonly string[]).includes(patch.color)) {
      throw new Error(`Unknown project colour: ${patch.color}`);
    }
    if (name !== undefined) project.name = name;
    if (patch.color !== undefined) project.color = patch.color;
    if (patch.hidden !== undefined) project.hidden = patch.hidden;
    if (patch.sort !== undefined) project.sort = patch.sort;
    if (patch.config !== undefined) project.config = structuredClone(patch.config);
    this.emit("projects-changed", structuredClone(this.seed.projects));
    return structuredClone(project);
  }

  /** Later milestones also drop the project's sessions here, as the foreign keys do in the core. */
  async projectRemove(id: string): Promise<void> {
    this.log("projectRemove", id);
    this.seed.projects.splice(this.seed.projects.indexOf(this.projectById(id)), 1);
    this.emit("projects-changed", structuredClone(this.seed.projects));
  }

  on<E extends EventName>(event: E, handler: (payload: EventPayload[E]) => void): () => void {
    const handlers = this.listeners.get(event) ?? new Set();
    this.listeners.set(event, handlers);
    handlers.add(handler);
    return () => {
      handlers.delete(handler);
    };
  }

  /** Test and dev helper: deliver a core event to every subscriber, as the Tauri bridge would. */
  emit<E extends EventName>(event: E, payload: EventPayload[E]): void {
    for (const handler of [...(this.listeners.get(event) ?? [])]) handler(payload as never);
  }

  /** The scan the seed holds for `path`; a repo inside a scanned folder can also be asked for by its own path. */
  private scanOf(path: string): ScanResult {
    const scan = this.seed.scans[path];
    if (scan) return scan;
    for (const other of Object.values(this.seed.scans)) {
      const repo = other.repos.find(r => r.path === path);
      if (repo) return { kind: "repo", path, name: repo.name, repos: [repo] };
    }
    throw new Error(`Folder does not exist: ${path}`);
  }

  private projectById(id: string): Project {
    const project = this.seed.projects.find(p => p.id === id);
    if (!project) throw new Error(`not found: project ${id}`);
    return project;
  }

  private insertNewRepo(name: string, path: string): Project {
    const [added] = this.insertProjects([{ name, root_path: path, kind: "repo", repos: [{ name, path, default_branch: "main" }] }]);
    return added!;
  }

  /** All or nothing, like the core: a taken name rejects the whole call. Announces the new list. */
  private insertProjects(drafts: { name: string; root_path: string; kind: ProjectKind; repos: ScannedRepo[] }[]): Project[] {
    const taken = new Set(this.seed.projects.map(p => p.name.toLowerCase()));
    for (const d of drafts) {
      if (taken.has(d.name.toLowerCase())) throw new Error(`A project named "${d.name}" already exists`);
      taken.add(d.name.toLowerCase());
    }
    const made = drafts.map((d, i): Project => {
      const id = `new-${this.nextProjectId++}`;
      return {
        id,
        name: d.name,
        root_path: d.root_path,
        kind: d.kind,
        color: PROJECT_COLORS[(this.seed.projects.length + i) % PROJECT_COLORS.length]!,
        hidden: false,
        sort: Math.max(-1, ...this.seed.projects.map(p => p.sort)) + 1 + i,
        repos: d.repos.map(r => ({ id: `${id}-${r.name}`, project_id: id, name: r.name, path: r.path, default_branch: r.default_branch })),
        config: { branch_prefix: "git_username", ticket_pattern: null },
      };
    });
    this.seed.projects.push(...made);
    this.emit("projects-changed", structuredClone(this.seed.projects));
    return structuredClone(made);
  }

  private log(name: string, ...args: unknown[]): void {
    this.calls.push({ name, args });
  }
}
