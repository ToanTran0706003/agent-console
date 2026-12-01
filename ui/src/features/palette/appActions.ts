import type { t as Translate } from "../../i18n";

// S-SH-8 (M20-T28): the one list of the application's actions that the palette and the ··· menu read. RED stage: empty.
export type AppAction = {
  id: string;
  title: string;
  run(): void;
};

export function appActions(_t: typeof Translate): AppAction[] {
  return [];
}
