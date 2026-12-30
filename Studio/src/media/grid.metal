#include <metal_stdlib>
using namespace metal;

// One thread owns a 2x2 luma block and the corresponding UV sample.
// Match the CPU's rounding and limited-range BT.709 conversion exactly.
constant uint width = 1920;
constant uint height = 1080;
inline int mean4(device const uchar *p, uint stride) {
    return (int(p[0]) + p[stride] + p[width] + p[width + stride] + 2) >> 2;
}

kernel void grid(device const uchar *a [[buffer(0)]],
                 device const uchar *b [[buffer(1)]],
                 device const uchar *c [[buffer(2)]],
                 device const uchar *d [[buffer(3)]],
                 constant uint4 &formats [[buffer(4)]],
                 texture2d<float, access::write> y [[texture(0)]],
                 texture2d<float, access::write> uv [[texture(1)]],
                 uint2 xy [[thread_position_in_grid]]) {
    if (xy.x >= width / 2 || xy.y >= height / 2) return;
    const uint tile = 2 * (xy.y / (height / 4)) + xy.x / (width / 4);
    const uint2 local = xy % uint2(width / 4, height / 4);
    device const uchar *src = tile == 0 ? a : tile == 1 ? b : tile == 2 ? c : d;
    const uint origin = 4 * (local.y * width + local.x);
    int2 chroma = int2(128);
    int3 sum = int3(0);
    for (uint j = 0; j < 4; ++j) {
        const uint2 offset = uint2(j % 2, j / 2);
        const uint p = origin + 2 * (offset.y * width + offset.x);
        int luma = 16;
        if (formats[tile] == 1) {
            luma = mean4(src + p, 1);
        } else if (formats[tile] == 2) {
            device const uchar4 *pixels = (device const uchar4 *)src + p;
            const int3 rgb = (int3(pixels[0].zyx) + int3(pixels[1].zyx)
                + int3(pixels[width].zyx) + int3(pixels[width + 1].zyx) + 2) >> 2;
            luma = 16 + ((rgb.r * 2991 + rgb.g * 10064 + rgb.b * 1016 + 8192) >> 14);
            sum += rgb;
        }
        y.write(float4(float(luma) / 255.0f), xy * 2 + offset);
    }
    if (formats[tile] == 1) {
        device const uchar *p = src + width * height + local.y * width * 2 + local.x * 4;
        chroma = int2(mean4(p, 2), mean4(p + 1, 2));
    } else if (formats[tile] == 2) {
        const int bias = (128 << 16) + 32768;
        chroma.x = (bias - sum.r * 1649 - sum.g * 5547 + sum.b * 7196) >> 16;
        chroma.y = (bias + sum.r * 7196 - sum.g * 6536 - sum.b * 660) >> 16;
    }
    uv.write(float4(float2(chroma) / 255.0f, 0, 0), xy);
}
