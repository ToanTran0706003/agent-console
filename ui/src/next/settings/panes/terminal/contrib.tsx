import { useState, type ReactNode } from "react";
import { useT } from "../../../../i18n";
import { Switch } from "../../../../ui/Switch";
import { SettingsRow } from "../../../../features/settings/primitives/SettingsRow";
import type { SettingsContribution, SettingsEntry } from "../../../../features/settings/registry";
import { TextRow, useBlockEditor } from "./fields";
import "./terminal-settings.css";

// One editor owns all launch writes, even when its rows live in separate CLI cards.
export function LaunchRows({ children }: { children: (rows: (agent: "claude" | "codex") => ReactNode, trust: ReactNode) => ReactNode }) {
  const t = useT();
  const { value, save, errors } = useBlockEditor("agents_launch");
  const [envErrors, setEnvErrors] = useState<Record<string, string>>({});
  const rows = (agent: "claude" | "codex") => <div className="terminal-launch">
    {(["args", "env"] as const).map(field => {
      const id = `agents_launch.${agent}.${field}`;
      return <TextRow key={id} id={id} className="input-mono" label={t(`settings.look15.${field}`)} description={t(field === "env" ? "settings.t.envHint" : "settings.t.argsHint")} error={envErrors[id] || errors[id]}
        value={field === "args" ? value[agent].args : value[agent].env.map(([k, v]) => `${k}=${v}`).join("\n")} multiline={field === "env"}
        onCommit={text => {
          if (field === "args") return save(id, latest => ({ [agent]: { ...latest[agent], args: text } }));
          const env: [string, string][] = [];
          for (const line of text.split(/\r?\n/).filter(line => line.trim())) {
            const at = line.indexOf("=");
            const key = line.slice(0, at).trim();
            if (at < 1 || !key || /[\0=]/.test(key)) { setEnvErrors(old => ({ ...old, [id]: t("settings.t.envInvalid") })); return Promise.resolve(false); }
            env.push([key, line.slice(at + 1)]);
          }
          setEnvErrors(old => ({ ...old, [id]: "" }));
          return save(id, latest => ({ [agent]: { ...latest[agent], env } }));
        }} />;
    })}
  </div>;
  return <>{children(rows, <div className="terminal-launch">
    <SettingsRow id="agents_launch.trust_workspace" label={t("settings.t.trust_workspace")} description={t("settings.t.trustHint")} error={errors["agents_launch.trust_workspace"]}>
      <Switch id="agents_launch.trust_workspace" aria-label={t("settings.t.trust_workspace")} checked={value.trust_workspace} onCheckedChange={v => void save("agents_launch.trust_workspace", { trust_workspace: v })} />
    </SettingsRow>
  </div>)}</>;
}

export const launchEntries: SettingsEntry[] = ["claude.args", "claude.env", "codex.args", "codex.env", "trust_workspace"].map(key => ({ id: `agents_launch.${key}`, titleKey: `settings.t.${key}`, keywords: ["arguments", "environment", "trust", "tham số", "biến môi trường", "tin cậy", "khởi chạy"] }));
export const contributions: SettingsContribution[] = [];
