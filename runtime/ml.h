typedef struct {
    void* data;
    int64_t rows;
    int64_t cols;
    int64_t len;
    bool is_f32;
} KryptTensor;

typedef int64_t KryptVar;

typedef struct {
    int32_t op;
    int64_t a;
    int64_t b;
    bool requires_grad;
    KryptTensor val;
    KryptTensor grad;
    KryptTensor aux;
} KryptTapeNode;

typedef struct {
    KryptTapeNode* nodes;
    int64_t len;
    int64_t cap;
} KryptTape;

static void krypt_drop_Tensor(KryptTensor* t) {
    if (t && t->data) {
        free(t->data);
        t->data = NULL;
    }
    if (t) {
        t->rows = 0;
        t->cols = 0;
        t->len = 0;
    }
}

static void krypt_drop_Tape(KryptTape* tape) {
    if (!tape) return;
    if (tape->nodes) {
        for (int64_t i = 0; i < tape->len; i++) {
            krypt_drop_Tensor(&tape->nodes[i].val);
            krypt_drop_Tensor(&tape->nodes[i].grad);
            krypt_drop_Tensor(&tape->nodes[i].aux);
        }
        free(tape->nodes);
        tape->nodes = NULL;
    }
    tape->len = 0;
    tape->cap = 0;
}

static size_t krypt_tensor_width(bool is_f32) {
    return is_f32 ? sizeof(float) : sizeof(double);
}

static bool krypt_tensor_valid_shape(int64_t rows, int64_t cols, bool is_f32) {
    return rows >= 0 && cols >= 0 && (cols == 0 || rows <= INT64_MAX / cols)
        && (uint64_t)(rows * cols) <= SIZE_MAX / krypt_tensor_width(is_f32);
}

static KryptTensor krypt_tensor_alloc(int64_t rows, int64_t cols, bool is_f32) {
    if (!krypt_tensor_valid_shape(rows, cols, is_f32)) {
        fprintf(stderr, "panic: invalid Tensor shape (%" PRId64 "x%" PRId64 ")\n", rows, cols);
        exit(1);
    }
    int64_t len = rows * cols;
    void* buf = len > 0 ? calloc((size_t)len, krypt_tensor_width(is_f32)) : NULL;
    if (len > 0 && !buf) {
        fprintf(stderr, "panic: Tensor allocation failed\n");
        exit(1);
    }
    KryptTensor out = { buf, rows, cols, len, is_f32 };
    return out;
}

static KryptTensor krypt_tensor_zeros(int64_t rows, int64_t cols) {
    return krypt_tensor_alloc(rows, cols, false);
}

// Flat accesses are internal. Public at/set check both coordinates first.
static inline double krypt_get(const KryptTensor* t, int64_t i) {
    return t->is_f32 ? ((const float*)t->data)[i] : ((const double*)t->data)[i];
}

static inline void krypt_put(KryptTensor* t, int64_t i, double value) {
    if (t->is_f32) ((float*)t->data)[i] = (float)value;
    else ((double*)t->data)[i] = value;
}

static inline void krypt_accum(KryptTensor* t, int64_t i, double delta) {
    krypt_put(t, i, krypt_get(t, i) + delta);
}

static KryptTensor krypt_zeros_like(const KryptTensor* t) {
    return krypt_tensor_alloc(t->rows, t->cols, t->is_f32);
}

static KryptTensor krypt_tensor_ones(int64_t rows, int64_t cols, bool is_f32) {
    KryptTensor out = krypt_tensor_alloc(rows, cols, is_f32);
    for (int64_t i = 0; i < out.len; i++) krypt_put(&out, i, 1.0);
    return out;
}

static KryptTensor krypt_tensor_eye(int64_t n, bool is_f32) {
    KryptTensor out = krypt_tensor_alloc(n, n, is_f32);
    for (int64_t i = 0; i < n; i++) krypt_put(&out, i * n + i, 1.0);
    return out;
}

static KryptTensor krypt_tensor_clone(const KryptTensor* t) {
    KryptTensor out = krypt_zeros_like(t);
    if (t->len > 0 && t->data) memcpy(out.data, t->data, (size_t)t->len * krypt_tensor_width(t->is_f32));
    return out;
}

static KryptTensor krypt_tensor_cast(const KryptTensor* t, bool is_f32) {
    if (t->is_f32 == is_f32) return krypt_tensor_clone(t);
    KryptTensor out = krypt_tensor_alloc(t->rows, t->cols, is_f32);
    for (int64_t i = 0; i < t->len; i++) krypt_put(&out, i, krypt_get(t, i));
    return out;
}

static double krypt_ml_rand01(uint64_t* st) {
    *st = (*st * UINT64_C(6364136223846793005)) + UINT64_C(1442695040888963407);
    return (double)((*st >> 11) & UINT64_C(0x1fffffffffffff)) / 9007199254740992.0;
}

