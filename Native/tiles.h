#include <stdint.h>
#include <stddef.h>

int32_t fpv_tile(const uint8_t *src, size_t src_len, uint8_t *dst, size_t dst_len,
                 size_t stride, uint32_t slot, uint32_t average);
