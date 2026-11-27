import type { Api } from "../../ipc/api";

export const SENDING_LABEL_AFTER_MS = 300;
export const SEND_DEADLINE_MS = 30_000;

export async function deliver(_api: Api, _sessionId: string): Promise<void> {}
