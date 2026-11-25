import { t } from "../i18n";
import { describeError } from "../ipc/errorText";
import { flash } from "./flash";

/** Put text on the clipboard and show the result in the app's feedback stack. */
export function copy(text: string, done: string): void {
  if (!navigator.clipboard) {
    flash(t("common.clipboardUnavailable"));
    return;
  }
  navigator.clipboard.writeText(text).then(
    () => flash(done),
    e => flash(describeError(e)),
  );
}