static KryptTensor krypt_tensor_uniform(int64_t rows, int64_t cols, double lo, double hi, int64_t seed, bool is_f32) {
    KryptTensor out = krypt_tensor_alloc(rows, cols, is_f32);
    uint64_t st = (uint64_t)seed ^ UINT64_C(0x9e3779b97f4a7c15);
    for (int64_t i = 0; i < out.len; i++) {
        krypt_put(&out, i, lo + (hi - lo) * krypt_ml_rand01(&st));
    }
    return out;
}

static KryptTensor krypt_tensor_randn(int64_t rows, int64_t cols, int64_t seed, bool is_f32) {
    KryptTensor out = krypt_tensor_alloc(rows, cols, is_f32);
    uint64_t st = (uint64_t)seed ^ UINT64_C(0x9e3779b97f4a7c15);
    for (int64_t i = 0; i < out.len; i += 2) {
        double u1 = krypt_ml_rand01(&st);
        if (u1 < 1e-12) u1 = 1e-12;
        double u2 = krypt_ml_rand01(&st);
        double mag = sqrt(-2.0 * log(u1));
        double z0 = mag * cos(6.283185307179586 * u2);
        double z1 = mag * sin(6.283185307179586 * u2);
        krypt_put(&out, i, z0);
        if (i + 1 < out.len) krypt_put(&out, i + 1, z1);
    }
    return out;
}

static double krypt_tensor_at(const KryptTensor* t, int64_t r, int64_t c) {
    if (r < 0 || r >= t->rows || c < 0 || c >= t->cols) {
        fprintf(stderr, "panic: Tensor.at(%" PRId64 ", %" PRId64 ") out of bounds for %" PRId64 "x%" PRId64 "\n", r, c, t->rows, t->cols);
        exit(1);
    }
    return krypt_get(t, r * t->cols + c);
}

static void krypt_tensor_set(KryptTensor* t, int64_t r, int64_t c, double val) {
    if (r < 0 || r >= t->rows || c < 0 || c >= t->cols) {
        fprintf(stderr, "panic: Tensor.set(%" PRId64 ", %" PRId64 ") out of bounds for %" PRId64 "x%" PRId64 "\n", r, c, t->rows, t->cols);
        exit(1);
    }
    krypt_put(t, r * t->cols + c, val);
}

static KryptTensor krypt_tensor_slice_rows(const KryptTensor* t, int64_t start, int64_t end) {
    if (start < 0 || end < start || end > t->rows) {
        fprintf(stderr, "panic: Tensor.slice_rows(%" PRId64 ", %" PRId64 ") invalid for %" PRId64 " rows\n", start, end, t->rows);
        exit(1);
    }
    int64_t nr = end - start;
    KryptTensor out = krypt_tensor_alloc(nr, t->cols, t->is_f32);
    if (out.len > 0) {
        size_t width = krypt_tensor_width(t->is_f32);
        memcpy(out.data, (const unsigned char*)t->data + (size_t)(start * t->cols) * width,
               (size_t)out.len * width);
    }
    return out;
}

static int64_t krypt_tensor_batch_count(const KryptTensor* t, int64_t size) {
    if (size <= 0) {
        fprintf(stderr, "panic: Tensor batch size must be positive\n");
        exit(1);
    }
    return t->rows / size + (t->rows % size != 0);
}

static KryptTensor krypt_tensor_batch(const KryptTensor* t, int64_t index, int64_t size) {
    int64_t count = krypt_tensor_batch_count(t, size);
    if (index < 0 || index >= count) {
        fprintf(stderr, "panic: Tensor.batch index %" PRId64 " out of bounds for %" PRId64 " batches\n", index, count);
        exit(1);
    }
    // Validate before multiplying and clamp before adding to avoid signed overflow.
    int64_t start = index * size;
    int64_t end = size < t->rows - start ? start + size : t->rows;
    return krypt_tensor_slice_rows(t, start, end);
}

static KryptTensor krypt_tensor_transpose(const KryptTensor* t) {
    KryptTensor out = krypt_tensor_alloc(t->cols, t->rows, t->is_f32);
    for (int64_t r = 0; r < t->rows; r++) {
        for (int64_t c = 0; c < t->cols; c++) {
            krypt_put(&out, c * t->rows + r, krypt_get(t, r * t->cols + c));
        }
    }
    return out;
}

static void krypt_check_same_shape(const char* op, const KryptTensor* a, const KryptTensor* b) {
    if (a->rows != b->rows || a->cols != b->cols) {
        fprintf(stderr, "panic: Tensor.%s shape mismatch (%" PRId64 "x%" PRId64 " vs %" PRId64 "x%" PRId64 ")\n", op, a->rows, a->cols, b->rows, b->cols);
        exit(1);
    }
}

