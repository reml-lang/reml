# Makefile for Reml Runtime (Phase 1)
#
# Build targets:
#   make runtime     - Build the runtime library (libreml_runtime.a)
#   make test        - Build and run the tests
#   make clean       - Remove build artifacts
#   make install     - Install the runtime (not implemented)

# ========== Variables ==========

CC = clang
AR = ar
RANLIB =
CFLAGS = -Wall -Wextra -std=c11 -O2 -g -DREML_RUNTIME_USE_PCRE2
LDFLAGS =
INCLUDES = -Iinclude
CROSS ?= 0
CROSS_PREFIX ?= x86_64-unknown-linux-gnu
CROSS_SYSROOT ?=
PCRE2_PREFIX ?=
PCRE2_LIB ?= pcre2-8
MACOS_ARCH ?=

ifeq ($(CROSS),1)
CC = $(CROSS_PREFIX)-clang
CFLAGS += --target=$(CROSS_PREFIX)
LDFLAGS += --target=$(CROSS_PREFIX)

AR_CANDIDATE := $(shell command -v $(CROSS_PREFIX)-ar 2>/dev/null)
ifeq ($(strip $(AR_CANDIDATE)),)
AR = llvm-ar
else
AR = $(CROSS_PREFIX)-ar
endif

RANLIB ?= ranlib
RANLIB_CANDIDATE := $(shell command -v $(CROSS_PREFIX)-ranlib 2>/dev/null)
ifneq ($(strip $(RANLIB_CANDIDATE)),)
RANLIB = $(CROSS_PREFIX)-ranlib
endif

ifneq ($(strip $(CROSS_SYSROOT)),)
CFLAGS += --sysroot=$(CROSS_SYSROOT)
LDFLAGS += --sysroot=$(CROSS_SYSROOT)
endif
endif

ifneq ($(strip $(PCRE2_PREFIX)),)
CFLAGS += -I$(PCRE2_PREFIX)/include
LDFLAGS += -L$(PCRE2_PREFIX)/lib
endif
ifneq ($(strip $(REML_RUNTIME_IO_HOOK_STRICT)),)
CFLAGS += -DREML_RUNTIME_IO_HOOK_STRICT
endif
LDFLAGS += -l$(PCRE2_LIB)

# Configure platform-specific flags and the macOS SDK path when available.
UNAME_S := $(shell uname -s)
ifeq ($(UNAME_S),Linux)
# In strict C11 mode, glibc hides declarations such as strnlen, lstat, and mkstemp.
# Apply the same CFLAGS to the runtime and the POSIX API tests.
CFLAGS += -D_POSIX_C_SOURCE=200809L -fPIC -pthread
LDFLAGS += -lm -ldl -pthread
endif
ifeq ($(UNAME_S),Darwin)
ifneq ($(strip $(MACOS_ARCH)),)
CFLAGS += -arch $(MACOS_ARCH)
LDFLAGS += -arch $(MACOS_ARCH)
endif
SDK_PATH := $(shell xcrun --show-sdk-path 2>/dev/null)
ifneq ($(SDK_PATH),)
CFLAGS += -isysroot $(SDK_PATH)
LDFLAGS += -isysroot $(SDK_PATH) -L$(SDK_PATH)/usr/lib
endif
endif

# Define the DEBUG macro for debug builds.
ifdef DEBUG
CFLAGS += -DDEBUG
endif
ifneq ($(strip $(SANITIZERS)),)
CFLAGS += -fsanitize=$(SANITIZERS) -fno-omit-frame-pointer
LDFLAGS += -fsanitize=$(SANITIZERS)
endif

# Source and object files
SRC_DIR = src
OBJ_DIR ?= build
TEST_DIR = tests

include generated/v3/sources.mk

