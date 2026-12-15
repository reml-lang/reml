#include <cstddef>
#include <cstring>
#include <memory>
#include <string>
#include <vector>
#include <cstdint>

#include "llvm/ExecutionEngine/Orc/ExecutionUtils.h"
#include "llvm/ExecutionEngine/Orc/LLJIT.h"
#include "llvm/IR/Verifier.h"
#include "llvm/IRReader/IRReader.h"
#include "llvm/Support/Error.h"
#include "llvm/Support/SourceMgr.h"
#include "llvm/Support/TargetSelect.h"

#include "engines/pcre2_version.c"

namespace {
thread_local std::string last_error;

int fail(std::string message, char *error, std::size_t error_capacity) {
  last_error = std::move(message);
  if (error != nullptr && error_capacity > 0) {
    const auto length = std::min(last_error.size(), error_capacity - 1);
    std::memcpy(error, last_error.data(), length);
    error[length] = '\0';
  }
  return 1;
}
} // namespace

struct RemlOrcSession {
  std::unique_ptr<llvm::orc::LLJIT> jit;
  std::vector<llvm::orc::ResourceTrackerSP> trackers;
  std::uint64_t next_generation = 1;
};

extern "C" void *reml_orc_session_create(char *error,
                                          std::size_t error_capacity) {
  static const bool initialized = [] {
    llvm::InitializeNativeTarget();
    llvm::InitializeNativeTargetAsmPrinter();
    llvm::InitializeNativeTargetAsmParser();
    return true;
  }();
  (void)initialized;
  auto jit_expected = llvm::orc::LLJITBuilder().create();
  if (!jit_expected) {
    fail(llvm::toString(jit_expected.takeError()), error, error_capacity);
    return nullptr;
  }
  auto session = std::make_unique<RemlOrcSession>();
  session->jit = std::move(*jit_expected);
  return session.release();
}

extern "C" int reml_orc_session_add_and_run(
    void *opaque, const char *ir, const char *entry, int argc,
    const char *const *argv, int *exit_code, std::uint64_t *generation,
    char *error, std::size_t error_capacity) {
  auto *session = static_cast<RemlOrcSession *>(opaque);
  if (session == nullptr || ir == nullptr || entry == nullptr ||
      exit_code == nullptr || generation == nullptr) {
    return fail("invalid ORC session argument", error, error_capacity);
  }
  auto context = std::make_unique<llvm::LLVMContext>();
  llvm::SMDiagnostic diagnostic;
  auto module = llvm::parseIR(
      llvm::MemoryBufferRef(llvm::StringRef(ir), "reml-jit-session-module"),
      diagnostic, *context);
  if (!module) {
    std::string message;
    llvm::raw_string_ostream stream(message);
    diagnostic.print("reml", stream);
    return fail(stream.str(), error, error_capacity);
  }
  std::string verify_message;
  llvm::raw_string_ostream verify_stream(verify_message);
  if (llvm::verifyModule(*module, &verify_stream)) {
    return fail(verify_stream.str(), error, error_capacity);
  }
  const auto current_generation = session->next_generation;
  const auto dylib_name = "reml.generation." + std::to_string(current_generation);
  auto dylib_expected = session->jit->createJITDylib(dylib_name);
  if (!dylib_expected) {
    return fail(llvm::toString(dylib_expected.takeError()), error,
                error_capacity);
  }
  auto &dylib = *dylib_expected;
  auto generator = llvm::orc::DynamicLibrarySearchGenerator::GetForCurrentProcess(
      session->jit->getDataLayout().getGlobalPrefix());
  if (!generator) {
    return fail(llvm::toString(generator.takeError()), error, error_capacity);
  }
  dylib.addGenerator(std::move(*generator));
  auto tracker = dylib.createResourceTracker();
  llvm::orc::ThreadSafeModule thread_safe_module(std::move(module),
                                                  std::move(context));
  if (auto add_error =
          session->jit->addIRModule(tracker, std::move(thread_safe_module))) {
    llvm::consumeError(tracker->remove());
    return fail(llvm::toString(std::move(add_error)), error, error_capacity);
  }
  auto symbol = session->jit->lookup(dylib, entry);
  if (!symbol) {
    llvm::consumeError(tracker->remove());
    return fail(llvm::toString(symbol.takeError()), error, error_capacity);
  }
  using Entry = int (*)(int, char **);
  auto function = symbol->toPtr<Entry>();
  std::vector<char *> mutable_argv;
  mutable_argv.reserve(static_cast<std::size_t>(argc));
  for (int index = 0; index < argc; ++index) {
    mutable_argv.push_back(const_cast<char *>(argv[index]));
  }
  *exit_code = function(argc, mutable_argv.data());
  *generation = current_generation;
  session->next_generation++;
  session->trackers.push_back(std::move(tracker));
  return 0;
}

extern "C" void reml_orc_session_destroy(void *opaque) {
  auto session = std::unique_ptr<RemlOrcSession>(
      static_cast<RemlOrcSession *>(opaque));
  if (!session)
    return;
  for (auto iterator = session->trackers.rbegin();
       iterator != session->trackers.rend(); ++iterator) {
    llvm::consumeError((*iterator)->remove());
  }
}

