import { flushDrafts } from "../state/unsent";

export async function reloadWindow(reload = () => location.reload()): Promise<void> {
  if (await flushDrafts()) reload();
}
