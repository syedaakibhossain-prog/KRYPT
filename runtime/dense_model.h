/* Owned snapshots for sequential dense inference. Codes are part of KDENSE01. */
enum { KRYPT_LINEAR = 1, KRYPT_RELU, KRYPT_TANH, KRYPT_SIGMOID, KRYPT_SOFTMAX };

typedef struct {
    KryptTensor weights;
    KryptTensor bias;
    int activation;
} KryptDenseLayer;

typedef struct {
    KryptDenseLayer* layers;
    size_t len, cap;
} KryptDenseModel;

static void krypt_drop_DenseModel(KryptDenseModel* model) {
    for (size_t i = 0; i < model->len; i++) {
        krypt_drop_Tensor(&model->layers[i].weights);
        krypt_drop_Tensor(&model->layers[i].bias);
    }
    free(model->layers);
    *model = (KryptDenseModel){0};
}

// Check shape before copying. On success the caller fills the reserved slot.
static const char* krypt_dense_reserve(KryptDenseModel* model, const KryptTensor* w, const KryptTensor* b) {
    if (w->rows <= 0 || w->cols <= 0 || b->rows != 1 || b->cols != w->cols)
        return "DenseModel expects nonempty weights and a 1 x output bias";
    if (model->len && model->layers[model->len - 1].weights.cols != w->rows)
        return "DenseModel layer dimensions do not match";
    if (model->len == model->cap) {
        if (model->cap > SIZE_MAX / sizeof(KryptDenseLayer) / 2) return "too many dense layers";
        size_t cap = model->cap ? model->cap * 2 : 4;
        KryptDenseLayer* layers = (KryptDenseLayer*)realloc(model->layers, cap * sizeof(*layers));
        if (!layers) return "cannot allocate dense layers";
        model->layers = layers;
        model->cap = cap;
    }
    return NULL;
}

static const char* krypt_dense_add(KryptDenseModel* model, const KryptTensor* w,
                                   const KryptTensor* b, const char* activation) {
    int code;
    if (!strcmp(activation, "linear")) code = KRYPT_LINEAR;
    else if (!strcmp(activation, "relu")) code = KRYPT_RELU;
    else if (!strcmp(activation, "tanh")) code = KRYPT_TANH;
    else if (!strcmp(activation, "sigmoid")) code = KRYPT_SIGMOID;
    else if (!strcmp(activation, "softmax")) code = KRYPT_SOFTMAX;
    else return "unknown DenseModel activation";
    const char* error = krypt_dense_reserve(model, w, b);
    if (error) return error;
    model->layers[model->len++] = (KryptDenseLayer){krypt_tensor_clone(w), krypt_tensor_clone(b), code};
    return NULL;
}

static const char* krypt_dense_predict(const KryptDenseModel* model, const KryptTensor* input, KryptTensor* out) {
    if (!model->len) return "cannot predict with an empty DenseModel";
    if (input->cols != model->layers[0].weights.rows) return "DenseModel input width mismatch";
    KryptTensor current = {0};
    for (size_t i = 0; i < model->len; i++) {
        const KryptDenseLayer* layer = &model->layers[i];
        const KryptTensor* x = i ? &current : input;
        bool f32 = x->is_f32 && layer->weights.is_f32 && layer->bias.is_f32;
        if (!krypt_tensor_valid_shape(x->rows, layer->weights.cols, f32)) {
            krypt_drop_Tensor(&current);
            return "DenseModel output shape overflow";
        }
        KryptTensor product = krypt_tensor_matmul(x, &layer->weights);
        krypt_drop_Tensor(&current);
        KryptTensor z = krypt_tensor_add_bias(&product, &layer->bias);
        krypt_drop_Tensor(&product);
        switch (layer->activation) {
            case KRYPT_LINEAR: current = z; continue;
            case KRYPT_RELU: current = krypt_tensor_relu(&z); break;
            case KRYPT_TANH: current = krypt_tensor_tanh(&z); break;
            case KRYPT_SIGMOID: current = krypt_tensor_sigmoid(&z); break;
            case KRYPT_SOFTMAX: current = krypt_tensor_softmax(&z); break;
            default: krypt_drop_Tensor(&z); return "invalid DenseModel activation";
        }
        krypt_drop_Tensor(&z);
    }
    *out = current;
    return NULL;
}