extern "C" int reml_orc_run_ir(const char *ir, const char *entry, int argc,
                               const char *const *argv, int *exit_code,
                               char *error, std::size_t error_capacity) {
  if (ir == nullptr || entry == nullptr || exit_code == nullptr) {
    return fail("invalid ORC bridge argument", error, error_capacity);
  }
  static const bool initialized = [] {
    llvm::InitializeNativeTarget();
    llvm::InitializeNativeTargetAsmPrinter();
    llvm::InitializeNativeTargetAsmParser();
    return true;
  }();
  (void)initialized;

  auto context = std::make_unique<llvm::LLVMContext>();
  llvm::SMDiagnostic diagnostic;
  auto module = llvm::parseIR(
      llvm::MemoryBufferRef(llvm::StringRef(ir), "reml-jit-module"), diagnostic,
      *context);
  if (!module) {
    std::string message;
    llvm::raw_string_ostream stream(message);
    diagnostic.print("reml", stream);
    return fail(stream.str(), error, error_capacity);
  }
  std::string verify_message;
  llvm::raw_string_ostream verify_stream(verify_message);
  if (llvm::verifyModule(*module, &verify_stream)) {
    return fail(verify_stream.str(), error, error_capacity);
  }

  auto jit_expected = llvm::orc::LLJITBuilder().create();
  if (!jit_expected) {
    return fail(llvm::toString(jit_expected.takeError()), error, error_capacity);
  }
  auto jit = std::move(*jit_expected);
  auto generator = llvm::orc::DynamicLibrarySearchGenerator::GetForCurrentProcess(
      jit->getDataLayout().getGlobalPrefix());
  if (!generator) {
    return fail(llvm::toString(generator.takeError()), error, error_capacity);
  }
  jit->getMainJITDylib().addGenerator(std::move(*generator));
  auto tracker = jit->getMainJITDylib().createResourceTracker();
  llvm::orc::ThreadSafeModule thread_safe_module(std::move(module),
                                                  std::move(context));
  if (auto add_error = jit->addIRModule(tracker, std::move(thread_safe_module))) {
    return fail(llvm::toString(std::move(add_error)), error, error_capacity);
  }
  auto symbol = jit->lookup(entry);
  if (!symbol) {
    return fail(llvm::toString(symbol.takeError()), error, error_capacity);
  }
  using Entry = int (*)(int, char **);
  auto function = symbol->toPtr<Entry>();
  std::vector<char *> mutable_argv;
  mutable_argv.reserve(static_cast<std::size_t>(argc));
  for (int index = 0; index < argc; ++index) {
    mutable_argv.push_back(const_cast<char *>(argv[index]));
  }
  *exit_code = function(argc, mutable_argv.data());
  if (auto remove_error = tracker->remove()) {
    return fail(llvm::toString(std::move(remove_error)), error, error_capacity);
  }
  return 0;
}

extern "C" int reml_orc_run_ir_lazy(const char *ir, const char *entry,
                                     int argc, const char *const *argv,
                                     int *exit_code, char *error,
                                     std::size_t error_capacity) {
  if (ir == nullptr || entry == nullptr || exit_code == nullptr) {
    return fail("invalid lazy ORC bridge argument", error, error_capacity);
  }
  static const bool initialized = [] {
    llvm::InitializeNativeTarget();
    llvm::InitializeNativeTargetAsmPrinter();
    llvm::InitializeNativeTargetAsmParser();
    return true;
  }();
  (void)initialized;
  auto context = std::make_unique<llvm::LLVMContext>();
  llvm::SMDiagnostic diagnostic;
  auto module = llvm::parseIR(
      llvm::MemoryBufferRef(llvm::StringRef(ir), "reml-lazy-jit-module"),
      diagnostic, *context);
  if (!module) {
    std::string message;
    llvm::raw_string_ostream stream(message);
    diagnostic.print("reml", stream);
    return fail(stream.str(), error, error_capacity);
  }
  std::string verify_message;
  llvm::raw_string_ostream verify_stream(verify_message);
  if (llvm::verifyModule(*module, &verify_stream)) {
    return fail(verify_stream.str(), error, error_capacity);
  }
  auto jit_expected = llvm::orc::LLLazyJITBuilder().create();
  if (!jit_expected) {
    return fail(llvm::toString(jit_expected.takeError()), error, error_capacity);
  }
  auto jit = std::move(*jit_expected);
  auto generator = llvm::orc::DynamicLibrarySearchGenerator::GetForCurrentProcess(
      jit->getDataLayout().getGlobalPrefix());
  if (!generator) {
    return fail(llvm::toString(generator.takeError()), error, error_capacity);
  }
  jit->getMainJITDylib().addGenerator(std::move(*generator));
  llvm::orc::ThreadSafeModule thread_safe_module(std::move(module),
                                                  std::move(context));
  if (auto add_error = jit->addLazyIRModule(std::move(thread_safe_module))) {
    return fail(llvm::toString(std::move(add_error)), error, error_capacity);
  }
  auto symbol = jit->lookup(entry);
  if (!symbol) {
    return fail(llvm::toString(symbol.takeError()), error, error_capacity);
  }
  using Entry = int (*)(int, char **);
  auto function = symbol->toPtr<Entry>();
  std::vector<char *> mutable_argv;
  mutable_argv.reserve(static_cast<std::size_t>(argc));
  for (int index = 0; index < argc; ++index) {
    mutable_argv.push_back(const_cast<char *>(argv[index]));
  }
  *exit_code = function(argc, mutable_argv.data());
  return 0;
}
