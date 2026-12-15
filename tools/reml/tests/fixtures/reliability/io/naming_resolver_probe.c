#include <netdb.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static int mark(const char *path) {
    FILE *file = fopen(path, "w");
    return file == NULL ? -1 : fclose(file);
}

static int held_lookup(const char *started, const char *release, const char *finished,
                       const char *service, const struct addrinfo *hints, struct addrinfo **result) {
    if (mark(started) != 0) {
        return EAI_SYSTEM;
    }
    for (int count = 0; count < 4000 && access(release, F_OK) != 0; ++count) {
        usleep(1000);
    }
    if (access(release, F_OK) != 0) {
        return EAI_FAIL;
    }
    const int status = getaddrinfo("localhost", service, hints, result);
    if (status == 0) {
        mark(finished);
    }
    return status;
}

static int probe_getaddrinfo(const char *host, const char *service,
                             const struct addrinfo *hints, struct addrinfo **result) {
    if (host != NULL && strcmp(host, "resolver-before.localhost") == 0) {
        mark("unexpected-started");
        return EAI_FAIL;
    }
    if (host != NULL && strcmp(host, "resolver-async.localhost") == 0) {
        return held_lookup("async-started", "async-release", "async-finished", service, hints, result);
    }
    if (host != NULL && strcmp(host, "resolver-cancel.localhost") == 0) {
        return held_lookup("cancel-started", "cancel-release", "cancel-finished", service, hints, result);
    }
    if (host != NULL && strcmp(host, "resolver-sync.localhost") == 0) {
        usleep(300000);
        mark("sync-finished");
        return EAI_AGAIN;
    }
    if (host != NULL && strcmp(host, "resolver-fail.localhost") == 0) {
        return EAI_NONAME;
    }
    return getaddrinfo(host, service, hints, result);
}

__attribute__((used, section("__DATA,__interpose")))
static const struct {
    int (*replacement)(const char *, const char *, const struct addrinfo *, struct addrinfo **);
    int (*original)(const char *, const char *, const struct addrinfo *, struct addrinfo **);
} resolver_probe = {probe_getaddrinfo, getaddrinfo};
