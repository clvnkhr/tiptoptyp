BLOOD ?= $(if $(wildcard .toolchain/bin/blood),.toolchain/bin/blood,blood)
ifneq ($(wildcard /opt/homebrew/opt/llvm/bin/clang),)
BLOOD_CC ?= $(CURDIR)/native/clang.sh
export BLOOD_CC
endif
ifeq ($(shell uname -s),Darwin)
ifneq ($(wildcard /Applications/Xcode.app/Contents/Developer),)
DEVELOPER_DIR ?= /Applications/Xcode.app/Contents/Developer
export DEVELOPER_DIR
endif
endif

.PHONY: all dev run check test fixtures writing services ltex
all: out/tiptoptyp out/ttt

out/ttt: out/tiptoptyp
	cp $< $@.new
	mv -f $@.new $@

out:
	mkdir -p $@

out/tiptoptyp: $(wildcard *.blood native/*) package.lock Makefile | out
	$(BLOOD) build --release -o $@

ltex: | out
	sh services/ltex.sh prepare

services writing:
	npm ci --prefix services --ignore-scripts --no-fund --no-audit

dev: | out
	$(BLOOD) build --dev -o out/tiptoptyp-dev

fixtures: | out
	BLOOD_CC="$(CURDIR)/tests/clang-fixtures.sh" $(BLOOD) build --dev -o out/ttt-fixtures
	@strings out/ttt-fixtures | grep -q 'TTT_GITHUB_FIXTURE' || { echo "Test-only provider missing"; exit 1; }
	@strings out/ttt-fixtures | grep -q 'TTT_CITATION_FIXTURE' || { echo "Test-only citation transport missing"; exit 1; }

run: dev
	out/tiptoptyp-dev $(ARGS)

check:
	$(BLOOD) check
	$(BLOOD) lint

test: check
	$(BLOOD) test
