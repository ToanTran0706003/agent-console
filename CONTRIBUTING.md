# Contributing to Termplex

Thanks for helping. Bug reports, ideas and pull requests are welcome, in English or Vietnamese.

## Before you start

- **Bugs and ideas:** open an issue with its form. Search first; it may already be there.
- **Security problems:** do not open an issue. See [SECURITY.md](SECURITY.md).
- **Pull requests:** for anything bigger than a small fix, open an issue first, so we agree on the approach before
  you spend time on it.

## Build and test

Install the tools listed in [Build from source](README.md#build-from-source), then:

```bash
npm ci
npm --prefix ui ci
npm run check             # format, clippy, Rust tests, typecheck and UI tests; CI runs the same command
npm --prefix ui run dev   # the UI alone in a browser, on fake data: the quickest way to work on screens
```

## Rules the code follows

[AGENTS.md](AGENTS.md) has the full rules. They are written for coding agents, and they apply to people too. The
ones that matter most:

- **Tests first.** Write the failing test, see it fail for the stated reason, then write the code.
- **Words.** Every user-visible string goes through `t()`, with keys in both `ui/src/i18n/vi.ts` and
  `ui/src/i18n/en.ts`.
- **Types that cross IPC** are defined once in Rust. `ui/src/bindings/` is generated; never edit it by hand.
- **No new dependency** unless `docs/architecture/ARCHITECTURE.md` §1 lists it. Ask in the issue first.
- **Windows is the target.** Use `PathBuf`; never join paths as strings.
- **No machine-specific paths, user names or emails** in any file. `npm run check` fails on them.

## Commits and pull requests

- Commit messages start with `feat(…)`, `fix(…)`, `test(…)` or `docs(…)`, then say what changed.
- One change per pull request. Fill in the template.
- For UI changes, attach screenshots in dark and light.

## License

By contributing, you agree that your contributions are released under the [MIT License](LICENSE).
