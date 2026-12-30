#include <stdint.h>
#include <stddef.h>

/* Freestanding C (-O3) fast ARGB span fill & alpha blend for XenithraOS */

void c_fast_fill_span(uint32_t *dst, size_t count, uint32_t argb) {
    for (size_t i = 0; i < count; i++) {
        dst[i] = argb;
    }
}

void c_fast_blend_span(uint32_t *dst, size_t count, uint32_t src_argb) {
    uint32_t a = (src_argb >> 24) & 0xFFu;
    if (a == 0u) return;
    if (a == 255u) {
        c_fast_fill_span(dst, count, src_argb);
        return;
    }
    uint32_t inv_a = 255u - a;
    uint32_t sr = (src_argb >> 16) & 0xFFu;
    uint32_t sg = (src_argb >> 8) & 0xFFu;
    uint32_t sb = src_argb & 0xFFu;

    for (size_t i = 0; i < count; i++) {
        uint32_t d = dst[i];
        uint32_t dr = (d >> 16) & 0xFFu;
        uint32_t dg = (d >> 8) & 0xFFu;
        uint32_t db = d & 0xFFu;
        uint32_t r = (sr * a + dr * inv_a) / 255u;
        uint32_t g = (sg * a + dg * inv_a) / 255u;
        uint32_t b = (sb * a + db * inv_a) / 255u;
        dst[i] = 0xFF000000u | (r << 16) | (g << 8) | b;
    }
}
