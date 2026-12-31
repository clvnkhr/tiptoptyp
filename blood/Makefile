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

.DELETE_ON_ERROR:
.PHONY: all dev run check test fixtures writing services ltex prepare-ui mac-tools intel-tools window-frame window-input mouse-tools native-scroll-test preview-app dev-app standalone universal-app intel
MAC_BLOOD = $(if $(findstring /,$(BLOOD)),$(abspath $(BLOOD)),$(BLOOD))
MAC_MIN := $(shell cat native/macos.version)
export ZSTD_SRC INTEL_ZSTD_SRC INTEL_ZSTD_PREFIX ZSTD_PREFIX
MAC_BUILD = zstd="$$(python3 -B deployment.py --zstd $(1))" && cd out/mac-ui && \
    ZSTD_PREFIX="$$zstd" MACOSX_DEPLOYMENT_TARGET="$(MAC_MIN)" $(2) "$(MAC_BLOOD)" \
    build tiptoptyp.main --target $(if $(filter arm64,$(1)),macos-arm64,macos-x64)
all: out/tiptoptyp out/ttt

# Keep Foundation Models weakly linked on Apple silicon. Intel uses the
# ordinary non-Apple providers. Fixture builds use a separate test object.
APPLE_SWIFT = xcrun swiftc -parse-as-library -target arm64-apple-macos$(MAC_MIN) \
    -module-cache-path "$(CURDIR)/out/swift-modules" -O -whole-module-optimization \
    -module-name TiptoptypApple -emit-objc-header-path "$(@D)/TTAppleModel.h" \
    -emit-object $(filter %.swift,$^) -o "$@"
out/apple/AppleModel.o: native/AppleModel.swift native/macos.version Makefile
	mkdir -p $(@D)
	$(APPLE_SWIFT)
out/apple-fixture/AppleModel.o: native/AppleModel.swift tests/AppleFixture.swift native/macos.version Makefile
	mkdir -p $(@D)
	$(APPLE_SWIFT) -DTTT_APPLE_FIXTURE

out/tiptoptyp dev test: export TTT_APPLE_DIR := $(CURDIR)/out/apple
out/tiptoptyp dev test: out/apple/AppleModel.o
fixtures: export TTT_APPLE_DIR := $(CURDIR)/out/apple-fixture
fixtures: out/apple-fixture/AppleModel.o

out/ttt: out/tiptoptyp
	cp $< $@.new
	mv -f $@.new $@

out:
	mkdir -p $@

prepare-ui: | out
	$(BLOOD) pkg fetch --offline
	python3 -B patches/workspace.py

mac-tools: | out
	python3 -B mac_tools.py arm64 $(if $(OFFLINE),--offline)

intel-tools: | out
	python3 -B mac_tools.py x86_64 $(if $(OFFLINE),--offline)

out/tiptoptyp: $(wildcard *.blood native/* patches/*) package.lock deployment.py mac-tools.json mac_tools.py Makefile | prepare-ui mac-tools
	$(call MAC_BUILD,arm64) --release -o ../tiptoptyp
	python3 -B deployment.py --check $@ arm64

# Only build the input adapters. Foreground journeys require explicit opt-in.
mouse-tools: out/tab-mouse out/desktop-ui-driver
native-scroll-test: out/native-scroll-test
	out/native-scroll-test
out/native-scroll-test: tests/native_scroll.m
out/tab-mouse: tests/tab_mouse.swift
out/desktop-ui-driver: ../scripts/desktop-ui-driver.swift
out/tab-mouse out/desktop-ui-driver: | out
	xcrun swiftc -module-cache-path "$(abspath out/swift-modules)" $< -o $@

window-frame: out/window-frame
window-input: out/window-input
out/window-input: tests/window_input.m
out/window-frame: tests/window_frame.m
out/window-input out/window-frame out/native-scroll-test: package.lock $(wildcard patches/ui-*.patch) | prepare-ui
	xcrun clang -std=c23 -Wall -Wextra -Werror -fobjc-arc -Iout/mac-ui/pkg/ui/mac $(filter %.m,$^) \
	    out/mac-ui/pkg/ui/mac/metal_mac.m out/mac-ui/pkg/ui/mac/a11y_mac.m \
	    -framework Cocoa -framework Metal -framework QuartzCore -framework CoreText -framework ImageIO \
	    -framework UniformTypeIdentifiers -framework Carbon -framework CoreVideo -framework IOSurface -o $@

preview-app: out/ttt
	python3 -B preview_app.py

dev-app: out/ttt
	python3 -B standalone.py --development $(if $(NODE_BINARY),--node "$(NODE_BINARY)")

standalone: out/ttt
	python3 -B standalone.py $(if $(NODE_BINARY),--node "$(NODE_BINARY)")

intel: out/ttt-intel

out/ttt-intel: $(wildcard *.blood native/* patches/*) package.lock deployment.py mac-tools.json mac_tools.py Makefile | prepare-ui intel-tools
	$(call MAC_BUILD,x86_64) --release -o ../ttt-intel
	python3 -B deployment.py --check $@ x86_64

universal-app: out/ttt out/ttt-intel
	python3 -B standalone.py $(if $(NODE_BINARY),--node "$(NODE_BINARY)") --intel-binary out/ttt-intel $(if $(INTEL_NODE_BINARY),--intel-node "$(INTEL_NODE_BINARY)")

ltex: | out
	sh services/ltex.sh prepare

services writing:
	npm ci --prefix services --ignore-scripts --no-fund --no-audit

dev: prepare-ui mac-tools
	$(call MAC_BUILD,arm64) --dev -o ../tiptoptyp-dev
	python3 -B deployment.py --check out/tiptoptyp-dev arm64

fixtures: prepare-ui mac-tools
	$(call MAC_BUILD,arm64,BLOOD_CC="$(CURDIR)/tests/clang-fixtures.sh") --dev -o ../ttt-fixtures
	python3 -B deployment.py --check out/ttt-fixtures arm64
	@strings out/ttt-fixtures | grep -q 'TTT_GITHUB_FIXTURE' || { echo "Test-only provider missing"; exit 1; }
	@strings out/ttt-fixtures | grep -q 'TTT_CITATION_FIXTURE' || { echo "Test-only citation transport missing"; exit 1; }
	@strings out/ttt-fixtures | grep -q 'TTT_APPLE_FIXTURE_STATUS' || { echo "Test-only Apple model missing"; exit 1; }
	@strings out/ttt-fixtures | grep -q 'TTT_AI_FIXTURE_PORT' || { echo "Test-only model transport missing"; exit 1; }

run: dev
	out/tiptoptyp-dev $(ARGS)

# Check against the exact UI sources used by both release and dev. Restrict
# lint and test discovery to Tiptoptyp, excluding third-party package tests.
check: prepare-ui
	cd out/mac-ui && "$(MAC_BLOOD)" check
	cd out/mac-ui && "$(MAC_BLOOD)" lint app/*.blood

test: check
	zstd="$$(python3 -B deployment.py --zstd arm64)" && cd out/mac-ui && \
	    ZSTD_PREFIX="$$zstd" MACOSX_DEPLOYMENT_TARGET="$(MAC_MIN)" "$(MAC_BLOOD)" test tiptoptyp
