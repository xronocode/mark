#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/inotify.h>

int inotify_add_watch(int fd, const char *pathname, uint32_t mask) {
    int (*original)(int, const char *, uint32_t) = dlsym(RTLD_NEXT, "inotify_add_watch");
    if (!original) {
        abort();
    }

    static atomic_bool fired;
    const char *fixture = getenv("MARK_QA_REFUSE_CHILD_WATCH");
    if (fixture && strcmp(fixture, pathname) == 0 && !atomic_exchange(&fired, 1)) {
        fprintf(stderr, "[MARK_QA][child watch refused once] %s\n", pathname);
        errno = ENOSPC;
        return -1;
    }

    return original(fd, pathname, mask);
}
