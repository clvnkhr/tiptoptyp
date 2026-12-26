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

.PHONY: all dev run check test
all: out/tiptoptyp out/ttt

out/ttt: out/tiptoptyp
	cp $< $@.new
	mv -f $@.new $@

out:
	mkdir -p $@

out/tiptoptyp: $(wildcard *.blood native/*) package.lock Makefile | out
	$(BLOOD) build --release -o $@

dev: | out
	$(BLOOD) build --dev -o out/tiptoptyp-dev

run: dev
	out/tiptoptyp-dev $(ARGS)

check:
	$(BLOOD) check
	$(BLOOD) lint

test: check
	$(BLOOD) test