static KryptTensor krypt_tensor_add(const KryptTensor* a, const KryptTensor* b) {
    krypt_check_same_shape("add", a, b);
    KryptTensor out = krypt_tensor_alloc(a->rows, a->cols, a->is_f32 && b->is_f32);
    for (int64_t i = 0; i < out.len; i++) krypt_put(&out, i, krypt_get(a, i) + krypt_get(b, i));
    return out;
}

static KryptTensor krypt_tensor_sub(const KryptTensor* a, const KryptTensor* b) {
    krypt_check_same_shape("sub", a, b);
    KryptTensor out = krypt_tensor_alloc(a->rows, a->cols, a->is_f32 && b->is_f32);
    for (int64_t i = 0; i < out.len; i++) krypt_put(&out, i, krypt_get(a, i) - krypt_get(b, i));
    return out;
}

static KryptTensor krypt_tensor_mul(const KryptTensor* a, const KryptTensor* b) {
    krypt_check_same_shape("mul", a, b);
    KryptTensor out = krypt_tensor_alloc(a->rows, a->cols, a->is_f32 && b->is_f32);
    for (int64_t i = 0; i < out.len; i++) krypt_put(&out, i, krypt_get(a, i) * krypt_get(b, i));
    return out;
}

static KryptTensor krypt_tensor_div(const KryptTensor* a, const KryptTensor* b) {
    krypt_check_same_shape("div", a, b);
    KryptTensor out = krypt_tensor_alloc(a->rows, a->cols, a->is_f32 && b->is_f32);
    for (int64_t i = 0; i < out.len; i++) krypt_put(&out, i, krypt_get(a, i) / krypt_get(b, i));
    return out;
}

static KryptTensor krypt_tensor_scale(const KryptTensor* a, double s) {
    KryptTensor out = krypt_zeros_like(a);
    for (int64_t i = 0; i < out.len; i++) krypt_put(&out, i, krypt_get(a, i) * s);
    return out;
}

static KryptTensor krypt_tensor_add_bias(const KryptTensor* a, const KryptTensor* bias) {
    if (bias->rows != 1 || bias->cols != a->cols) {
        fprintf(stderr, "panic: Tensor.add_bias expected (1x%" PRId64 ") bias, got (%" PRId64 "x%" PRId64 ")\n", a->cols, bias->rows, bias->cols);
        exit(1);
    }
    KryptTensor out = krypt_tensor_alloc(a->rows, a->cols, a->is_f32 && bias->is_f32);
    for (int64_t r = 0; r < a->rows; r++) {
        for (int64_t c = 0; c < a->cols; c++) {
            krypt_put(&out, r * a->cols + c, krypt_get(a, r * a->cols + c) + krypt_get(bias, c));
        }
    }
    return out;
}

static KryptTensor krypt_tensor_matmul(const KryptTensor* a, const KryptTensor* b) {
    if (a->cols != b->rows) {
        fprintf(stderr, "panic: Tensor.matmul shape mismatch (%" PRId64 "x%" PRId64 " * %" PRId64 "x%" PRId64 ")\n", a->rows, a->cols, b->rows, b->cols);
        exit(1);
    }
    KryptTensor out = krypt_tensor_alloc(a->rows, b->cols, a->is_f32 && b->is_f32);
    // Reuse each contiguous right-hand row across two output rows.
    // Each output accumulates in double, in increasing k order.
    if (!out.len || !a->cols) return out;
    enum { BLOCK = 64 };
    int64_t r = 0;
    for (; r + 1 < a->rows; r += 2) {
        for (int64_t start = 0; start < b->cols; start += BLOCK) {
            int64_t width = b->cols - start < BLOCK ? b->cols - start : BLOCK;
            double u[BLOCK] = { 0 }, v[BLOCK] = { 0 };
            for (int64_t k = 0; k < a->cols; k++) {
                double x = krypt_get(a, r * a->cols + k);
                double y = krypt_get(a, (r + 1) * a->cols + k);
                int64_t base = k * b->cols + start;
                if (b->is_f32) {
                    const float* row = (const float*)b->data + base;
                    for (int64_t c = 0; c < width; c++) {
                        u[c] += x * row[c];
                        v[c] += y * row[c];
                    }
                } else {
                    const double* row = (const double*)b->data + base;
                    for (int64_t c = 0; c < width; c++) {
                        u[c] += x * row[c];
                        v[c] += y * row[c];
                    }
                }
            }
            for (int64_t c = 0; c < width; c++) {
                krypt_put(&out, r * b->cols + start + c, u[c]);
                krypt_put(&out, (r + 1) * b->cols + start + c, v[c]);
            }
        }
    }
    // Single-example inference and the final unpaired row need one accumulator.
    if (r < a->rows) {
        for (int64_t start = 0; start < b->cols; start += BLOCK) {
            int64_t width = b->cols - start < BLOCK ? b->cols - start : BLOCK;
            double sums[BLOCK] = { 0 };
            for (int64_t k = 0; k < a->cols; k++) {
                double x = krypt_get(a, r * a->cols + k);
                int64_t base = k * b->cols + start;
                if (b->is_f32) {
                    const float* row = (const float*)b->data + base;
                    for (int64_t c = 0; c < width; c++) sums[c] += x * row[c];
                } else {
                    const double* row = (const double*)b->data + base;
                    for (int64_t c = 0; c < width; c++) sums[c] += x * row[c];
                }
            }
            for (int64_t c = 0; c < width; c++) krypt_put(&out, r * b->cols + start + c, sums[c]);
        }
    }
    return out;
}

