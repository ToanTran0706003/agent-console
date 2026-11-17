/**
 * What the Smart tab makes of the text (S-CW-3): an existing branch is checked out, a match of the project's ticket
 * pattern becomes the name, anything else is the name. Empty text decides nothing: the core picks a creature name.
 */
export function resolveSmart(text: string, branches: string[], ticketPattern: string | null): { name?: string; branch?: string } {
  const typed = text.trim();
  if (typed === "") return {};
  if (branches.includes(typed)) return { branch: typed };
  if (ticketPattern) {
    try {
      const found = new RegExp(ticketPattern).exec(typed);
      if (found) return { name: found[0] };
    } catch {
      // a pattern that does not compile matches nothing
    }
  }
  return { name: typed };
}

/** The branch a worktree starts from unless the user picks another: `develop` when the repo has it, else its default branch. */
export function defaultBase(branches: string[], defaultBranch: string): string {
  return branches.includes("develop") ? "develop" : defaultBranch;
}
