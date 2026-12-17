/* Tensor records are also embedded in dense models. Validate dimensions and
   read in growing chunks so a short file cannot force a huge allocation. */
static const char* krypt_read_record(FILE* file, KryptTensor* out) {
    char header[8];
    if (fread(header, 1, 8, file) != 8 ||
        (memcmp(header, "KTENSOR1", 8) != 0 && memcmp(header, "KTENSOR2", 8) != 0))
        return "invalid tensor file header";
    bool is_f32 = header[7] == '2';
    int64_t dims[2];
    if (fread(dims, sizeof(int64_t), 2, file) != 2 || !krypt_tensor_valid_shape(dims[0], dims[1], is_f32))
        return "corrupt tensor dimensions";
    int64_t len = dims[0] * dims[1];
    size_t bytes = (size_t)len * krypt_tensor_width(is_f32);
    unsigned char* data = NULL;
    for (size_t pos = 0; pos < bytes;) {
        size_t chunk = pos ? pos : 65536;
        if (chunk > bytes - pos) chunk = bytes - pos;
        unsigned char* next = (unsigned char*)realloc(data, pos + chunk);
        if (!next) {
            free(data);
            return "cannot allocate tensor payload";
        }
        data = next;
        if (fread(data + pos, 1, chunk, file) != chunk) {
            free(data);
            return "truncated tensor payload";
        }
        pos += chunk;
    }
    *out = (KryptTensor){data, dims[0], dims[1], len, is_f32};
    return NULL;
}

static bool krypt_write_record(FILE* file, const KryptTensor* t) {
    int64_t dims[2] = {t->rows, t->cols};
    size_t len = (size_t)t->len;
    return fwrite(t->is_f32 ? "KTENSOR2" : "KTENSOR1", 1, 8, file) == 8 &&
        fwrite(dims, sizeof(int64_t), 2, file) == 2 &&
        (!len || fwrite(t->data, krypt_tensor_width(t->is_f32), len, file) == len);
}

static const char* krypt_read_tensor(const char* path, KryptTensor* out) {
    FILE* file = fopen(path, "rb");
    if (!file) return "failed to open tensor file";
    const char* error = krypt_read_record(file, out);
    fclose(file);
    return error;
}

static const char* krypt_write_tensor(const KryptTensor* t, const char* path) {
    FILE* file = fopen(path, "wb");
    if (!file) return "failed to open file for writing tensor";
    bool ok = krypt_write_record(file, t);
    if (fclose(file) != 0 || !ok) return "failed writing tensor binary";
    return NULL;
}

static const char* krypt_write_model(const KryptDenseModel* model, const char* path) {
    if (!model->len) return "cannot save an empty DenseModel";
    FILE* file = fopen(path, "wb");
    if (!file) return "failed to open model for writing";
    bool ok = fwrite("KDENSE01", 1, 8, file) == 8;
    for (size_t i = 0; ok && i < model->len; i++) {
        const KryptDenseLayer* layer = &model->layers[i];
        ok = fputc(layer->activation, file) != EOF &&
            krypt_write_record(file, &layer->weights) && krypt_write_record(file, &layer->bias);
    }
    if (ok) ok = fputc(0, file) != EOF;
    if (fclose(file) != 0 || !ok) return "failed writing DenseModel";
    return NULL;
}

