// The only file that imports @tauri-apps/* (AGENTS.md). Tauri command *argument* keys are camelCase
// here; the payload field names inside them stay snake_case (ARCHITECTURE §9).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import type { AddProjectInput } from "../bindings/AddProjectInput";
import type { AppInfo } from "../bindings/AppInfo";
import type { Host } from "../bindings/Host";
import type { Project } from "../bindings/Project";
import type { ProjectPatch } from "../bindings/ProjectPatch";
import type { ScanResult } from "../bindings/ScanResult";
import type { Settings } from "../bindings/Settings";
import type { SettingsPatch } from "../bindings/SettingsPatch";
import type { Api, EventName, EventPayload } from "./api";

export class TauriApi implements Api {
  appInfo(): Promise<AppInfo> {
    return invoke<AppInfo>("app_info");
  }

  settingsGet(): Promise<Settings> {
    return invoke<Settings>("settings_get");
  }

  settingsSet(patch: SettingsPatch): Promise<Settings> {
    return invoke<Settings>("settings_set", { patch });
  }

  pickFolder(): Promise<string | null> {
    return open({ directory: true });
  }

  windowMinimize(): Promise<void> {
    return getCurrentWindow().minimize();
  }

  windowToggleMaximize(): Promise<void> {
    return getCurrentWindow().toggleMaximize();
  }

  windowClose(): Promise<void> {
    return getCurrentWindow().close();
  }

  projectsList(): Promise<Project[]> {
    return invoke<Project[]>("projects_list");
  }

  projectScanFolder(path: string): Promise<ScanResult> {
    return invoke<ScanResult>("project_scan_folder", { path });
  }

  projectAdd(input: AddProjectInput): Promise<Project[]> {
    return invoke<Project[]>("project_add", { input });
  }

  projectClone(url: string, destDir: string): Promise<Project> {
    return invoke<Project>("project_clone", { url, destDir });
  }

  projectCreate(name: string, parentDir: string): Promise<Project> {
    return invoke<Project>("project_create", { name, parentDir });
  }

  projectUpdate(id: string, patch: ProjectPatch): Promise<Project> {
    return invoke<Project>("project_update", { id, patch });
  }

  projectRemove(id: string): Promise<void> {
    return invoke<void>("project_remove", { id });
  }

  hostsList(): Promise<Host[]> {
    return invoke<Host[]>("hosts_list");
  }

  hostsDetect(): Promise<Host[]> {
    return invoke<Host[]>("hosts_detect");
  }

  on<E extends EventName>(event: E, handler: (payload: EventPayload[E]) => void): () => void {
    let cancelled = false;
    const pending = listen<EventPayload[E]>(event, e => {
      if (!cancelled) handler(e.payload);
    });
    // `listen` is async but callers need a synchronous unsubscribe: flag now, unlisten once ready.
    return () => {
      cancelled = true;
      void pending.then(unlisten => unlisten());
    };
  }
}
