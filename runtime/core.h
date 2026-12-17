typedef struct {
    char* data;
    int64_t len;
    int64_t cap;
} KryptString;

static KryptString krypt_string_from_len(const char* s, size_t n) {
    char* buf = (char*)malloc(n + 1);
    if (n > 0) memcpy(buf, s, n);
    buf[n] = '\0';
    KryptString out = { buf, (int64_t)n, (int64_t)(n + 1) };
    return out;
}

static KryptString krypt_string_from(const char* s) {
    return krypt_string_from_len(s, strlen(s));
}

static KryptString krypt_string_clone(const KryptString* s) {
    if (!s || !s->data) return krypt_string_from("");
    return krypt_string_from(s->data);
}

static void krypt_string_push_str(KryptString* s, const char* suffix) {
    size_t add = strlen(suffix);
    size_t len = (size_t)s->len;
    const size_t limit = SIZE_MAX < INT64_MAX ? SIZE_MAX : (size_t)INT64_MAX;
    if (len >= limit || add > limit - len - 1) {
        fprintf(stderr, "panic: String capacity overflow\n");
        exit(1);
    }
    size_t needed = len + add + 1;
    if (needed > (size_t)s->cap) {
        // The suffix may be a view of this string. Keep the old allocation
        // alive until both portions have been copied, including the NUL.
        size_t new_cap = needed <= limit / 2 ? needed * 2 : needed;
        char* next = (char*)malloc(new_cap);
        if (!next) {
            fprintf(stderr, "panic: cannot grow String\n");
            exit(1);
        }
        memcpy(next, s->data, len);
        memcpy(next + len, suffix, add + 1);
        free(s->data);
        s->data = next;
        s->cap = (int64_t)new_cap;
    } else {
        memmove(s->data + len, suffix, add + 1);
    }
    s->len += (int64_t)add;
}

static void krypt_string_drop(KryptString* s) {
    if (s && s->data) {
        free(s->data);
        s->data = NULL;
        s->len = 0;
        s->cap = 0;
    }
}

static void krypt_assert(bool cond, const char* msg) {
    if (!cond) {
        fprintf(stderr, "assertion failed: %s\n", msg);
        exit(1);
    }
}

static void krypt_bounds_check(int64_t idx, int64_t len) {
    if (idx < 0 || idx >= len) {
        fprintf(stderr, "panic: index out of bounds (index %" PRId64 ", len %" PRId64 ")\n", idx, len);
        exit(1);
    }
}

static int krypt_argc = 0;
static char** krypt_argv = NULL;

static uint64_t krypt_hash_u64(uint64_t x) {
    x ^= x >> 30;
    x *= UINT64_C(0xbf58476d1ce4e5b9);
    x ^= x >> 27;
    x *= UINT64_C(0x94d049bb133111eb);
    x ^= x >> 31;
    return x;
}

static uint64_t krypt_hash_str(const char* s) {
    uint64_t h = UINT64_C(14695981039346656037);
    while (*s) {
        h ^= (uint8_t)(*s++);
        h *= UINT64_C(1099511628211);
    }
    return h;
}

static bool krypt_str_contains(const char* s, const char* sub) {
    return strstr(s, sub) != NULL;
}

static bool krypt_str_starts_with(const char* s, const char* prefix) {
    size_t plen = strlen(prefix);
    return strncmp(s, prefix, plen) == 0;
}

static bool krypt_str_ends_with(const char* s, const char* suffix) {
    size_t slen = strlen(s), suflen = strlen(suffix);
    if (suflen > slen) return false;
    return strcmp(s + slen - suflen, suffix) == 0;
}

static KryptString krypt_str_trim(const char* s) {
    size_t start = 0, end = strlen(s);
    while (start < end && (s[start] == ' ' || s[start] == '\t' || s[start] == '\n' || s[start] == '\r')) start++;
    while (end > start && (s[end - 1] == ' ' || s[end - 1] == '\t' || s[end - 1] == '\n' || s[end - 1] == '\r')) end--;
    return krypt_string_from_len(s + start, end - start);
}

static bool krypt_str_eq(const char* a, const char* b) {
    if (a == b) return true;
    if (!a || !b) return false;
    return strcmp(a, b) == 0;
}

static const char* krypt_ref_str_data(const KryptString* s) {
    return (s && s->data) ? s->data : "";
}
