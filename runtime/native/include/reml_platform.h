#ifndef REML_PLATFORM_H
#define REML_PLATFORM_H

/**
 * @file reml_platform.h
 * @brief Platform detection and attribute macros.
 *
 * Localizes OS and compiler differences by defining detection macros
 * and abstractions for noreturn and thread-local storage.
 */

/** @brief Identifies Windows targets. */
#if defined(_WIN32) || defined(_WIN64)
#define REML_PLATFORM_WINDOWS 1
/** @brief Identifies non-Windows POSIX targets. */
#else
#define REML_PLATFORM_POSIX 1
#endif

/** @brief One when compiling with MSVC, excluding clang-cl. */
#if defined(_MSC_VER) && !defined(__clang__)
#define REML_COMPILER_MSVC 1
#else
#define REML_COMPILER_MSVC 0
#endif

/** @brief One when compiling with a Clang compiler. */
#if defined(__clang__)
#define REML_COMPILER_CLANG 1
#else
#define REML_COMPILER_CLANG 0
#endif

/** @brief One when compiling with GCC, excluding Clang. */
#if defined(__GNUC__) && !defined(__clang__)
#define REML_COMPILER_GCC 1
#else
#define REML_COMPILER_GCC 0
#endif

/**
 * @brief Attribute macro for functions that never return.
 *
 * Annotates functions such as panic to support optimization and static analysis.
 */
#if REML_COMPILER_MSVC
#define REML_NORETURN
#define REML_NORETURN_PREFIX __declspec(noreturn)
#else
#define REML_NORETURN __attribute__((noreturn))
#define REML_NORETURN_PREFIX
#endif

/**
 * @brief Macro for the thread-local storage specifier.
 *
 * Used for TLS state in the OS abstraction and effect stack.
 */
#if REML_COMPILER_MSVC
#define REML_THREAD_LOCAL __declspec(thread)
#else
#define REML_THREAD_LOCAL _Thread_local
#endif

#endif /* REML_PLATFORM_H */
