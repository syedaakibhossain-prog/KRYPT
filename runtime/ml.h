typedef struct {
    double* data;
    int64_t rows;
    int64_t cols;
    int64_t len;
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

static bool krypt_tensor_valid_shape(int64_t rows, int64_t cols) {
    return rows >= 0 && cols >= 0 && (cols == 0 || rows <= INT64_MAX / cols)
        && (uint64_t)(rows * cols) <= SIZE_MAX / sizeof(double);
}

static KryptTensor krypt_tensor_zeros(int64_t rows, int64_t cols) {
    if (!krypt_tensor_valid_shape(rows, cols)) {
        fprintf(stderr, "panic: invalid Tensor shape (%" PRId64 "x%" PRId64 ")\n", rows, cols);
        exit(1);
    }
    int64_t len = rows * cols;
    double* buf = len > 0 ? (double*)calloc((size_t)len, sizeof(double)) : NULL;
    if (len > 0 && !buf) {
        fprintf(stderr, "panic: Tensor allocation failed\n");
        exit(1);
    }
    KryptTensor out = { buf, rows, cols, len };
    return out;
}

static KryptTensor krypt_tensor_ones(int64_t rows, int64_t cols) {
    KryptTensor out = krypt_tensor_zeros(rows, cols);
    for (int64_t i = 0; i < out.len; i++) out.data[i] = 1.0;
    return out;
}

static KryptTensor krypt_tensor_eye(int64_t n) {
    KryptTensor out = krypt_tensor_zeros(n, n);
    for (int64_t i = 0; i < n; i++) out.data[i * n + i] = 1.0;
    return out;
}

static KryptTensor krypt_tensor_clone(const KryptTensor* t) {
    KryptTensor out = krypt_tensor_zeros(t->rows, t->cols);
    if (t->len > 0 && t->data) memcpy(out.data, t->data, (size_t)t->len * sizeof(double));
    return out;
}

static double krypt_ml_rand01(uint64_t* st) {
    *st = (*st * UINT64_C(6364136223846793005)) + UINT64_C(1442695040888963407);
    return (double)((*st >> 11) & UINT64_C(0x1fffffffffffff)) / 9007199254740992.0;
}

static KryptTensor krypt_tensor_uniform(int64_t rows, int64_t cols, double lo, double hi, int64_t seed) {
    KryptTensor out = krypt_tensor_zeros(rows, cols);
    uint64_t st = (uint64_t)seed ^ UINT64_C(0x9e3779b97f4a7c15);
    for (int64_t i = 0; i < out.len; i++) {
        out.data[i] = lo + (hi - lo) * krypt_ml_rand01(&st);
    }
    return out;
}

static KryptTensor krypt_tensor_randn(int64_t rows, int64_t cols, int64_t seed) {
    KryptTensor out = krypt_tensor_zeros(rows, cols);
    uint64_t st = (uint64_t)seed ^ UINT64_C(0x9e3779b97f4a7c15);
    for (int64_t i = 0; i < out.len; i += 2) {
        double u1 = krypt_ml_rand01(&st);
        if (u1 < 1e-12) u1 = 1e-12;
        double u2 = krypt_ml_rand01(&st);
        double mag = sqrt(-2.0 * log(u1));
        double z0 = mag * cos(6.283185307179586 * u2);
        double z1 = mag * sin(6.283185307179586 * u2);
        out.data[i] = z0;
        if (i + 1 < out.len) out.data[i + 1] = z1;
    }
    return out;
}

static double krypt_tensor_at(const KryptTensor* t, int64_t r, int64_t c) {
    if (r < 0 || r >= t->rows || c < 0 || c >= t->cols) {
        fprintf(stderr, "panic: Tensor.at(%" PRId64 ", %" PRId64 ") out of bounds for %" PRId64 "x%" PRId64 "\n", r, c, t->rows, t->cols);
        exit(1);
    }
    return t->data[r * t->cols + c];
}

static void krypt_tensor_set(KryptTensor* t, int64_t r, int64_t c, double val) {
    if (r < 0 || r >= t->rows || c < 0 || c >= t->cols) {
        fprintf(stderr, "panic: Tensor.set(%" PRId64 ", %" PRId64 ") out of bounds for %" PRId64 "x%" PRId64 "\n", r, c, t->rows, t->cols);
        exit(1);
    }
    t->data[r * t->cols + c] = val;
}

static KryptTensor krypt_tensor_slice_rows(const KryptTensor* t, int64_t start, int64_t end) {
    if (start < 0 || end < start || end > t->rows) {
        fprintf(stderr, "panic: Tensor.slice_rows(%" PRId64 ", %" PRId64 ") invalid for %" PRId64 " rows\n", start, end, t->rows);
        exit(1);
    }
    int64_t nr = end - start;
    KryptTensor out = krypt_tensor_zeros(nr, t->cols);
    if (out.len > 0) memcpy(out.data, t->data + start * t->cols, (size_t)out.len * sizeof(double));
    return out;
}

static KryptTensor krypt_tensor_transpose(const KryptTensor* t) {
    KryptTensor out = krypt_tensor_zeros(t->cols, t->rows);
    for (int64_t r = 0; r < t->rows; r++) {
        for (int64_t c = 0; c < t->cols; c++) {
            out.data[c * t->rows + r] = t->data[r * t->cols + c];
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
    KryptTensor out = krypt_tensor_zeros(a->rows, a->cols);
    for (int64_t i = 0; i < out.len; i++) out.data[i] = a->data[i] + b->data[i];
    return out;
}

static KryptTensor krypt_tensor_sub(const KryptTensor* a, const KryptTensor* b) {
    krypt_check_same_shape("sub", a, b);
    KryptTensor out = krypt_tensor_zeros(a->rows, a->cols);
    for (int64_t i = 0; i < out.len; i++) out.data[i] = a->data[i] - b->data[i];
    return out;
}

static KryptTensor krypt_tensor_mul(const KryptTensor* a, const KryptTensor* b) {
    krypt_check_same_shape("mul", a, b);
    KryptTensor out = krypt_tensor_zeros(a->rows, a->cols);
    for (int64_t i = 0; i < out.len; i++) out.data[i] = a->data[i] * b->data[i];
    return out;
}

static KryptTensor krypt_tensor_div(const KryptTensor* a, const KryptTensor* b) {
    krypt_check_same_shape("div", a, b);
    KryptTensor out = krypt_tensor_zeros(a->rows, a->cols);
    for (int64_t i = 0; i < out.len; i++) out.data[i] = a->data[i] / b->data[i];
    return out;
}

static KryptTensor krypt_tensor_scale(const KryptTensor* a, double s) {
    KryptTensor out = krypt_tensor_zeros(a->rows, a->cols);
    for (int64_t i = 0; i < out.len; i++) out.data[i] = a->data[i] * s;
    return out;
}

static KryptTensor krypt_tensor_add_bias(const KryptTensor* a, const KryptTensor* bias) {
    if (bias->rows != 1 || bias->cols != a->cols) {
        fprintf(stderr, "panic: Tensor.add_bias expected (1x%" PRId64 ") bias, got (%" PRId64 "x%" PRId64 ")\n", a->cols, bias->rows, bias->cols);
        exit(1);
    }
    KryptTensor out = krypt_tensor_zeros(a->rows, a->cols);
    for (int64_t r = 0; r < a->rows; r++) {
        for (int64_t c = 0; c < a->cols; c++) {
            out.data[r * a->cols + c] = a->data[r * a->cols + c] + bias->data[c];
        }
    }
    return out;
}

static KryptTensor krypt_tensor_matmul(const KryptTensor* a, const KryptTensor* b) {
    if (a->cols != b->rows) {
        fprintf(stderr, "panic: Tensor.matmul shape mismatch (%" PRId64 "x%" PRId64 " * %" PRId64 "x%" PRId64 ")\n", a->rows, a->cols, b->rows, b->cols);
        exit(1);
    }
    KryptTensor out = krypt_tensor_zeros(a->rows, b->cols);
    for (int64_t r = 0; r < a->rows; r++) {
        for (int64_t k = 0; k < a->cols; k++) {
            double aik = a->data[r * a->cols + k];
            for (int64_t c = 0; c < b->cols; c++) {
                out.data[r * b->cols + c] += aik * b->data[k * b->cols + c];
            }
        }
    }
    return out;
}

static double krypt_tensor_sum(const KryptTensor* a) {
    double s = 0.0;
    for (int64_t i = 0; i < a->len; i++) s += a->data[i];
    return s;
}

static double krypt_tensor_mean(const KryptTensor* a) {
    return a->len > 0 ? krypt_tensor_sum(a) / (double)a->len : 0.0;
}

static double krypt_tensor_min(const KryptTensor* a) {
    if (a->len == 0) return 0.0;
    double m = a->data[0];
    for (int64_t i = 1; i < a->len; i++) if (a->data[i] < m) m = a->data[i];
    return m;
}

static double krypt_tensor_max(const KryptTensor* a) {
    if (a->len == 0) return 0.0;
    double m = a->data[0];
    for (int64_t i = 1; i < a->len; i++) if (a->data[i] > m) m = a->data[i];
    return m;
}

static KryptTensor krypt_tensor_relu(const KryptTensor* a) {
    KryptTensor out = krypt_tensor_zeros(a->rows, a->cols);
    for (int64_t i = 0; i < a->len; i++) out.data[i] = a->data[i] > 0.0 ? a->data[i] : 0.0;
    return out;
}

static KryptTensor krypt_tensor_sigmoid(const KryptTensor* a) {
    KryptTensor out = krypt_tensor_zeros(a->rows, a->cols);
    for (int64_t i = 0; i < a->len; i++) {
        double x = a->data[i];
        if (x >= 0.0) {
            double e = exp(-x);
            out.data[i] = 1.0 / (1.0 + e);
        } else {
            double e = exp(x);
            out.data[i] = e / (1.0 + e);
        }
    }
    return out;
}

static KryptTensor krypt_tensor_tanh(const KryptTensor* a) {
    KryptTensor out = krypt_tensor_zeros(a->rows, a->cols);
    for (int64_t i = 0; i < a->len; i++) out.data[i] = tanh(a->data[i]);
    return out;
}

static KryptTensor krypt_tensor_softmax(const KryptTensor* a) {
    KryptTensor out = krypt_tensor_zeros(a->rows, a->cols);
    for (int64_t r = 0; r < a->rows; r++) {
        double* row_in = a->data + r * a->cols;
        double* row_out = out.data + r * out.cols;
        double mx = a->cols > 0 ? row_in[0] : 0.0;
        for (int64_t c = 1; c < a->cols; c++) if (row_in[c] > mx) mx = row_in[c];
        double sum = 0.0;
        for (int64_t c = 0; c < a->cols; c++) {
            double v = exp(row_in[c] - mx);
            row_out[c] = v;
            sum += v;
        }
        if (sum > 0.0) {
            for (int64_t c = 0; c < a->cols; c++) row_out[c] /= sum;
        }
    }
    return out;
}

static void krypt_tensor_sub_scaled_mut(KryptTensor* param, const KryptTensor* grad, double lr) {
    krypt_check_same_shape("sub_scaled_mut", param, grad);
    for (int64_t i = 0; i < param->len; i++) param->data[i] -= lr * grad->data[i];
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
        for (int64_t r = 0; r < t->rows; r++) mean += t->data[r * t->cols + c];
        mean /= (double)t->rows;
        double var = 0.0;
        for (int64_t r = 0; r < t->rows; r++) {
            double d = t->data[r * t->cols + c] - mean;
            var += d * d;
        }
        double std = sqrt(var / (double)t->rows);
        if (std < 1e-12) std = 1.0;
        for (int64_t r = 0; r < t->rows; r++) {
            t->data[r * t->cols + c] = (t->data[r * t->cols + c] - mean) / std;
        }
    }
}

static void krypt_ml_minmax_scale(KryptTensor* t) {
    if (t->rows == 0 || t->cols == 0) return;
    for (int64_t c = 0; c < t->cols; c++) {
        double mn = t->data[c], mx = t->data[c];
        for (int64_t r = 1; r < t->rows; r++) {
            double v = t->data[r * t->cols + c];
            if (v < mn) mn = v;
            if (v > mx) mx = v;
        }
        double rng = mx - mn;
        if (rng < 1e-12) rng = 1.0;
        for (int64_t r = 0; r < t->rows; r++) {
            t->data[r * t->cols + c] = (t->data[r * t->cols + c] - mn) / rng;
        }
    }
}

static double krypt_ml_mse(const KryptTensor* pred, const KryptTensor* target) {
    krypt_check_same_shape("mse", pred, target);
    if (pred->len == 0) return 0.0;
    double s = 0.0;
    for (int64_t i = 0; i < pred->len; i++) {
        double d = pred->data[i] - target->data[i];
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
            int64_t pcls = logits->data[r] >= 0.5 ? 1 : 0;
            int64_t tcls = targets->data[r] >= 0.5 ? 1 : 0;
            if (pcls == tcls) correct++;
        } else {
            int64_t p_arg = 0;
            double p_best = logits->data[r * logits->cols];
            for (int64_t c = 1; c < logits->cols; c++) {
                double v = logits->data[r * logits->cols + c];
                if (v > p_best) { p_best = v; p_arg = c; }
            }
            int64_t t_arg = 0;
            if (targets->cols == 1) {
                t_arg = krypt_ml_class_index(targets->data[r], logits->cols);
            } else {
                double t_best = targets->data[r * targets->cols];
                for (int64_t c = 1; c < targets->cols; c++) {
                    double v = targets->data[r * targets->cols + c];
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
        double g = grad->data[i];
        m->data[i] = b1 * m->data[i] + (1.0 - b1) * g;
        v->data[i] = b2 * v->data[i] + (1.0 - b2) * g * g;
        double mhat = m->data[i] / bc1;
        double vhat = v->data[i] / bc2;
        param->data[i] -= lr * mhat / (sqrt(vhat) + eps);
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
    KryptTensor g = krypt_tensor_zeros(val.rows, val.cols);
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
    KryptTensor aux = { NULL, 0, 0, 0 };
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
    KryptTensor aux = { NULL, 0, 0, 0 };
    bool rg = tape->nodes[a].requires_grad || tape->nodes[b].requires_grad;
    return krypt_tape_push(tape, op, a, b, rg, val, aux);
}

static KryptVar krypt_tape_matmul(KryptTape* tape, KryptVar a, KryptVar b) {
    krypt_tape_chkvar(tape, a);
    krypt_tape_chkvar(tape, b);
    KryptTensor val = krypt_tensor_matmul(&tape->nodes[a].val, &tape->nodes[b].val);
    KryptTensor aux = { NULL, 0, 0, 0 };
    bool rg = tape->nodes[a].requires_grad || tape->nodes[b].requires_grad;
    return krypt_tape_push(tape, 4, a, b, rg, val, aux);
}

static KryptVar krypt_tape_add_bias(KryptTape* tape, KryptVar a, KryptVar b) {
    krypt_tape_chkvar(tape, a);
    krypt_tape_chkvar(tape, b);
    KryptTensor val = krypt_tensor_add_bias(&tape->nodes[a].val, &tape->nodes[b].val);
    KryptTensor aux = { NULL, 0, 0, 0 };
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
    KryptTensor aux = { NULL, 0, 0, 0 };
    return krypt_tape_push(tape, op, x, -1, tape->nodes[x].requires_grad, val, aux);
}

static KryptVar krypt_tape_mse_loss(KryptTape* tape, KryptVar a, KryptVar b) {
    krypt_tape_chkvar(tape, a);
    krypt_tape_chkvar(tape, b);
    double loss_val = krypt_ml_mse(&tape->nodes[a].val, &tape->nodes[b].val);
    KryptTensor val = krypt_tensor_zeros(1, 1);
    val.data[0] = loss_val;
    KryptTensor aux = { NULL, 0, 0, 0 };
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
    KryptTensor probs = krypt_tensor_zeros(logits->rows, logits->cols);
    double total = 0.0;
    for (int64_t r = 0; r < logits->rows; r++) {
        int64_t base = r * logits->cols;
        double mx = logits->data[base];
        for (int64_t c = 0; c < logits->cols; c++) {
            double x = logits->data[base + c];
            if (!isfinite(x)) {
                fprintf(stderr, "panic: non-finite cross-entropy logit\n");
                exit(1);
            }
            if (x > mx) mx = x;
        }
        double sum = 0.0;
        for (int64_t c = 0; c < logits->cols; c++) {
            double e = exp(logits->data[base + c] - mx);
            probs.data[base + c] = e;
            sum += e;
        }
        // Evaluate log-softmax from shifted logits, even if exp underflows.
        double log_sum = log(sum);
        int64_t cls = targets->cols == 1 ? krypt_ml_class_index(targets->data[r], logits->cols) : -1;
        double mass = 0.0;
        for (int64_t c = 0; c < logits->cols; c++) {
            double y = cls >= 0 ? (double)(c == cls) : targets->data[base + c];
            if (!isfinite(y) || y < 0.0 || y > 1.0) {
                fprintf(stderr, "panic: invalid cross-entropy target probability\n");
                exit(1);
            }
            mass += y;
            if (y > 0.0) total += y * ((mx - logits->data[base + c]) + log_sum);
            probs.data[base + c] /= sum;
        }
        if (fabs(mass - 1.0) > 1e-6) {
            fprintf(stderr, "panic: cross-entropy target row must sum to one\n");
            exit(1);
        }
    }
    KryptTensor val = krypt_tensor_zeros(1, 1);
    val.data[0] = total / (double)logits->rows;
    bool rg = tape->nodes[logits_v].requires_grad || tape->nodes[targets_v].requires_grad;
    return krypt_tape_push(tape, 10, logits_v, targets_v, rg, val, probs);
}

static void krypt_tape_zero_grad(KryptTape* tape) {
    for (int64_t i = 0; i < tape->len; i++) {
        if (tape->nodes[i].grad.data && tape->nodes[i].grad.len > 0) {
            memset(tape->nodes[i].grad.data, 0, (size_t)tape->nodes[i].grad.len * sizeof(double));
        }
    }
}

static void krypt_tape_backward(KryptTape* tape, KryptVar loss) {
    krypt_tape_chkvar(tape, loss);
    krypt_tape_zero_grad(tape);
    for (int64_t i = 0; i < tape->nodes[loss].grad.len; i++) {
        tape->nodes[loss].grad.data[i] = 1.0;
    }
    for (int64_t idx = loss; idx >= 0; idx--) {
        int32_t op = tape->nodes[idx].op;
        int64_t ia = tape->nodes[idx].a;
        int64_t ib = tape->nodes[idx].b;
        const double* dout = tape->nodes[idx].grad.data;
        int64_t n = tape->nodes[idx].val.len;
        if (op == 0) continue;
        if (op == 1) {
            double* ga = tape->nodes[ia].grad.data;
            double* gb = tape->nodes[ib].grad.data;
            for (int64_t k = 0; k < n; k++) { ga[k] += dout[k]; gb[k] += dout[k]; }
        } else if (op == 2) {
            double* ga = tape->nodes[ia].grad.data;
            double* gb = tape->nodes[ib].grad.data;
            for (int64_t k = 0; k < n; k++) { ga[k] += dout[k]; gb[k] -= dout[k]; }
        } else if (op == 3) {
            const double* va = tape->nodes[ia].val.data;
            const double* vb = tape->nodes[ib].val.data;
            double* ga = tape->nodes[ia].grad.data;
            double* gb = tape->nodes[ib].grad.data;
            for (int64_t k = 0; k < n; k++) { ga[k] += dout[k] * vb[k]; gb[k] += dout[k] * va[k]; }
        } else if (op == 4) {
            const KryptTensor* va = &tape->nodes[ia].val;
            const KryptTensor* vb = &tape->nodes[ib].val;
            const KryptTensor* gd = &tape->nodes[idx].grad;
            double* ga = tape->nodes[ia].grad.data;
            double* gb = tape->nodes[ib].grad.data;
            int64_t M = va->rows, K = va->cols, N = vb->cols;
            for (int64_t r = 0; r < M; r++) {
                for (int64_t k = 0; k < K; k++) {
                    double acc = 0.0;
                    for (int64_t c = 0; c < N; c++) {
                        acc += gd->data[r * N + c] * vb->data[k * N + c];
                    }
                    ga[r * K + k] += acc;
                }
            }
            for (int64_t k = 0; k < K; k++) {
                for (int64_t c = 0; c < N; c++) {
                    double acc = 0.0;
                    for (int64_t r = 0; r < M; r++) {
                        acc += va->data[r * K + k] * gd->data[r * N + c];
                    }
                    gb[k * N + c] += acc;
                }
            }
        } else if (op == 5) {
            const KryptTensor* va = &tape->nodes[ia].val;
            double* ga = tape->nodes[ia].grad.data;
            double* gb = tape->nodes[ib].grad.data;
            for (int64_t r = 0; r < va->rows; r++) {
                for (int64_t c = 0; c < va->cols; c++) {
                    double d = dout[r * va->cols + c];
                    ga[r * va->cols + c] += d;
                    gb[c] += d;
                }
            }
        } else if (op == 6) {
            const double* vx = tape->nodes[ia].val.data;
            double* gx = tape->nodes[ia].grad.data;
            for (int64_t k = 0; k < n; k++) if (vx[k] > 0.0) gx[k] += dout[k];
        } else if (op == 7) {
            const double* y = tape->nodes[idx].val.data;
            double* gx = tape->nodes[ia].grad.data;
            for (int64_t k = 0; k < n; k++) gx[k] += dout[k] * y[k] * (1.0 - y[k]);
        } else if (op == 8) {
            const double* y = tape->nodes[idx].val.data;
            double* gx = tape->nodes[ia].grad.data;
            for (int64_t k = 0; k < n; k++) gx[k] += dout[k] * (1.0 - y[k] * y[k]);
        } else if (op == 9) {
            const KryptTensor* va = &tape->nodes[ia].val;
            const KryptTensor* vb = &tape->nodes[ib].val;
            double* ga = tape->nodes[ia].grad.data;
            double* gb = tape->nodes[ib].grad.data;
            double scale = (va->len > 0) ? ((2.0 / (double)va->len) * dout[0]) : 0.0;
            for (int64_t k = 0; k < va->len; k++) {
                double diff = va->data[k] - vb->data[k];
                ga[k] += scale * diff;
                gb[k] -= scale * diff;
            }
        } else if (op == 10) {
            const KryptTensor* probs = &tape->nodes[idx].aux;
            const KryptTensor* targets = &tape->nodes[ib].val;
            double* ga = tape->nodes[ia].grad.data;
            double inv_n = (probs->rows > 0) ? (dout[0] / (double)probs->rows) : 0.0;
            for (int64_t r = 0; r < probs->rows; r++) {
                if (targets->cols == 1 && probs->cols > 1) {
                    int64_t cls = (int64_t)targets->data[r];
                    for (int64_t c = 0; c < probs->cols; c++) {
                        double tval = (c == cls) ? 1.0 : 0.0;
                        ga[r * probs->cols + c] += inv_n * (probs->data[r * probs->cols + c] - tval);
                    }
                } else {
                    int64_t base = r * probs->cols;
                    double mass = 0.0;
                    for (int64_t c = 0; c < probs->cols; c++) mass += targets->data[base + c];
                    for (int64_t c = 0; c < probs->cols; c++) {
                        ga[base + c] += inv_n * (mass * probs->data[base + c] - targets->data[base + c]);
                    }
                }
            }
        }
    }
}

static void krypt_tape_sgd_step(const KryptTape* tape, KryptTensor* param, KryptVar v, double lr) {
    krypt_tape_chkvar(tape, v);
    krypt_tensor_sub_scaled_mut(param, &tape->nodes[v].grad, lr);
}

static KryptTensor krypt_tape_value(const KryptTape* tape, KryptVar v) {
    krypt_tape_chkvar(tape, v);
    return krypt_tensor_clone(&tape->nodes[v].val);
}

static KryptTensor krypt_tape_grad(const KryptTape* tape, KryptVar v) {
    krypt_tape_chkvar(tape, v);
    return krypt_tensor_clone(&tape->nodes[v].grad);
}
