#define ACCELERATE_NEW_LAPACK
#include <Accelerate/Accelerate.h>
#include <stdint.h>

// Row-major product for the on-device handwriting worker. Shape validation
// stays on both sides of the native boundary. Inputs are borrowed for this call.
uint64_t ttt_product(const float *a, size_t na, const float *b, size_t nb,
                     float *out, size_t nout, uint64_t m, uint64_t n, uint64_t k) {
    if (!m || !n || !k || m > 4096 || n > 65536 || k > 4096 ||
        m*k != na || k*n != nb || m*n != nout) return 0;
    cblas_sgemm(CblasRowMajor, CblasNoTrans, CblasNoTrans, (int)m, (int)n, (int)k,
                1.0f, a, (int)k, b, (int)n, 0.0f, out, (int)n);
    return 1;
}
