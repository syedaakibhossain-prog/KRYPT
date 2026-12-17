// gcc -O2 -std=c99 benchmarks/matmul.c -o target/matmul -lm
#include <inttypes.h>
#include <math.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include "../runtime/ml.h"

// Frozen v0.8.0-dev Float32 baseline, before the register-blocked kernel.
static KryptTensor baseline(const KryptTensor* a, const KryptTensor* b) {
    if (a->cols != b->rows) {
        fprintf(stderr, "panic: Tensor.matmul shape mismatch (%" PRId64 "x%" PRId64 " * %" PRId64 "x%" PRId64 ")\n", a->rows, a->cols, b->rows, b->cols);
        exit(1);
    }
    KryptTensor out = krypt_tensor_alloc(a->rows, b->cols, a->is_f32 && b->is_f32);
    // Accumulate a row segment in double and round once per output element.
    // Dispatch on the right operand outside the contiguous inner loop.
    if (!out.len || !a->cols) return out;
    enum { BLOCK = 32 };
    for (int64_t r = 0; r < a->rows; r++) {
        for (int64_t start = 0; start < b->cols; start += BLOCK) {
            int64_t width = b->cols - start < BLOCK ? b->cols - start : BLOCK;
            double sums[BLOCK] = { 0 };
            for (int64_t k = 0; k < a->cols; k++) {
                double aik = krypt_get(a, r * a->cols + k);
                int64_t base = k * b->cols + start;
                if (b->is_f32) {
                    const float* row = (const float*)b->data + base;
                    for (int64_t c = 0; c < width; c++) sums[c] += aik * row[c];
                } else {
                    const double* row = (const double*)b->data + base;
                    for (int64_t c = 0; c < width; c++) sums[c] += aik * row[c];
                }
            }
            for (int64_t c = 0; c < width; c++) krypt_put(&out, r * b->cols + start + c, sums[c]);
        }
    }
    return out;
}

typedef KryptTensor (*Kernel)(const KryptTensor*, const KryptTensor*);
static volatile double checksum;

static double measure(Kernel fn, const KryptTensor* a, const KryptTensor* b) {
    int count = 0;
    clock_t begin = clock(), elapsed;
    do {
        KryptTensor out = fn(a, b);
        checksum += krypt_get(&out, count % out.len);
        krypt_drop_Tensor(&out);
        count++;
        elapsed = clock() - begin;
    } while (elapsed < CLOCKS_PER_SEC / 20);
    return 1e6 * elapsed / CLOCKS_PER_SEC / count;
}

static double median(double samples[5]) {
    for (int i = 1; i < 5; i++) {
        double x = samples[i];
        int j = i;
        while (j && x < samples[j-1]) {
            samples[j] = samples[j-1];
            j--;
        }
        samples[j] = x;
    }
    return samples[2];
}

static void run(int m, int k, int n, bool f32) {
    KryptTensor a = krypt_tensor_uniform(m, k, -1, 1, 42, f32);
    KryptTensor b = krypt_tensor_uniform(k, n, -1, 1, 43, f32);
    KryptTensor ref = baseline(&a, &b);
    KryptTensor got = krypt_tensor_matmul(&a, &b);
    double max_error = 0;
    for (int64_t i = 0; i < ref.len; i++) {
        double error = fabs(krypt_get(&ref, i) - krypt_get(&got, i));
        if (!isfinite(error) || error > (f32 ? 1e-5 : 1e-10)) {
            fprintf(stderr, "incorrect result at element %" PRId64 "\n", i);
            exit(1);
        }
        if (error > max_error) max_error = error;
    }
    krypt_drop_Tensor(&ref);
    krypt_drop_Tensor(&got);
    double prev[5], curr[5];
    for (int i = 0; i < 5; i++) {
        if (i % 2 == 0) prev[i] = measure(baseline, &a, &b);
        curr[i] = measure(krypt_tensor_matmul, &a, &b);
        if (i % 2 != 0) prev[i] = measure(baseline, &a, &b);
    }
    double before = median(prev), after = median(curr);
    printf("%s,%d,%d,%d,%.3f,%.3f,%.2f,%.3g\n",
           f32 ? "f32" : "f64", m, k, n, before, after, before / after, max_error);
    krypt_drop_Tensor(&a);
    krypt_drop_Tensor(&b);
}

int main(void) {
    puts("dtype,m,k,n,baseline_us,current_us,speedup,max_abs_error");
    for (int i = 0; i < 2; i++) {
        run(1, 64, 128, i);
        run(32, 64, 128, i);
        run(32, 128, 10, i);
        run(32, 784, 128, i);
        run(128, 128, 128, i);
        run(31, 65, 7, i);
    }
    return 0;
}