static const char* krypt_read_model(const char* path, KryptDenseModel* out) {
    FILE* file = fopen(path, "rb");
    if (!file) return "failed to open model file";
    KryptDenseModel model = {0};
    const char* error = NULL;
    char magic[8];
    if (fread(magic, 1, 8, file) != 8 || memcmp(magic, "KDENSE01", 8))
        error = "invalid DenseModel header";
    while (!error) {
        int code = fgetc(file);
        if (code == 0) {
            if (!model.len || fgetc(file) != EOF || ferror(file)) error = "invalid DenseModel ending";
            break;
        }
        if (code < KRYPT_LINEAR || code > KRYPT_SOFTMAX) {
            error = "missing or invalid DenseModel activation";
            break;
        }
        KryptDenseLayer layer = {0};
        layer.activation = code;
        error = krypt_read_record(file, &layer.weights);
        if (!error) error = krypt_read_record(file, &layer.bias);
        if (!error) error = krypt_dense_reserve(&model, &layer.weights, &layer.bias);
        if (error) {
            krypt_drop_Tensor(&layer.weights);
            krypt_drop_Tensor(&layer.bias);
            break;
        }
        model.layers[model.len++] = layer;
    }
    fclose(file);
    if (error) krypt_drop_DenseModel(&model);
    else *out = model;
    return error;
}

static const char* krypt_read_csv(const char* path, bool has_header, KryptTensor* out) {
    FILE* f = fopen(path, "rb");
    if (!f) { return "failed to open CSV file"; }
    size_t vals_len = 0, vals_cap = 128;
    double* vals = (double*)malloc(vals_cap * sizeof(double));
    size_t line_cap = 256;
    char* line = (char*)malloc(line_cap);
    if (!vals || !line) {
        free(vals); free(line); fclose(f);
        return "out of memory";
    }
    int64_t rows = 0, cols = -1;
    bool skipped_header = !has_header;
    while (1) {
        size_t llen = 0;
        int ch;
        while ((ch = fgetc(f)) != EOF && ch != '\n') {
            if (ch == '\r') continue;
            if (llen + 2 >= line_cap) {
                char* next = line_cap <= SIZE_MAX / 2 ? (char*)realloc(line, line_cap * 2) : NULL;
                if (!next) {
                    free(vals); free(line); fclose(f);
                    return "out of memory";
                }
                line_cap *= 2;
                line = next;
            }
            line[llen++] = (char)ch;
        }
        if (llen == 0 && ch == EOF) break;
        line[llen] = '\0';
        bool blank = true;
        for (size_t i = 0; i < llen; i++) {
            if (line[i] != ' ' && line[i] != '\t') { blank = false; break; }
        }
        if (blank) {
            if (ch == EOF) break;
            continue;
        }
        if (!skipped_header) {
            skipped_header = true;
            if (ch == EOF) break;
            continue;
        }
        int64_t row_cols = 0;
        char* p = line;
        while (*p) {
            char* endp = NULL;
            double v = strtod(p, &endp);
            if (endp == p) {
                free(vals); free(line); fclose(f);
                return "invalid numeric entry in CSV";
            }
            if (vals_len == vals_cap) {
                double* next = vals_cap <= SIZE_MAX / sizeof(double) / 2
                    ? (double*)realloc(vals, vals_cap * 2 * sizeof(double)) : NULL;
                if (!next) {
                    free(vals); free(line); fclose(f);
                    return "out of memory";
                }
                vals_cap *= 2;
                vals = next;
            }
            vals[vals_len++] = v;
            row_cols++;
            p = endp;
            while (*p == ' ' || *p == '\t') p++;
            if (*p == ',') { p++; }
            else if (*p == '\0') { break; }
            else {
                free(vals); free(line); fclose(f);
                return "malformed delimiter in CSV";
            }
        }
        if (cols < 0) cols = row_cols;
        else if (row_cols != cols) {
            free(vals); free(line); fclose(f);
            return "inconsistent column count in CSV";
        }
        rows++;
        if (ch == EOF) break;
    }
    free(line);
    int failed = ferror(f);
    if (fclose(f) != 0 || failed) {
        free(vals);
        return "failed to read CSV";
    }
    if (rows <= 0 || cols <= 0) {
        free(vals);
        return "CSV contains no data rows";
    }
    if (!krypt_tensor_valid_shape(rows, cols, false) || (size_t)(rows * cols) != vals_len) {
        free(vals);
        return "invalid CSV dimensions";
    }
    *out = (KryptTensor){ vals, rows, cols, (int64_t)vals_len, false };
    return NULL;
}
