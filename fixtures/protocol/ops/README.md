# Ops protocol fixtures

- `lxss-reg.txt`: synthetic `reg.exe query` output with demo names only. Tests replace
  `@BASE@` with a directory inside their TempDir; no real registry was read.

- `wsl-lv-utf16le.bin`: synthetic, assumption until M14-T01. UTF-16LE without BOM;
  demo distro names only, including a default, stopped, installing and unknown row,
  plus a hidden Docker Desktop row. No real host was queried.