static double krypt_tensor_sum(const KryptTensor* a) {
    double s = 0.0;
    for (int64_t i = 0; i < a->len; i++) s += krypt_get(a, i);
    return s;
}

static double krypt_tensor_mean(const KryptTensor* a) {
    return a->len > 0 ? krypt_tensor_sum(a) / (double)a->len : 0.0;
}

static double krypt_tensor_min(const KryptTensor* a) {
    if (a->len == 0) return 0.0;
    double m = krypt_get(a, 0);
    for (int64_t i = 1; i < a->len; i++) if (krypt_get(a, i) < m) m = krypt_get(a, i);
    return m;
}

static double krypt_tensor_max(const KryptTensor* a) {
    if (a->len == 0) return 0.0;
    double m = krypt_get(a, 0);
    for (int64_t i = 1; i < a->len; i++) if (krypt_get(a, i) > m) m = krypt_get(a, i);
    return m;
}

static KryptTensor krypt_tensor_relu(const KryptTensor* a) {
    KryptTensor out = krypt_zeros_like(a);
    for (int64_t i = 0; i < a->len; i++) krypt_put(&out, i, krypt_get(a, i) > 0.0 ? krypt_get(a, i) : 0.0);
    return out;
}

static KryptTensor krypt_tensor_sigmoid(const KryptTensor* a) {
    KryptTensor out = krypt_zeros_like(a);
    for (int64_t i = 0; i < a->len; i++) {
        double x = krypt_get(a, i);
        if (x >= 0.0) {
            double e = exp(-x);
            krypt_put(&out, i, 1.0 / (1.0 + e));
        } else {
            double e = exp(x);
            krypt_put(&out, i, e / (1.0 + e));
        }
    }
    return out;
}

static KryptTensor krypt_tensor_tanh(const KryptTensor* a) {
    KryptTensor out = krypt_zeros_like(a);
    for (int64_t i = 0; i < a->len; i++) krypt_put(&out, i, tanh(krypt_get(a, i)));
    return out;
}

static KryptTensor krypt_tensor_softmax(const KryptTensor* a) {
    KryptTensor out = krypt_zeros_like(a);
    for (int64_t r = 0; r < a->rows; r++) {
        int64_t base = r * a->cols;
        double mx = a->cols > 0 ? krypt_get(a, base + 0) : 0.0;
        for (int64_t c = 1; c < a->cols; c++) if (krypt_get(a, base + c) > mx) mx = krypt_get(a, base + c);
        double sum = 0.0;
        for (int64_t c = 0; c < a->cols; c++) {
            double v = exp(krypt_get(a, base + c) - mx);
            krypt_put(&out, base + c, v);
            sum += v;
        }
        if (sum > 0.0) {
            for (int64_t c = 0; c < a->cols; c++) krypt_put(&out, base + c, krypt_get(&out, base + c) / sum);
        }
    }
    return out;
}

static void krypt_tensor_sub_scaled_mut(KryptTensor* param, const KryptTensor* grad, double lr) {
    krypt_check_same_shape("sub_scaled_mut", param, grad);
    for (int64_t i = 0; i < param->len; i++) krypt_accum(param, i, -lr * krypt_get(grad, i));
}

static KryptTensor krypt_ml_slice_train(const KryptTensor* d, double ratio) {
    int64_t split = (int64_t)((double)d->rows * ratio);
    if (split < 0) split = 0;
    if (split > d->rows) split = d->rows;
    return krypt_tensor_slice_rows(d, 0, split);
}

static KryptTensor krypt_ml_slice_test(const KryptTensor* d, double ratio) {
    int64_t split = (int64_t)((double)d->rows * ratio);
    if (split < 0) split = 0;
    if (split > d->rows) split = d->rows;
    return krypt_tensor_slice_rows(d, split, d->rows);
}

