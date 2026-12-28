CARGO ?= cargo
JOBS ?= 2
COVERAGE_PROFILE ?= full
FUZZ_SECONDS ?= 60
FUZZ_SEED ?= 1
BASE ?= origin/main
.DEFAULT_GOAL := all
.PHONY: all help install hooks precommit fmt spacing scripts clippy check test doctest doc \
        audit coverage footprint build release record fuzz metrics gate

all: build
	$(MAKE) install

help:
	@printf '%s\n' 'Keela development targets:'
	@printf '%s\n' '  all       Build the workspace, then install the CLI (default)'
	@printf '%s\n' '  install   Install keela, and the runtime that keela build needs'
	@printf '%s\n' '  hooks     Install Lefthook git hooks'
	@printf '%s\n' '  precommit Fast gate on changes since BASE: format, spacing, Clippy, tests'
	@printf '%s\n' '  fmt       Check Rust and Python formatting and spacing'
	@printf '%s\n' '  spacing   Apply code block spacing'
	@printf '%s\n' '  scripts   Check scripts and Markdown links, then run script tests'
	@printf '%s\n' '  clippy    Run Clippy with warnings denied'
	@printf '%s\n' '  check     Type-check the workspace'
	@printf '%s\n' '  test      Run all workspace tests without stopping at the first failure'
	@printf '%s\n' '  doctest   Run the examples in the documentation, which coverage leaves out'
	@printf '%s\n' '  doc       Build the documentation with warnings denied'
	@printf '%s\n' '  audit     Check dependencies for advisories, licenses, and sources'
	@printf '%s\n' '  coverage  Run all package tests and coverage gates, then summarize failures'
	@printf '%s\n' '  footprint Measure the size and startup of an executable Keela builds'
	@printf '%s\n' '  build     Build the debug workspace'
	@printf '%s\n' '  release   Build optimized binaries'
	@printf '%s\n' '  record    Store what the plugins say and do again: the table of features, and whole setups'
	@printf '%s\n' '  fuzz      Search for source that breaks Keela (FUZZ_SECONDS, FUZZ_SEED)'
	@printf '%s\n' '  metrics   Report source and test counts'
	@printf '%s\n' '  gate      Run the complete local quality gate on this machine'

install:
	$(CARGO) install --path keela --locked --force
	$(CARGO) install --path keela-host --bin keela-runtime --profile runtime --locked --force

hooks:
	lefthook install

fmt:
	$(CARGO) fmt --all --check
	bash keela-scripts/spacing.sh --check

spacing:
	bash keela-scripts/spacing.sh

scripts:
	@for script in keela-scripts/*.sh; do bash -n "$$script" || exit 1; done
	sh -n install.sh
	python3 -B keela-scripts/links.py
	python3 -B -m unittest discover -s keela-scripts/tests -p '*.py'

clippy:
	CARGO_BUILD_JOBS=$(JOBS) $(CARGO) clippy --workspace --all-targets --locked -- -D warnings

check:
	CARGO_BUILD_JOBS=$(JOBS) $(CARGO) check --workspace --locked

test:
	CARGO_BUILD_JOBS=$(JOBS) $(CARGO) test --workspace --no-fail-fast --locked

doctest:
	CARGO_BUILD_JOBS=$(JOBS) $(CARGO) test --workspace --doc --locked

doc:
	CARGO_BUILD_JOBS=$(JOBS) RUSTDOCFLAGS='-D warnings' $(CARGO) doc --workspace --no-deps --locked

audit:
	$(CARGO) deny check

coverage:
	CARGO_BUILD_JOBS=$(JOBS) bash keela-scripts/coverage.sh "$(COVERAGE_PROFILE)"

footprint:
	CARGO_BUILD_JOBS=$(JOBS) python3 -B keela-scripts/footprint.py

build:
	CARGO_BUILD_JOBS=$(JOBS) $(CARGO) build --workspace --locked

release:
	CARGO_BUILD_JOBS=$(JOBS) $(CARGO) build --workspace --release --locked

# The coverage tests compare with this, so the gate fails when it is out of date.
record:
	CARGO_BUILD_JOBS=$(JOBS) $(CARGO) build --workspace --bins --locked
	CARGO_BUILD_JOBS=$(JOBS) KEELA_NEEDS_PLUGIN=1 KEELA_RECORD=1 $(CARGO) test -p keela --test recorded --locked

fuzz:
	CARGO_BUILD_JOBS=$(JOBS) bash keela-scripts/fuzz.sh $(FUZZ_SECONDS) $(FUZZ_SEED)

metrics:
	bash keela-scripts/metrics.sh

precommit:
	CARGO_BUILD_JOBS=$(JOBS) bash keela-scripts/precommit.sh $(BASE)

gate: fmt scripts clippy doctest doc audit coverage footprint build metrics
