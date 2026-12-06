#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <execinfo.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/inotify.h>

int inotify_init1(int flags) {
    int (*original)(int) = dlsym(RTLD_NEXT, "inotify_init1");
    if (!original) {
        abort();
    }

    const char *low_env = getenv("MARK_QA_WATCH_GROUP_LOW");
    const char *high_env = getenv("MARK_QA_WATCH_GROUP_HIGH");
    static atomic_bool fired;
    if (low_env && high_env && !atomic_load(&fired)) {
        uintptr_t low = strtoull(low_env, NULL, 16);
        uintptr_t high = strtoull(high_env, NULL, 16);
        void *frames[40];
        int count = backtrace(frames, 40);
        Dl_info executable;
        if (!dladdr(__builtin_return_address(0), &executable) ||
            strcmp(executable.dli_fname, "/usr/bin/mark") != 0) {
            return original(flags);
        }
        uintptr_t base = (uintptr_t)executable.dli_fbase;
        for (int i = 1; i < count; i++) {
            uintptr_t address = (uintptr_t)frames[i];
            if (address >= base + low && address < base + high) {
                if (!atomic_exchange(&fired, 1)) {
                    fprintf(stderr, "[MARK_QA][refused watcher init once] start_group=%#lx\n",
                            (unsigned long)(address - base));
                    errno = EMFILE;
                    return -1;
                }
                break;
            }
        }
    }

    return original(flags);
}
