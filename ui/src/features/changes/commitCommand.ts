/**
 * The PowerShell command that makes the same commit as the Commit button: a single-quoted literal (nothing inside
 * is expanded, so `$`, backticks and double quotes survive), every `'` doubled, newlines kept as they are.
 * Mirror of `commit_command_text` in `crates/ac-core/src/git/diff.rs`; both sides are tested on the same cases.
 */
export function commitCommandText(message: string): string {
  return `git commit -m '${message.replaceAll("'", "''")}'`;
}