static void krypt_ml_standardize(KryptTensor* t) {
    if (t->rows == 0 || t->cols == 0) return;
    for (int64_t c = 0; c < t->cols; c++) {
        double mean = 0.0;
        for (int64_t r = 0; r < t->rows; r++) mean += krypt_get(t, r * t->cols + c);
        mean /= (double)t->rows;
        double var = 0.0;
        for (int64_t r = 0; r < t->rows; r++) {
            double d = krypt_get(t, r * t->cols + c) - mean;
            var += d * d;
        }
        double std = sqrt(var / (double)t->rows);
        if (std < 1e-12) std = 1.0;
        for (int64_t r = 0; r < t->rows; r++) {
            krypt_put(t, r * t->cols + c, (krypt_get(t, r * t->cols + c) - mean) / std);
        }
    }
}

static void krypt_ml_minmax_scale(KryptTensor* t) {
    if (t->rows == 0 || t->cols == 0) return;
    for (int64_t c = 0; c < t->cols; c++) {
        double mn = krypt_get(t, c), mx = krypt_get(t, c);
        for (int64_t r = 1; r < t->rows; r++) {
            double v = krypt_get(t, r * t->cols + c);
            if (v < mn) mn = v;
            if (v > mx) mx = v;
        }
        double rng = mx - mn;
        if (rng < 1e-12) rng = 1.0;
        for (int64_t r = 0; r < t->rows; r++) {
            krypt_put(t, r * t->cols + c, (krypt_get(t, r * t->cols + c) - mn) / rng);
        }
    }
}

static double krypt_ml_mse(const KryptTensor* pred, const KryptTensor* target) {
    krypt_check_same_shape("mse", pred, target);
    if (pred->len == 0) return 0.0;
    double s = 0.0;
    for (int64_t i = 0; i < pred->len; i++) {
        double d = krypt_get(pred, i) - krypt_get(target, i);
        s += d * d;
    }
    return s / (double)pred->len;
}

static int64_t krypt_ml_class_index(double label, int64_t classes) {
    if (!isfinite(label) || label < 0.0 || label >= (double)classes || floor(label) != label) {
        fprintf(stderr, "panic: invalid target class index\n");
        exit(1);
    }
    return (int64_t)label;
}

static double krypt_ml_accuracy(const KryptTensor* logits, const KryptTensor* targets) {
    if (logits->rows == 0 || logits->cols == 0 || logits->rows != targets->rows ||
        (targets->cols != 1 && targets->cols != logits->cols)) {
        fprintf(stderr, "panic: accuracy shape mismatch\n");
        exit(1);
    }
    int64_t correct = 0;
    for (int64_t r = 0; r < logits->rows; r++) {
        if (logits->cols == 1 && targets->cols == 1) {
            int64_t pcls = krypt_get(logits, r) >= 0.5 ? 1 : 0;
            int64_t tcls = krypt_get(targets, r) >= 0.5 ? 1 : 0;
            if (pcls == tcls) correct++;
        } else {
            int64_t p_arg = 0;
            double p_best = krypt_get(logits, r * logits->cols);
            for (int64_t c = 1; c < logits->cols; c++) {
                double v = krypt_get(logits, r * logits->cols + c);
                if (v > p_best) { p_best = v; p_arg = c; }
            }
            int64_t t_arg = 0;
            if (targets->cols == 1) {
                t_arg = krypt_ml_class_index(krypt_get(targets, r), logits->cols);
            } else {
                double t_best = krypt_get(targets, r * targets->cols);
                for (int64_t c = 1; c < targets->cols; c++) {
                    double v = krypt_get(targets, r * targets->cols + c);
                    if (v > t_best) { t_best = v; t_arg = c; }
                }
            }
            if (p_arg == t_arg) correct++;
        }
    }
    return (double)correct / (double)logits->rows;
}

static void krypt_ml_adam_step(KryptTensor* param, const KryptTensor* grad, KryptTensor* m, KryptTensor* v, double lr, int64_t step) {
    krypt_check_same_shape("adam_step", param, grad);
    krypt_check_same_shape("adam_step_m", param, m);
    krypt_check_same_shape("adam_step_v", param, v);
    double b1 = 0.9, b2 = 0.999, eps = 1e-8;
    if (step < 1 || !isfinite(lr) || lr < 0.0) {
        fprintf(stderr, "panic: adam_step requires a positive step and finite nonnegative learning rate\n");
        exit(1);
    }
    double t = (double)step;
    double bc1 = 1.0 - pow(b1, t);
    double bc2 = 1.0 - pow(b2, t);
    for (int64_t i = 0; i < param->len; i++) {
        double g = krypt_get(grad, i);
        krypt_put(m, i, b1 * krypt_get(m, i) + (1.0 - b1) * g);
        krypt_put(v, i, b2 * krypt_get(v, i) + (1.0 - b2) * g * g);
        double mhat = krypt_get(m, i) / bc1;
        double vhat = krypt_get(v, i) / bc2;
        krypt_accum(param, i, -lr * mhat / (sqrt(vhat) + eps));
    }
}

static KryptTape krypt_tape_new(void) {
    KryptTape t = { NULL, 0, 0 };
    return t;
}

