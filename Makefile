.PHONY: check fmt compile lint test test-no-mcp docs guides msrv bench

check: fmt compile lint test test-no-mcp docs

fmt:
	cargo fmt --all -- --check

compile:
	cargo check --workspace --all-targets --all-features --locked

lint:
	cargo clippy --workspace --all-targets --all-features --locked -- -D warnings

test:
	cargo test --workspace --all-features --locked

test-no-mcp:
	cargo test --locked -p codelens --no-default-features

docs: guides
	RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features --locked

guides:
	bash scripts/check-guides.sh

msrv:
	rustup run 1.88 cargo check --workspace --all-targets --locked

bench:
	cargo bench --locked -p codelens-core --bench counting --bench workflows
