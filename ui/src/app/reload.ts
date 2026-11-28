import { flushDrafts } from "../state/unsent";

export function reloadWindow(reload = () => location.reload()): void {
  flushDrafts();
  reload();
}
