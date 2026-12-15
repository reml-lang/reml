#ifndef REML_PRIVATE_TEST_IO_FIXTURE_H
#define REML_PRIVATE_TEST_IO_FIXTURE_H

typedef struct {
    FILE* native;
    uint64_t memory;
    bool eof;
    bool failed;
} reml_io_file_t;

#if defined(REML_RUNTIME_RUST_EMBEDDED)
extern bool reml_test_io_active_v1(void);
extern int32_t reml_test_io_open_v1(const char* path, int32_t mode, uint64_t* id);
extern int32_t reml_test_io_read_v1(uint64_t id, void* buffer, size_t limit, size_t* count);
extern int32_t reml_test_io_write_v1(uint64_t id, const void* buffer, size_t size, size_t* count);
extern int32_t reml_test_io_flush_v1(uint64_t id);
extern int32_t reml_test_io_close_v1(uint64_t id);
#endif

static bool reml_io_fixture_active(void) {
#if defined(REML_RUNTIME_RUST_EMBEDDED)
    return reml_test_io_active_v1();
#else
    return false;
#endif
}

#if defined(REML_RUNTIME_RUST_EMBEDDED)
static int reml_io_memory_status(int32_t status) {
    switch (status) {
        case 0: return 0;
        case 1: errno = ENOENT; break;
        case 2: errno = ENOTSUP; break;
        case 3: errno = EIO; break;
        default: errno = EINVAL; break;
    }
    return -1;
}

static reml_io_file_t* reml_io_open_fixture_file(const char* path, int32_t mode) {
    reml_io_file_t* file = calloc(1U, sizeof(*file));
    if (file == NULL) {
        errno = ENOMEM;
        return NULL;
    }
    if (reml_io_memory_status(reml_test_io_open_v1(path, mode, &file->memory)) == 0) {
        return file;
    }
    int saved = errno;
    free(file);
    errno = saved;
    return NULL;
}
#endif

static reml_io_file_t* reml_io_file_open(const char* path, const char* mode) {
#if defined(REML_RUNTIME_RUST_EMBEDDED)
    if (reml_io_fixture_active()) {
        int32_t flags;
        if (strcmp(mode, "rb") == 0) flags = 0;
        else if (strcmp(mode, "r+b") == 0 || strcmp(mode, "w+b") == 0) flags = 1;
        else if (strcmp(mode, "ab") == 0) flags = 2;
        else if (strcmp(mode, "wb") == 0) flags = 3;
        else {
            errno = ENOTSUP;
            return NULL;
        }
        return reml_io_open_fixture_file(path, flags);
    }
#endif
    reml_io_file_t* file = calloc(1U, sizeof(*file));
    if (file == NULL) {
        errno = ENOMEM;
        return NULL;
    }
    file->native = fopen(path, mode);
    if (file->native != NULL) return file;
    int saved = errno;
    free(file);
    errno = saved;
    return NULL;
}

static size_t reml_io_file_read(void* bytes, size_t limit, reml_io_file_t* file) {
    if (file->native != NULL) return fread(bytes, 1U, limit, file->native);
#if defined(REML_RUNTIME_RUST_EMBEDDED)
    size_t count = 0U;
    if (reml_io_memory_status(reml_test_io_read_v1(file->memory, bytes, limit, &count)) != 0) {
        file->failed = true;
        return 0U;
    }
    file->eof = count < limit;
    return count;
#else
    return 0U;
#endif
}

static size_t reml_io_file_write(const void* bytes, size_t size, reml_io_file_t* file) {
    if (file->native != NULL) return fwrite(bytes, 1U, size, file->native);
#if defined(REML_RUNTIME_RUST_EMBEDDED)
    size_t count = 0U;
    if (reml_io_memory_status(reml_test_io_write_v1(file->memory, bytes, size, &count)) != 0) {
        file->failed = true;
        return 0U;
    }
    return count;
#else
    return 0U;
#endif
}

static bool reml_io_file_eof(reml_io_file_t* file) {
    return file->native != NULL ? feof(file->native) != 0 : file->eof;
}

static bool reml_io_file_error(reml_io_file_t* file) {
    return file->native != NULL ? ferror(file->native) != 0 : file->failed;
}

static void reml_io_file_clearerr(reml_io_file_t* file) {
    if (file->native != NULL) clearerr(file->native);
    file->failed = false;
    file->eof = false;
}

static int reml_io_file_getc(reml_io_file_t* file) {
    if (file->native != NULL) return fgetc(file->native);
    unsigned char byte = 0;
    return reml_io_file_read(&byte, 1U, file) == 1U ? (int)byte : EOF;
}

static int reml_io_file_flush(reml_io_file_t* file) {
    if (file->native != NULL) return fflush(file->native);
#if defined(REML_RUNTIME_RUST_EMBEDDED)
    return reml_io_memory_status(reml_test_io_flush_v1(file->memory));
#else
    return -1;
#endif
}

static int reml_io_file_close(reml_io_file_t* file) {
    int status = -1;
    if (file->native != NULL) status = fclose(file->native);
#if defined(REML_RUNTIME_RUST_EMBEDDED)
    else status = reml_io_memory_status(reml_test_io_close_v1(file->memory));
#endif
    int saved = errno;
    free(file);
    errno = saved;
    return status;
}

#endif
