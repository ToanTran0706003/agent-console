import { useEffect, useRef, useState } from "react";
import type { ChatSettings } from "../../../../bindings/ChatSettings";
import { useT, type t } from "../../../../i18n";
import type { DescribedError } from "../../../../ipc/errorText";
import { SETTINGS_BLOCK_DEFAULTS } from "../../../../ipc/seed";
import { useSettings } from "../../../../state/settings";
import { useUi } from "../../../../state/ui";
import { Icon } from "../../../../ui/Icon";
import { Switch } from "../../../../ui/Switch";
import { TextControl, type PreferenceProps } from "../../../../features/settings/controls";
import { NumberField } from "../../../../features/settings/primitives/NumberField";
import { Segmented } from "../../../../features/settings/primitives/Segmented";
import { SettingsGroup } from "../../../../features/settings/primitives/SettingsGroup";
import { SettingsRow } from "../../../../features/settings/primitives/SettingsRow";
import type { SettingsPane } from "../../../../features/settings/registry";
import { useSettingsBlock } from "../../../../features/settings/useSettingsBlock";
import { useSettingsWriteError } from "../../saveSettings";
import "./chat.css";

const defaults = SETTINGS_BLOCK_DEFAULTS.chat;
const startModeLabels = (translate: typeof t) => ({ agents: translate("settings.section.agents"), settings: translate("sidebar.settings") });
const appearance = ({ contrast, font_family, font_size, code_font_size, width }: ChatSettings) => ({ contrast, font_family, font_size, code_font_size, width });

export function ChatSection({ settings, visible }: PreferenceProps) {
  const t = useT();
  const writeError = useSettingsWriteError();
  const [block, setBlock] = useSettingsBlock("chat");
  const [errors, setErrors] = useState<Record<string, string | DescribedError>>({});
  const [contrast, setContrast] = useState(block.contrast);
  const pending = useRef(Promise.resolve(true));
  useEffect(() => setContrast(block.contrast), [block.contrast]);
  // Blur may write just before Reset. Serialize writes and merge against the latest complete block.
  const write = (id: string | string[], patch: Partial<ChatSettings>) => {
    const ids = typeof id === "string" ? [id] : id;
    const report = (error: string | DescribedError) => setErrors(previous => ({ ...previous, ...Object.fromEntries(ids.map(row => [row, error])) }));
    const next = pending.current.then(async () => {
      try {
        await setBlock({ ...(useSettings.getState().settings?.chat ?? defaults), ...patch });
        report("");
        return true;
      } catch (e) { report(writeError(e)); return false; }
    });
    pending.current = next;
    return next;
  };
  const commitContrast = () => {
    if (contrast !== block.contrast) void write("chat.contrast", { contrast });
  };
  const changed = Object.entries(appearance(defaults)).some(([key, value]) => block[key as keyof ChatSettings] !== value);
  return <>
    <SettingsGroup title={t("settings.c.appearance")} action={changed && <button type="button" className="btn btn-ghost btn-sm" onClick={() => void write(["chat.contrast", "chat.font", "chat.size", "chat.codeSize", "chat.width"], appearance(defaults))}>{t("settings.c.reset")}</button>}>
      {visible("chat.contrast") && <SettingsRow id="chat.contrast" label={t("settings.c.contrast")} description={t("settings.c.contrastDescription")} error={errors["chat.contrast"]}>
        <input id="chat.contrast" className="chat-contrast-slider" type="range" min={50} max={150} step={1} value={contrast} onChange={e => setContrast(Number(e.target.value))} onPointerUp={commitContrast} onKeyUp={commitContrast} onBlur={commitContrast} />
        <output className="chat-contrast-value" htmlFor="chat.contrast">{contrast}%</output>
      </SettingsRow>}
      {visible("chat.font") && <SettingsRow id="chat.font" label={t("settings.c.font")} description={t("settings.c.fontDescription")} error={errors["chat.font"]}>
        <TextControl id="chat.font" value={block.font_family} placeholder={t("settings.c.appFont")} save={font_family => write("chat.font", { font_family: font_family.trim() })} />
      </SettingsRow>}
      {visible("chat.size") && <NumberField id="chat.size" label={t("settings.c.size")} description={t("settings.c.sizeDescription")} error={errors["chat.size"]} value={block.font_size} min={12} max={20} integer suffix={t("settings.c.px")} onChange={font_size => void write("chat.size", { font_size })} />}
      {visible("chat.codeSize") && <NumberField id="chat.codeSize" label={t("settings.c.codeSize")} description={t("settings.c.codeSizeDescription")} error={errors["chat.codeSize"]} value={block.code_font_size} min={10} max={18} integer suffix={t("settings.c.px")} onChange={code_font_size => void write("chat.codeSize", { code_font_size })} />}
      {visible("chat.width") && <SettingsRow id="chat.width" label={t("settings.c.width")} description={t("settings.c.widthDescription")} error={errors["chat.width"]}>
        <Segmented label={t("settings.c.width")} value={block.width} options={(["comfortable", "wide", "full"] as const).map(value => ({ value, label: t(`settings.c.${value}`) }))} onChange={width => void write("chat.width", { width })} />
      </SettingsRow>}
    </SettingsGroup>
    <SettingsGroup title={t("settings.c.sending")}>
      {(["enter_queues", "scroll_on_send"] as const).map(key => visible(`chat.${key}`) && <SettingsRow key={key} id={`chat.${key}`} label={t(`settings.c.${key}`)} description={t(`settings.c.${key}Description`)} error={errors[`chat.${key}`]}>
        <Switch id={`chat.${key}`} checked={block[key]} onCheckedChange={checked => void write(`chat.${key}`, { [key]: checked })} />
      </SettingsRow>)}
    </SettingsGroup>
    <SettingsGroup title={t("settings.c.transcript")}>
      {(["mark_new", "turn_diffs"] as const).map(key => visible(`chat.${key}`) && <SettingsRow key={key} id={`chat.${key}`} label={t(`settings.c.${key}`)} description={t(`settings.c.${key}Description`)} error={errors[`chat.${key}`]}>
        <Switch id={`chat.${key}`} checked={block[key]} onCheckedChange={checked => void write(`chat.${key}`, { [key]: checked })} />
      </SettingsRow>)}
    </SettingsGroup>
    <SettingsGroup>
      {visible("chat.startModes") && <SettingsRow id="chat.startModes" label={t("settings.c.startModes")} description={t("settings.c.startModesDescription", startModeLabels(t))}>
        <div className="chat-start-modes">
          {(["claude", "codex"] as const).map(agent => {
            const mode = settings[`${agent}_defaults`].permission_mode;
            return <span key={agent} className={mode === "bypass" ? "mode-bypass" : undefined}>
              {mode === "bypass" && <Icon name="alert" size={14} />}{t(`agent.${agent}`)}: {t(`mode.${mode}`)}
            </span>;
          })}
          <button type="button" className="btn btn-outline btn-sm" onClick={() => useUi.getState().openSettingsTarget({ pane: "agents", sectionId: "agents.claude.mode" })}>{t("settings.c.changeInAgents", startModeLabels(t))}</button>
        </div>
      </SettingsRow>}
    </SettingsGroup>
  </>;
}

