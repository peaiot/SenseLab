CC ?= cc
CFLAGS ?= -O2
FLAGS = -std=c17 -Wall -Wextra -Werror -Wpedantic -Icommon/include -Iclients/sdk/include
SOURCES := $(wildcard common/src/*.c) clients/sdk/replay.c clients/sdk/protocol.c
HEADERS := $(wildcard common/include/senselab/*.h clients/sdk/include/senselab/*.h)
OBJECTS := $(SOURCES:%.c=build/%.o)
CARGO_FLAGS := --locked --manifest-path clients/cli/Cargo.toml --target-dir clients/cli/target
BIN := clients/cli/target/release/senselab
.PHONY: all sdk cli check test-core test-cli test-sim compile-kb install-cli cli-bundle

all: sdk cli
sdk: build/libsenselab.a

build/%.o: %.c $(HEADERS)
	@mkdir -p $(dir $@)
	$(CC) $(CFLAGS) $(FLAGS) -c $< -o $@

build/libsenselab.a: $(OBJECTS) Makefile
	$(RM) $@
	$(AR) rcs $@ $(OBJECTS)

test-core: build/libsenselab.a
	$(CC) $(CFLAGS) $(FLAGS) tests/core/*.c $< -lm -o build/test-core
	build/test-core

cli:
	cargo build $(CARGO_FLAGS) --release

test-cli:
	cargo test $(CARGO_FLAGS)

compile-kb:
	python3 tools/compile_profile.py --out build/packages

test-sim: cli compile-kb
	python3 -m unittest discover -s tests -p 'test_public.py' -v
	python3 -m unittest discover -s tests -p 'test_mcp_lab.py' -v
	python3 -m unittest discover -s tests -p 'test_meter.py' -v
	python3 -m unittest discover -s tests -p 'test_instruments.py' -v

check: test-core test-cli test-sim

install-cli:
	sh clients/cli/install.sh

cli-bundle:
	python3 tools/bundle_cli.py

.PHONY: test-install
# Run against the archive produced for this host (including native Linux musl).
test-install:
	python3 -m unittest discover -s tests -p 'test_release.py' -v
