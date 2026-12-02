# Publication integration verification

Publication base: `32b239d407aa0f35e6b7b485c0f7d79360b5577e`. Research comparison remains pinned to Termplex `6343fa613ba896f1443e2416b857a119e5cc92f1` and Orca `5c723d9c7a6fa450a5903b1e208f5f2cf89199fe`.

`npm run check` on the isolated publication branch with the research folder present: **exit0**. Node script/version/traceability gates, cargo fmt, workspace clippy `-D warnings`, Rust workspace tests (2,610passed/0failed/33ignored across81result blocks), UI typecheck and Vitest341files/4,077tests all passed. Environment: Windows NT10.0.26200;Git2.54.0;Node26.3.0/npm11.16.0;cargo1.96.1;AC_LIVE=0;Git Bash bin inPATH;fixture TEMP/TMP/TMPDIR outside checkout.

The extra UI test relative to the research pin is from the existing Details CSS fix on main. No product code/dependency changes are part of the research commit. Final publication hygiene/evidence notes were then added;they do not change the app or the checked spec/traceability inputs.

All published Python builders parsed. Rebuilt comparison/reports/FINAL/HTML from the sanitized publication in another disposable folder:359identical OC-ID/status/decision/query tuples;HTML **byte-identical**,SHA256 `2f856fbf05070f5fa6ef5b099c809e4fc49d746b744402a752df38066c60548a`. Exact HTML also passed offline Edge visual/keyboard/filter/navigation checks at1440/390andprint208pages;see publication_html_verification.md. Artifact validator covers local links,pins,source bounds,query IDs,decision coverage,home/token patterns and generatedmanifest.

Raw logs remain local. Real provider CLI,installed Windows runtime,Orca tests/build/runtime and fresh comparative performance benchmarks were not run. Future remote CI status is available on the GitHub PR/main commit and is separate from this local result.