static KryptVar krypt_tape_push(KryptTape* tape, int32_t op, int64_t a, int64_t b, bool req_grad, KryptTensor val, KryptTensor aux) {
    if (tape->len == tape->cap) {
        int64_t nc = tape->cap == 0 ? 16 : tape->cap * 2;
        tape->nodes = (KryptTapeNode*)realloc(tape->nodes, (size_t)nc * sizeof(KryptTapeNode));
        tape->cap = nc;
    }
    // A missing buffer represents a zero gradient until a reverse path reaches it.
    KryptTensor g = { 0 };
    int64_t idx = tape->len++;
    tape->nodes[idx].op = op;
    tape->nodes[idx].a = a;
    tape->nodes[idx].b = b;
    tape->nodes[idx].requires_grad = req_grad;
    tape->nodes[idx].val = val;
    tape->nodes[idx].grad = g;
    tape->nodes[idx].aux = aux;
    return idx;
}

static KryptVar krypt_tape_leaf(KryptTape* tape, const KryptTensor* t, bool req_grad) {
    KryptTensor aux = { 0 };
    return krypt_tape_push(tape, 0, -1, -1, req_grad, krypt_tensor_clone(t), aux);
}

static void krypt_tape_chkvar(const KryptTape* tape, KryptVar v) {
    if (v < 0 || v >= tape->len) {
        fprintf(stderr, "panic: invalid Tape Var index %" PRId64 "\n", v);
        exit(1);
    }
}

static KryptVar krypt_tape_binary(KryptTape* tape, int32_t op, KryptVar a, KryptVar b) {
    krypt_tape_chkvar(tape, a);
    krypt_tape_chkvar(tape, b);
    const KryptTensor* va = &tape->nodes[a].val;
    const KryptTensor* vb = &tape->nodes[b].val;
    KryptTensor val;
    if (op == 1) val = krypt_tensor_add(va, vb);
    else if (op == 2) val = krypt_tensor_sub(va, vb);
    else val = krypt_tensor_mul(va, vb);
    KryptTensor aux = { 0 };
    bool rg = tape->nodes[a].requires_grad || tape->nodes[b].requires_grad;
    return krypt_tape_push(tape, op, a, b, rg, val, aux);
}

static KryptVar krypt_tape_matmul(KryptTape* tape, KryptVar a, KryptVar b) {
    krypt_tape_chkvar(tape, a);
    krypt_tape_chkvar(tape, b);
    KryptTensor val = krypt_tensor_matmul(&tape->nodes[a].val, &tape->nodes[b].val);
    KryptTensor aux = { 0 };
    bool rg = tape->nodes[a].requires_grad || tape->nodes[b].requires_grad;
    return krypt_tape_push(tape, 4, a, b, rg, val, aux);
}

static KryptVar krypt_tape_add_bias(KryptTape* tape, KryptVar a, KryptVar b) {
    krypt_tape_chkvar(tape, a);
    krypt_tape_chkvar(tape, b);
    KryptTensor val = krypt_tensor_add_bias(&tape->nodes[a].val, &tape->nodes[b].val);
    KryptTensor aux = { 0 };
    bool rg = tape->nodes[a].requires_grad || tape->nodes[b].requires_grad;
    return krypt_tape_push(tape, 5, a, b, rg, val, aux);
}

static KryptVar krypt_tape_unary(KryptTape* tape, int32_t op, KryptVar x) {
    krypt_tape_chkvar(tape, x);
    const KryptTensor* vx = &tape->nodes[x].val;
    KryptTensor val;
    if (op == 6) val = krypt_tensor_relu(vx);
    else if (op == 7) val = krypt_tensor_sigmoid(vx);
    else val = krypt_tensor_tanh(vx);
    KryptTensor aux = { 0 };
    return krypt_tape_push(tape, op, x, -1, tape->nodes[x].requires_grad, val, aux);
}

static KryptVar krypt_tape_mse_loss(KryptTape* tape, KryptVar a, KryptVar b) {
    krypt_tape_chkvar(tape, a);
    krypt_tape_chkvar(tape, b);
    double loss_val = krypt_ml_mse(&tape->nodes[a].val, &tape->nodes[b].val);
    KryptTensor val = krypt_tensor_zeros(1, 1);
    krypt_put(&val, 0, loss_val);
    KryptTensor aux = { 0 };
    bool rg = tape->nodes[a].requires_grad || tape->nodes[b].requires_grad;
    return krypt_tape_push(tape, 9, a, b, rg, val, aux);
}

