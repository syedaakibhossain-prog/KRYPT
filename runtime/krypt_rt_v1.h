/* KRYPT native C99 API. This header is usable without generated types. */
#ifndef KRYPT_RT_V1_H
#define KRYPT_RT_V1_H

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define KRYPT_RT_V1_VERSION 1

/* All inputs are borrowed. Errors are static strings, NULL means success.
 * Reads produce a malloc-owned, NUL-terminated buffer and its byte length
 * excluding the terminator. On failure the outputs are NULL and zero. */
static inline void krypt_rt_v1_free(char* buffer) {
    free(buffer);
}

static inline int krypt_rt_v1_exists(const char* path) {
    FILE* file = fopen(path, "rb");
    if (!file) return 0;
    fclose(file);
    return 1;
}

static inline const char* krypt_rt_v1_write_file(const char* path, const char* bytes, size_t len) {
    FILE* file = fopen(path, "wb");
    if (!file) return "failed to open file for writing";
    size_t written = fwrite(bytes, 1, len, file);
    if (fclose(file) != 0 || written != len) return "incomplete file write";
    return NULL;
}

static inline const char* krypt_rt_v1_read_file(const char* path, char** buffer, size_t* length) {
    *buffer = NULL;
    *length = 0;
    FILE* file = fopen(path, "rb");
    if (!file) return "failed to open file";
    long size;
    if (fseek(file, 0, SEEK_END) != 0 || (size = ftell(file)) < 0 ||
        fseek(file, 0, SEEK_SET) != 0) {
        fclose(file);
        return "failed to read file size";
    }
    if ((uintmax_t)size >= SIZE_MAX || (uintmax_t)size >= INT64_MAX) {
        fclose(file);
        return "file too large";
    }
    char* data = (char*)malloc((size_t)size + 1);
    if (!data) {
        fclose(file);
        return "out of memory";
    }
    size_t n = fread(data, 1, (size_t)size, file);
    int failed = ferror(file);
    if (fclose(file) != 0 || failed || n != (size_t)size) {
        free(data);
        return "incomplete file read";
    }
    data[n] = '\0';
    *buffer = data;
    *length = n;
    return NULL;
}

static inline const char* krypt_rt_v1_read_line(FILE* input, char** buffer, size_t* length) {
    *buffer = NULL;
    *length = 0;
    size_t cap = 64, len = 0;
    char* data = (char*)malloc(cap);
    if (!data) return "out of memory";
    int ch;
    while ((ch = fgetc(input)) != EOF && ch != '\n') {
        if (len == cap - 1) {
            if (cap > SIZE_MAX / 2 || cap > INT64_MAX / 2) {
                free(data);
                return "line too long";
            }
            char* next = (char*)realloc(data, cap * 2);
            if (!next) {
                free(data);
                return "out of memory";
            }
            data = next;
            cap *= 2;
        }
        data[len++] = (char)ch;
    }
    if (ch == EOF && (ferror(input) || len == 0)) {
        free(data);
        return ferror(input) ? "failed to read line" : "unexpected EOF";
    }
    if (len && data[len - 1] == '\r') --len;
    data[len] = '\0';
    *buffer = data;
    *length = len;
    return NULL;
}

/* The environment owns this pointer. Copy it before modifying the environment. */
static inline const char* krypt_rt_v1_env(const char* name) {
    return getenv(name);
}

#endif
