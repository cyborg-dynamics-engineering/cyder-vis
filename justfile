set windows-shell := ["cmd.exe", "/c"]

default: run

# Start a development build.
run:
    cargo run --locked

build:
    cargo build --locked

release:
    cargo build --release --locked

test:
    cargo test --locked --all-targets

check:
    cargo fmt --all -- --check
    cargo clippy --locked --all-targets -- -D warnings
