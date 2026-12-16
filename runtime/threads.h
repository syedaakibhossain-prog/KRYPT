#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
typedef HANDLE krypt_thread_t;
typedef CRITICAL_SECTION krypt_mutex_t;
typedef CONDITION_VARIABLE krypt_cond_t;
typedef DWORD (WINAPI *krypt_thread_fn)(LPVOID);
static void krypt_mutex_init(krypt_mutex_t* m) { InitializeCriticalSection(m); }
static void krypt_mutex_destroy(krypt_mutex_t* m) { DeleteCriticalSection(m); }
static void krypt_mutex_lock(krypt_mutex_t* m) { EnterCriticalSection(m); }
static void krypt_mutex_unlock(krypt_mutex_t* m) { LeaveCriticalSection(m); }
static void krypt_cond_init(krypt_cond_t* c) { InitializeConditionVariable(c); }
static void krypt_cond_destroy(krypt_cond_t* c) { (void)c; }
static void krypt_cond_wait(krypt_cond_t* c, krypt_mutex_t* m) { SleepConditionVariableCS(c, m, INFINITE); }
static void krypt_cond_signal(krypt_cond_t* c) { WakeConditionVariable(c); }
static void krypt_cond_broadcast(krypt_cond_t* c) { WakeAllConditionVariable(c); }
static krypt_thread_t krypt_thread_create(krypt_thread_fn fn, void* arg) {
    HANDLE h = CreateThread(NULL, 0, fn, arg, 0, NULL);
    if (!h) { fprintf(stderr, "panic: failed to create thread\n"); exit(1); }
    return h;
}
static void krypt_thread_join(krypt_thread_t t) { WaitForSingleObject(t, INFINITE); CloseHandle(t); }
#define KRYPT_THREAD_RET DWORD WINAPI
#define KRYPT_THREAD_DONE return 0
#else
#include <pthread.h>
typedef pthread_t krypt_thread_t;
typedef pthread_mutex_t krypt_mutex_t;
typedef pthread_cond_t krypt_cond_t;
typedef void* (*krypt_thread_fn)(void*);
static void krypt_mutex_init(krypt_mutex_t* m) { pthread_mutex_init(m, NULL); }
static void krypt_mutex_destroy(krypt_mutex_t* m) { pthread_mutex_destroy(m); }
static void krypt_mutex_lock(krypt_mutex_t* m) { pthread_mutex_lock(m); }
static void krypt_mutex_unlock(krypt_mutex_t* m) { pthread_mutex_unlock(m); }
static void krypt_cond_init(krypt_cond_t* c) { pthread_cond_init(c, NULL); }
static void krypt_cond_destroy(krypt_cond_t* c) { pthread_cond_destroy(c); }
static void krypt_cond_wait(krypt_cond_t* c, krypt_mutex_t* m) { pthread_cond_wait(c, m); }
static void krypt_cond_signal(krypt_cond_t* c) { pthread_cond_signal(c); }
static void krypt_cond_broadcast(krypt_cond_t* c) { pthread_cond_broadcast(c); }
static krypt_thread_t krypt_thread_create(krypt_thread_fn fn, void* arg) {
    pthread_t t;
    if (pthread_create(&t, NULL, fn, arg) != 0) { fprintf(stderr, "panic: failed to create thread\n"); exit(1); }
    return t;
}
static void krypt_thread_join(krypt_thread_t t) { pthread_join(t, NULL); }
#define KRYPT_THREAD_RET void*
#define KRYPT_THREAD_DONE return NULL
#endif
