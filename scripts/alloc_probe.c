/*
 * Allocation probe for the P6-B2 widget gates.
 *
 * screenbox-ui carries `#![forbid(unsafe_code)]`, so a counting global allocator cannot live in the
 * crate. This LD_PRELOAD shim wraps the C allocator from outside the process instead:
 *
 *     gcc -shared -fPIC -O2 -o target/alloc_probe.so scripts/alloc_probe.c -ldl
 *     LD_PRELOAD=target/alloc_probe.so APP
 *
 * Every 250 ms it writes one sample to stderr:
 *
 *     ALLOC_PROBE at_ms=<ms> allocs=<n> bytes=<n> delta_allocs=<n> delta_bytes=<n>
 *
 * `at_ms` counts from the first wrapped call, so a harness lines samples up with the app's own
 * frame markers. `delta_*` is the change since the previous sample: a steady-state paint path that
 * allocates nothing shows `delta_allocs=0` across consecutive samples.
 *
 * The probe is only a measurement tool for the bench; it is never linked into the product.
 */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static void *(*real_malloc)(size_t) = NULL;
static void *(*real_calloc)(size_t, size_t) = NULL;
static void *(*real_realloc)(void *, size_t) = NULL;
static void (*real_free)(void *) = NULL;

static _Atomic unsigned long long alloc_count = 0;
static _Atomic unsigned long long alloc_bytes = 0;
static _Atomic int resolving = 0;
static _Atomic int reporting = 0;

/* Recursion guard for the resolver itself: dlsym may allocate while we are inside malloc. */
static __thread int in_hook = 0;

static double now_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec * 1000.0 + (double)ts.tv_nsec / 1e6;
}

static double started_ms = 0.0;
static double last_report_ms = 0.0;
static unsigned long long last_count = 0;
static unsigned long long last_bytes = 0;

/*
 * `report` used to call `clock_gettime` on every single allocation, which cost about 25 fps in the
 * bench (a 58 fps frame became a 33 fps frame) and made the frame numbers a measurement of the probe
 * rather than of the widgets. It now only looks at the clock every `REPORT_CHECK_EVERY` allocations,
 * which keeps the sampling interval honest at a fraction of the overhead.
 */
#define REPORT_CHECK_EVERY 64

static void emit(void) {
    if (atomic_exchange(&reporting, 1)) {
        return;
    }
    double now = now_ms();
    if (last_report_ms == 0.0) {
        last_report_ms = now;
    }
    if (now - last_report_ms >= 250.0) {
        unsigned long long count = atomic_load(&alloc_count);
        unsigned long long bytes = atomic_load(&alloc_bytes);
        char line[160];
        int n = snprintf(line, sizeof line,
                         "ALLOC_PROBE at_ms=%.0f allocs=%llu bytes=%llu delta_allocs=%llu delta_bytes=%llu\n",
                         now - started_ms, count, bytes,
                         count - last_count, bytes - last_bytes);
        if (n > 0) {
            ssize_t unused = write(STDERR_FILENO, line, (size_t)n);
            (void)unused;
        }
        last_report_ms = now;
        last_count = count;
        last_bytes = bytes;
    }
    atomic_store(&reporting, 0);
}

static void report(void) {
    static _Atomic unsigned long long since_check = 0;
    if (atomic_fetch_add(&since_check, 1) % REPORT_CHECK_EVERY != 0) {
        return;
    }
    emit();
}

/*
 * A sampler thread keeps emitting a line every 250 ms even when the process allocates nothing in
 * between. Without it an idle paint path (zero allocations, which is the goal) produced no samples
 * at all and the steady-state window could only be inferred from the next allocation elsewhere.
 */
static void *sampler(void *unused) {
    (void)unused;
    for (;;) {
        struct timespec ts = {0, 250 * 1000 * 1000};
        nanosleep(&ts, NULL);
        emit();
    }
    return NULL;
}

__attribute__((constructor)) static void start_sampler(void) {
    pthread_t thread;
    if (pthread_create(&thread, NULL, sampler, NULL) == 0) {
        pthread_detach(thread);
    }
}

static void resolve(void) {
    if (atomic_load(&resolving)) {
        return;
    }
    atomic_store(&resolving, 1);
    real_malloc = dlsym(RTLD_NEXT, "malloc");
    real_calloc = dlsym(RTLD_NEXT, "calloc");
    real_realloc = dlsym(RTLD_NEXT, "realloc");
    real_free = dlsym(RTLD_NEXT, "free");
    atomic_store(&resolving, 0);
}

static void ensure_started(void) {
    if (started_ms == 0.0) {
        started_ms = now_ms();
    }
}

void *malloc(size_t size) {
    if (!real_malloc) {
        if (in_hook) {
            return NULL;
        }
        in_hook = 1;
        resolve();
        in_hook = 0;
    }
    void *ptr = real_malloc(size);
    if (!in_hook && ptr) {
        in_hook = 1;
        ensure_started();
        atomic_fetch_add(&alloc_count, 1);
        atomic_fetch_add(&alloc_bytes, size);
        report();
        in_hook = 0;
    }
    return ptr;
}

void *calloc(size_t count, size_t size) {
    if (!real_calloc) {
        if (in_hook) {
            return NULL;
        }
        in_hook = 1;
        resolve();
        in_hook = 0;
    }
    void *ptr = real_calloc(count, size);
    if (!in_hook && ptr) {
        in_hook = 1;
        ensure_started();
        atomic_fetch_add(&alloc_count, 1);
        atomic_fetch_add(&alloc_bytes, count * size);
        report();
        in_hook = 0;
    }
    return ptr;
}

void *realloc(void *old, size_t size) {
    if (!real_realloc) {
        if (in_hook) {
            return NULL;
        }
        in_hook = 1;
        resolve();
        in_hook = 0;
    }
    void *ptr = real_realloc(old, size);
    if (!in_hook && ptr) {
        in_hook = 1;
        ensure_started();
        atomic_fetch_add(&alloc_count, 1);
        atomic_fetch_add(&alloc_bytes, size);
        report();
        in_hook = 0;
    }
    return ptr;
}

void free(void *ptr) {
    if (!real_free) {
        if (in_hook) {
            return;
        }
        in_hook = 1;
        resolve();
        in_hook = 0;
    }
    if (ptr && real_free) {
        real_free(ptr);
    }
}