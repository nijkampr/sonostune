**What this changes and why**


**How you tested it**

- [ ] `cargo test --all-features` passes
- [ ] `cargo clippy --all-features --all-targets -- -D warnings` is clean
- [ ] Tried on a real speaker (say which one), or explain why that wasn't needed

If this touches the measurement: it must still put volume, Trueplay and the source back on every way out (finished, stopped, failed). Add a test if you add a way out.