static KryptVar krypt_tape_ce_loss(KryptTape* tape, KryptVar logits_v, KryptVar targets_v) {
    krypt_tape_chkvar(tape, logits_v);
    krypt_tape_chkvar(tape, targets_v);
    const KryptTensor* logits = &tape->nodes[logits_v].val;
    const KryptTensor* targets = &tape->nodes[targets_v].val;
    if (logits->rows != targets->rows || logits->rows == 0 || logits->cols < 2 ||
        (targets->cols != 1 && targets->cols != logits->cols)) {
        fprintf(stderr, "panic: Tape.cross_entropy_loss shape mismatch\n");
        exit(1);
    }
    KryptTensor probs = krypt_zeros_like(logits);
    double total = 0.0;
    for (int64_t r = 0; r < logits->rows; r++) {
        int64_t base = r * logits->cols;
        double mx = krypt_get(logits, base);
        for (int64_t c = 0; c < logits->cols; c++) {
            double x = krypt_get(logits, base + c);
            if (!isfinite(x)) {
                fprintf(stderr, "panic: non-finite cross-entropy logit\n");
                exit(1);
            }
            if (x > mx) mx = x;
        }
        double sum = 0.0;
        for (int64_t c = 0; c < logits->cols; c++) {
            double e = exp(krypt_get(logits, base + c) - mx);
            krypt_put(&probs, base + c, e);
            sum += e;
        }
        // Evaluate log-softmax from shifted logits, even if exp underflows.
        double log_sum = log(sum);
        int64_t cls = targets->cols == 1 ? krypt_ml_class_index(krypt_get(targets, r), logits->cols) : -1;
        double mass = 0.0;
        for (int64_t c = 0; c < logits->cols; c++) {
            double y = cls >= 0 ? (double)(c == cls) : krypt_get(targets, base + c);
            if (!isfinite(y) || y < 0.0 || y > 1.0) {
                fprintf(stderr, "panic: invalid cross-entropy target probability\n");
                exit(1);
            }
            mass += y;
            if (y > 0.0) total += y * ((mx - krypt_get(logits, base + c)) + log_sum);
            krypt_put(&probs, base + c, krypt_get(&probs, base + c) / sum);
        }
        if (fabs(mass - 1.0) > 1e-6) {
            fprintf(stderr, "panic: cross-entropy target row must sum to one\n");
            exit(1);
        }
    }
    KryptTensor val = krypt_tensor_zeros(1, 1);
    krypt_put(&val, 0, total / (double)logits->rows);
    bool rg = tape->nodes[logits_v].requires_grad || tape->nodes[targets_v].requires_grad;
    return krypt_tape_push(tape, 10, logits_v, targets_v, rg, val, probs);
}

static void krypt_tape_zero_grad(KryptTape* tape) {
    for (int64_t i = 0; i < tape->len; i++) {
        krypt_drop_Tensor(&tape->nodes[i].grad);
    }
}

static void krypt_tape_ensure_grad(KryptTapeNode* node) {
    if (!node->grad.data) {
        node->grad = krypt_zeros_like(&node->val);
    }
}