DISCOVERED_SOURCES = $(wildcard $(SRC_DIR)/*.c) $(wildcard $(SRC_DIR)/effects/*.c)
SOURCES = $(sort \
	$(filter-out $(REML_STDLIB_V3_NATIVE_SOURCES),$(DISCOVERED_SOURCES)) \
	$(REML_STDLIB_V3_NATIVE_SOURCES))
OBJECTS = $(patsubst $(SRC_DIR)/%.c,$(OBJ_DIR)/%.o,$(SOURCES))

RUNTIME_LIB = $(OBJ_DIR)/libreml_runtime.a

TEST_SOURCES = $(wildcard $(TEST_DIR)/*.c)
TEST_BINARIES = $(patsubst $(TEST_DIR)/%.c,$(OBJ_DIR)/%,$(TEST_SOURCES))
ifeq ($(UNAME_S),Darwin)
SHARED_EXT = dylib
SHARED_FLAG = -dynamiclib
else
SHARED_EXT = so
SHARED_FLAG = -shared
endif
FFI_TEST_LIB = $(OBJ_DIR)/libreml_ffi_test_fixture.$(SHARED_EXT)

# ========== Build rules ==========

.PHONY: all runtime test clean install FORCE

all: runtime

# Build the runtime library.
runtime: $(RUNTIME_LIB)

$(RUNTIME_LIB): FORCE $(OBJECTS)
	@mkdir -p $(OBJ_DIR)
	$(RM) $@
	$(AR) rcs $@ $(OBJECTS)
ifdef RANLIB
	$(RANLIB) $@
endif
	@echo "Built runtime library: $@"

FORCE:

# Compile object files.
$(OBJ_DIR)/%.o: $(SRC_DIR)/%.c Makefile
	@mkdir -p $(dir $@)
	$(CC) $(CFLAGS) $(INCLUDES) -c $< -o $@

$(OBJ_DIR)/fixed_integer.o: include/reml_fixed_integer.h

# Build and run the tests.
test: $(TEST_BINARIES)
	@echo "Running tests..."
	@for test in $(TEST_BINARIES); do \
		echo ""; \
		echo "Executing $$test..."; \
		$$test || exit 1; \
	done
	@echo ""
	@echo "All tests passed!"

$(OBJ_DIR)/%: $(TEST_DIR)/%.c $(RUNTIME_LIB)
	@mkdir -p $(OBJ_DIR)
	$(CC) $(CFLAGS) $(INCLUDES) $< $(RUNTIME_LIB) $(LDFLAGS) -o $@

$(FFI_TEST_LIB): $(TEST_DIR)/fixtures/ffi_test_fixture.c
	@mkdir -p $(OBJ_DIR)
	$(CC) $(CFLAGS) $(SHARED_FLAG) $< $(LDFLAGS) -o $@

$(OBJ_DIR)/test_std_interop_c_dsl: $(TEST_DIR)/test_std_interop_c_dsl.c $(RUNTIME_LIB) $(FFI_TEST_LIB)
	@mkdir -p $(OBJ_DIR)
	$(CC) $(CFLAGS) $(INCLUDES) \
		-DREML_FFI_TEST_LIBRARY=\"$(abspath $(FFI_TEST_LIB))\" \
		$< $(RUNTIME_LIB) $(LDFLAGS) -o $@

# クリーン
clean:
	rm -rf $(OBJ_DIR)

# インストール（Phase 2 以降で実装）
install:
	@echo "Install target not yet implemented"
	@exit 1

# ========== ヘルプ ==========

help:
	@echo "Reml Runtime Build System"
	@echo ""
	@echo "Targets:"
	@echo "  make runtime     - Build runtime library (libreml_runtime.a)"
	@echo "  make test        - Build and run tests"
	@echo "  make clean       - Remove build artifacts"
	@echo "  make install     - Install runtime (not yet implemented)"
	@echo ""
	@echo "Options:"
	@echo "  DEBUG=1          - Enable debug instrumentation"
	@echo "  SANITIZERS=address,undefined  - Enable requested Clang sanitizers"
	@echo ""
	@echo "Examples:"
	@echo "  make runtime"
	@echo "  make test DEBUG=1"
