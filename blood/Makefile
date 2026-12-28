BLOOD ?= $(if $(wildcard .toolchain/bin/blood),.toolchain/bin/blood,blood)
ifneq ($(wildcard /opt/homebrew/opt/llvm/bin/clang),)
BLOOD_CC ?= $(CURDIR)/native/clang.sh
export BLOOD_CC
# Always let the driver resolve SDK libraries and substitute the static
# Zstandard archive, including on an uncached developer or fixture link.
export BLOOD_DIRECT_LD = 0
endif
ifeq ($(shell uname -s),Darwin)
ifneq ($(wildcard /Applications/Xcode.app/Contents/Developer),)
DEVELOPER_DIR ?= /Applications/Xcode.app/Contents/Developer
export DEVELOPER_DIR
endif
endif

.PHONY: all dev run check test fixtures writing services ltex prepare-ui window-frame window-input mouse-tools preview-app standalone universal-app intel
MAC_BLOOD = $(if $(findstring /,$(BLOOD)),$(abspath $(BLOOD)),$(BLOOD))
MAC_BUILD = cd out/mac-ui && "$(MAC_BLOOD)" build tiptoptyp.main
all: out/tiptoptyp out/ttt

out/ttt: out/tiptoptyp
	cp $< $@.new
	mv -f $@.new $@

out:
	mkdir -p $@

prepare-ui: | out
	$(BLOOD) pkg fetch --offline
	python3 patches/workspace.py

out/tiptoptyp: $(wildcard *.blood native/* patches/*) package.lock Makefile | prepare-ui
	$(MAC_BUILD) --release -o ../tiptoptyp

# Only build the input adapters. Foreground journeys require explicit opt-in.
mouse-tools: out/tab-mouse out/desktop-ui-driver
out/tab-mouse: tests/tab_mouse.swift
out/desktop-ui-driver: ../scripts/desktop-ui-driver.swift
out/tab-mouse out/desktop-ui-driver: | out
	xcrun swiftc -module-cache-path "$(abspath out/swift-modules)" $< -o $@

window-frame: out/window-frame
window-input: out/window-input
out/window-input: tests/window_input.m
out/window-frame: tests/window_frame.m
out/window-input out/window-frame: package.lock patches/ui-clear.patch | prepare-ui
	xcrun clang -std=c23 -Wall -Wextra -Werror -fobjc-arc -Iout/mac-ui/pkg/ui/mac $(filter %.m,$^) \
	    out/mac-ui/pkg/ui/mac/metal_mac.m out/mac-ui/pkg/ui/mac/a11y_mac.m \
	    -framework Cocoa -framework Metal -framework QuartzCore -framework CoreText -framework ImageIO \
	    -framework UniformTypeIdentifiers -framework Carbon -framework CoreVideo -framework IOSurface -o $@

preview-app: out/ttt
	python3 preview_app.py

standalone: out/ttt
	python3 -B standalone.py $(if $(NODE_BINARY),--node "$(NODE_BINARY)")

INTEL_ZSTD_PREFIX ?= $(CURDIR)/out/intel-zstd
INTEL_NODE_BINARY ?= $(CURDIR)/out/node-v25.0.0-darwin-x64/bin/node

intel: out/ttt-intel

out/ttt-intel: $(wildcard *.blood native/* patches/*) package.lock Makefile | prepare-ui
	@if [ ! -f "$(INTEL_ZSTD_PREFIX)/lib/libzstd.a" ]; then \
		sh native/intel-zstd.sh "$(INTEL_ZSTD_SRC)" "$(INTEL_ZSTD_PREFIX)"; \
	fi
	/usr/bin/lipo "$(INTEL_ZSTD_PREFIX)/lib/libzstd.a" -verify_arch x86_64
	cd out/mac-ui && ZSTD_PREFIX="$(INTEL_ZSTD_PREFIX)" "$(MAC_BLOOD)" build tiptoptyp.main --release --target x86_64-apple-darwin -o ../ttt-intel

universal-app: out/ttt out/ttt-intel
	python3 -B standalone.py $(if $(NODE_BINARY),--node "$(NODE_BINARY)") --intel-binary out/ttt-intel --intel-node "$(INTEL_NODE_BINARY)"

ltex: | out
	sh services/ltex.sh prepare

services writing:
	npm ci --prefix services --ignore-scripts --no-fund --no-audit

dev: prepare-ui
	$(MAC_BUILD) --dev -o ../tiptoptyp-dev

fixtures: prepare-ui
	cd out/mac-ui && BLOOD_CC="$(CURDIR)/tests/clang-fixtures.sh" "$(MAC_BLOOD)" build tiptoptyp.main --dev -o ../ttt-fixtures
	@strings out/ttt-fixtures | grep -q 'TTT_GITHUB_FIXTURE' || { echo "Test-only provider missing"; exit 1; }
	@strings out/ttt-fixtures | grep -q 'TTT_CITATION_FIXTURE' || { echo "Test-only citation transport missing"; exit 1; }

run: dev
	out/tiptoptyp-dev $(ARGS)

check:
	$(BLOOD) check
	$(BLOOD) lint

test: check
	$(BLOOD) test
