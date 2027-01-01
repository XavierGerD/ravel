# Building and testing Ravel

- Build and test with cargo as it is: no `CARGO_INCREMENTAL=0`, `RUSTFLAGS`, `CARGO_PROFILE_*` or other settings of
  your own on the command line. A build with other settings is a second copy of the crates beside the first, in the
  same target/ (incremental off: every crate and test built again, some gigabytes), not a smaller one.
- Short of disk: say so, and leave cleaning target/ to the user (`cargo clean`); don't build some other way.
- The tests: `.venv/bin/python tests/run.py` (what changed since they last passed), or `cargo test` in a crate's folder.