export const pane = {
  id: "chat", group: "agents", icon: "chat", order: 2,
  titleKey: "settings.look14.chat", descKey: "settings.c.description",
  entries: [
    { id: "chat.contrast", titleKey: "settings.c.contrast", descKey: "settings.c.contrastDescription", keywords: ["contrast", "brightness", "tương phản"] },
    { id: "chat.font", titleKey: "settings.c.font", descKey: "settings.c.fontDescription", keywords: ["font family", "phông chữ"] },
    { id: "chat.size", titleKey: "settings.c.size", descKey: "settings.c.sizeDescription", keywords: ["text size", "cỡ chữ"] },
    { id: "chat.codeSize", titleKey: "settings.c.codeSize", descKey: "settings.c.codeSizeDescription", keywords: ["code text size", "cỡ chữ mã"] },
    { id: "chat.width", titleKey: "settings.c.width", descKey: "settings.c.widthDescription", keywords: ["width", "comfortable wide full", "chiều rộng"] },
    { id: "chat.enter_queues", titleKey: "settings.c.enter_queues", descKey: "settings.c.enter_queuesDescription", keywords: ["enter queue steer", "xếp hàng", "chen vào lượt"] },
    { id: "chat.scroll_on_send", titleKey: "settings.c.scroll_on_send", descKey: "settings.c.scroll_on_sendDescription", keywords: ["scroll send latest", "cuộn khi gửi"] },
    { id: "chat.mark_new", titleKey: "settings.c.mark_new", descKey: "settings.c.mark_newDescription", keywords: ["new line unread divider", "vạch mới", "chưa đọc"] },
    { id: "chat.turn_diffs", titleKey: "settings.c.turn_diffs", descKey: "settings.c.turn_diffsDescription", keywords: ["turn diff summary", "tóm tắt thay đổi"] },
    { id: "chat.startModes", titleKey: "settings.c.startModes", descKey: "settings.c.startModesDescription", descParams: startModeLabels, keywords: ["permission", "mode", "start", "quyền", "chế độ", "khởi động"] },
  ],
  Component: ChatSection,
} satisfies SettingsPane;