static void krypt_tape_backward(KryptTape* tape, KryptVar loss) {
    krypt_tape_chkvar(tape, loss);
    krypt_tape_zero_grad(tape);
    krypt_tape_ensure_grad(&tape->nodes[loss]);
    for (int64_t i = 0; i < tape->nodes[loss].grad.len; i++) {
        krypt_put(&tape->nodes[loss].grad, i, 1.0);
    }
    for (int64_t idx = loss; idx >= 0; idx--) {
        int32_t op = tape->nodes[idx].op;
        int64_t ia = tape->nodes[idx].a;
        int64_t ib = tape->nodes[idx].b;
        const KryptTensor* dout = &tape->nodes[idx].grad;
        int64_t n = tape->nodes[idx].val.len;
        if (op == 0 || !dout->data) continue;
        krypt_tape_ensure_grad(&tape->nodes[ia]);
        // Cross-entropy differentiates logits only. Other binary ops need both inputs.
        KryptTensor* ga = &tape->nodes[ia].grad;
        KryptTensor* gb = NULL;
        if (ib >= 0 && op != 10) {
            krypt_tape_ensure_grad(&tape->nodes[ib]);
            gb = &tape->nodes[ib].grad;
        }
        if (op == 1) {
            for (int64_t k = 0; k < n; k++) {
                krypt_accum(ga, k, krypt_get(dout, k));
                krypt_accum(gb, k, krypt_get(dout, k));
            }
        } else if (op == 2) {
            for (int64_t k = 0; k < n; k++) {
                krypt_accum(ga, k, krypt_get(dout, k));
                krypt_accum(gb, k, -krypt_get(dout, k));
            }
        } else if (op == 3) {
            const KryptTensor* va = &tape->nodes[ia].val;
            const KryptTensor* vb = &tape->nodes[ib].val;
            for (int64_t k = 0; k < n; k++) {
                krypt_accum(ga, k, krypt_get(dout, k) * krypt_get(vb, k));
                krypt_accum(gb, k, krypt_get(dout, k) * krypt_get(va, k));
            }
        } else if (op == 4) {
            const KryptTensor* va = &tape->nodes[ia].val;
            const KryptTensor* vb = &tape->nodes[ib].val;
            int64_t M = va->rows, K = va->cols, N = vb->cols;
            for (int64_t r = 0; r < M; r++) {
                for (int64_t k = 0; k < K; k++) {
                    double acc = 0.0;
                    for (int64_t c = 0; c < N; c++) {
                        acc += krypt_get(dout, r * N + c) * krypt_get(vb, k * N + c);
                    }
                    krypt_accum(ga, r * K + k, acc);
                }
            }
            for (int64_t k = 0; k < K; k++) {
                for (int64_t c = 0; c < N; c++) {
                    double acc = 0.0;
                    for (int64_t r = 0; r < M; r++) {
                        acc += krypt_get(va, r * K + k) * krypt_get(dout, r * N + c);
                    }
                    krypt_accum(gb, k * N + c, acc);
                }
            }
        } else if (op == 5) {
            const KryptTensor* va = &tape->nodes[ia].val;
            for (int64_t r = 0; r < va->rows; r++) {
                for (int64_t c = 0; c < va->cols; c++) {
                    double d = krypt_get(dout, r * va->cols + c);
                    krypt_accum(ga, r * va->cols + c, d);
                    krypt_accum(gb, c, d);
                }
            }
        } else if (op == 6) {
            const KryptTensor* vx = &tape->nodes[ia].val;
            for (int64_t k = 0; k < n; k++) if (krypt_get(vx, k) > 0.0) krypt_accum(ga, k, krypt_get(dout, k));
        } else if (op == 7) {
            const KryptTensor* y = &tape->nodes[idx].val;
            for (int64_t k = 0; k < n; k++) krypt_accum(ga, k, krypt_get(dout, k) * krypt_get(y, k) * (1.0 - krypt_get(y, k)));
        } else if (op == 8) {
            const KryptTensor* y = &tape->nodes[idx].val;
            for (int64_t k = 0; k < n; k++) krypt_accum(ga, k, krypt_get(dout, k) * (1.0 - krypt_get(y, k) * krypt_get(y, k)));
        } else if (op == 9) {
            const KryptTensor* va = &tape->nodes[ia].val;
            const KryptTensor* vb = &tape->nodes[ib].val;
            double scale = (va->len > 0) ? ((2.0 / (double)va->len) * krypt_get(dout, 0)) : 0.0;
            for (int64_t k = 0; k < va->len; k++) {
                double diff = krypt_get(va, k) - krypt_get(vb, k);
                krypt_accum(ga, k, scale * diff);
                krypt_accum(gb, k, -scale * diff);
            }
        } else if (op == 10) {
            const KryptTensor* probs = &tape->nodes[idx].aux;
            const KryptTensor* targets = &tape->nodes[ib].val;
            double inv_n = (probs->rows > 0) ? (krypt_get(dout, 0) / (double)probs->rows) : 0.0;
            for (int64_t r = 0; r < probs->rows; r++) {
                if (targets->cols == 1 && probs->cols > 1) {
                    int64_t cls = (int64_t)krypt_get(targets, r);
                    for (int64_t c = 0; c < probs->cols; c++) {
                        double tval = (c == cls) ? 1.0 : 0.0;
                        krypt_accum(ga, r * probs->cols + c, inv_n * (krypt_get(probs, r * probs->cols + c) - tval));
                    }
                } else {
                    int64_t base = r * probs->cols;
                    double mass = 0.0;
                    for (int64_t c = 0; c < probs->cols; c++) mass += krypt_get(targets, base + c);
                    for (int64_t c = 0; c < probs->cols; c++) {
                        krypt_accum(ga, base + c, inv_n * (mass * krypt_get(probs, base + c) - krypt_get(targets, base + c)));
                    }
                }
            }
        }
    }
}

static void krypt_tape_sgd_step(const KryptTape* tape, KryptTensor* param, KryptVar v, double lr) {
    krypt_tape_chkvar(tape, v);
    if (!tape->nodes[v].grad.data) {
        krypt_check_same_shape("sub_scaled_mut", param, &tape->nodes[v].val);
        return;
    }
    krypt_tensor_sub_scaled_mut(param, &tape->nodes[v].grad, lr);
}

static KryptTensor krypt_tape_value(const KryptTape* tape, KryptVar v) {
    krypt_tape_chkvar(tape, v);
    return krypt_tensor_clone(&tape->nodes[v].val);
}

static KryptTensor krypt_tape_grad(const KryptTape* tape, KryptVar v) {
    krypt_tape_chkvar(tape, v);
    const KryptTapeNode* node = &tape->nodes[v];
    if (!node->grad.data) return krypt_zeros_like(&node->val);
    return krypt_tensor_clone(&node->grad);
}
