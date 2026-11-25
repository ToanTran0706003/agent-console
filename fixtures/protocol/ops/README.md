# Ops protocol fixtures

- `lxss-reg.txt`: synthetic `reg.exe query` output with demo names only. Tests replace
  `@BASE@` with a directory inside their TempDir; no real registry was read.

- `wsl-lv-utf16le.bin`: synthetic, assumption until M14-T01. UTF-16LE without BOM;
  demo distro names only, including a default, stopped, installing and unknown row,
  plus a hidden Docker Desktop row. No real host was queried.

- `netstat-ano.txt`: `netstat.exe -ano` recorded on the development computer on 26/11/2026, listening rows
  only (ports and pids; LAN addresses replaced by 192.0.2.10), plus three synthetic connection rows and one UDP row
  with documentation addresses, which the parser must drop.
