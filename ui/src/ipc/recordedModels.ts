import type { AgentModel } from "../bindings/AgentModel";

// S-MD-1: what the core makes of fixtures/protocol/claude-model-controls.jsonl and codex-model-list.jsonl (the
// agent_controls tests check the same rows), for the fake data and the UI tests.

const claudeLevels = ["low", "medium", "high", "xhigh", "max"];

const claude = (value: string, display_name: string, more: Partial<AgentModel> = {}): AgentModel => ({
  value, display_name, supported_efforts: claudeLevels, default_effort: null, is_default: false,
  resolved_model: value, supports_ultracode: true, ...more,
});

export const RECORDED_CLAUDE_MODELS: AgentModel[] = [
  claude("claude-opus-5-5", "Opus 5.5", { is_default: true, aliases: ["opus", "default"], supports_fast: true }),
  claude("claude-fable-5-2", "Fable 5.2", { aliases: ["fable"], supports_fast: true }),
  claude("claude-sonnet-5-5", "Sonnet 5.5", { aliases: ["sonnet"] }),
  claude("claude-haiku-5-5", "Haiku 5.5", { aliases: ["haiku"] }),
  claude("claude-fable-5-1", "Fable 5.1", { older: true }),
  claude("claude-haiku-4-5-20251001", "Haiku 4.5", { older: true, supported_efforts: [], supports_ultracode: false }),
  claude("claude-sonnet-5", "Sonnet 5", { older: true }),
  claude("claude-opus-5", "Opus 5", { older: true, supports_fast: true }),
  claude("claude-fable-5", "Fable 5", { older: true }),
  claude("claude-opus-4-8", "Opus 4.8", { older: true, supports_fast: true }),
  claude("claude-opus-4-7", "Opus 4.7", { older: true }),
  claude("claude-opus-4-6", "Opus 4.6", { older: true, supported_efforts: ["low", "medium", "high", "max"], supports_ultracode: false }),
  claude("claude-sonnet-4-6", "Sonnet 4.6", { older: true, supported_efforts: ["low", "medium", "high", "max"], supports_ultracode: false }),
];

const codex = (value: string, display_name: string, default_effort: string, more: Partial<AgentModel> = {}): AgentModel => ({
  value, display_name, default_effort, is_default: false, supports_fast: true,
  supported_efforts: ["low", "medium", "high", "xhigh", "max", "ultra"], ...more,
});

export const RECORDED_CODEX_MODELS: AgentModel[] = [
  codex("gpt-6.2-sol", "GPT-6.2-Sol", "low", { is_default: true }),
  codex("gpt-6.2-astra", "GPT-6.2-Astra", "low"),
  codex("gpt-6.1-terra", "GPT-6.1 Terra", "low"),
  codex("gpt-6.1-sol", "GPT-6.1-Sol", "low", { older: true }),
  codex("gpt-6-astra", "GPT-6-Astra", "medium", { older: true }),
  codex("gpt-6-sol", "GPT-6-Sol", "medium", { older: true }),
  codex("gpt-6-luna", "GPT-6-Luna", "medium", { supported_efforts: claudeLevels }),
  codex("gpt-5.6-luna", "GPT-5.6-Luna", "medium", { older: true, supported_efforts: claudeLevels }),
];
