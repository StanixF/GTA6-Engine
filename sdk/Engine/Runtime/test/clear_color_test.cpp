// Value-level replay regressions for full and rectangle clears: integer values, normalized half ties and fixed-point
// depth. No Vulkan loader, GPU, shaders or game data. Expected conversions also match the WARP differential GPU test.
#include "../src/vulkan_replay.h"
#include <array>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <limits>

namespace {
VkClearColorValue captured{};
VkClearDepthStencilValue captured_depth{};
unsigned calls = 0, depth_calls = 0;
VKAPI_ATTR void VKAPI_CALL barrier(VkCommandBuffer, VkPipelineStageFlags, VkPipelineStageFlags, VkDependencyFlags,
    std::uint32_t, const VkMemoryBarrier*, std::uint32_t, const VkBufferMemoryBarrier*,
    std::uint32_t, const VkImageMemoryBarrier*) {}
VKAPI_ATTR void VKAPI_CALL clear(VkCommandBuffer, VkImage, VkImageLayout, const VkClearColorValue* color,
    std::uint32_t, const VkImageSubresourceRange*) { captured = *color; ++calls; }
VKAPI_ATTR void VKAPI_CALL clear_depth(VkCommandBuffer, VkImage, VkImageLayout,
    const VkClearDepthStencilValue* value, std::uint32_t, const VkImageSubresourceRange*) {
    captured_depth = *value; ++depth_calls;
}
VKAPI_ATTR void VKAPI_CALL begin(VkCommandBuffer, const VkRenderingInfo*) {}
VKAPI_ATTR void VKAPI_CALL end(VkCommandBuffer) {}
VKAPI_ATTR void VKAPI_CALL attachments(VkCommandBuffer, std::uint32_t n, const VkClearAttachment* a,
    std::uint32_t, const VkClearRect*) {
    if (n != 1) return;
    if (a[0].aspectMask & VK_IMAGE_ASPECT_DEPTH_BIT) {
        captured_depth = a[0].clearValue.depthStencil; ++depth_calls;
    } else {
        captured = a[0].clearValue.color; ++calls;
    }
}

bool replay_color(VkFormat format, const leonida::ClearColor& color, bool rectangle) {
    leonida::CommandList list;
    const leonida::Rect rect{1, 1, 3, 3};
    if (!list.clear_render_target({1, 0, 0, 1}, color,
        rectangle ? std::span<const leonida::Rect>(&rect, 1) : std::span<const leonida::Rect>{}) || !list.close()) return false;
    leonida::ResourceBinding binding{};
    binding.image = reinterpret_cast<VkImage>(std::uintptr_t{1});
    binding.format = format;
    binding.width = binding.height = 4;
    leonida::ReplayFunctions vk{};
    vk.pipeline_barrier = barrier;
    vk.clear_color_image = clear;
    vk.begin_rendering = begin;
    vk.end_rendering = end;
    vk.clear_attachments = attachments;
    vk.image_view = [](const auto&, const auto&) { return reinterpret_cast<VkImageView>(std::uintptr_t{1}); };
    calls = 0;
    return leonida::replay(list, VK_NULL_HANDLE, [&](auto) { return &binding; }, vk) == leonida::ReplayResult::success && calls == 1;
}

bool replay_depth(VkFormat format, float depth, bool rectangle, VkFormat logical_format = VK_FORMAT_UNDEFINED) {
    leonida::CommandList list;
    const leonida::Rect rect{1, 1, 3, 3};
    const bool stencil = format == VK_FORMAT_D24_UNORM_S8_UINT || format == VK_FORMAT_D32_SFLOAT_S8_UINT;
    const auto flags = leonida::clear_depth | (stencil ? leonida::clear_stencil : 0u);
    if (!list.clear_depth_stencil({1, 0, 0, 1}, flags, depth, 0x5a,
        rectangle ? std::span<const leonida::Rect>(&rect, 1) : std::span<const leonida::Rect>{})) {
        std::fprintf(stderr, "depth clear recording rejected: format %d rect %d input %.9g\n",
                     int(format), int(rectangle), depth);
        return false;
    }
    if (!list.close()) return false;
    leonida::ResourceBinding binding{};
    binding.image = reinterpret_cast<VkImage>(std::uintptr_t{1});
    binding.format = format;
    binding.logical_format = logical_format;
    binding.aspects = stencil ? leonida::depth_stencil_aspects : VK_IMAGE_ASPECT_DEPTH_BIT;
    binding.width = binding.height = 4;
    leonida::ReplayFunctions vk{};
    vk.pipeline_barrier = barrier;
    vk.clear_depth_stencil_image = clear_depth;
    vk.begin_rendering = begin;
    vk.end_rendering = end;
    vk.clear_attachments = attachments;
    vk.image_view = [](const auto&, const auto&) { return reinterpret_cast<VkImageView>(std::uintptr_t{1}); };
    calls = depth_calls = 0;
    captured_depth = {};
    return leonida::replay(list, VK_NULL_HANDLE, [&](auto) { return &binding; }, vk) == leonida::ReplayResult::success &&
           depth_calls == 1 && calls == 0;
}
} // namespace

int main() {
    const float nan = std::numeric_limits<float>::quiet_NaN(), inf = std::numeric_limits<float>::infinity();
    struct Case { leonida::ClearColor color; std::array<std::uint32_t, 4> u8, u32, unorm8; };
    const Case cases[] = {
        {{1, 2, 3, 4}, {1, 2, 3, 4}, {1, 2, 3, 4}, {255, 255, 255, 255}},
        {{1.5f, 2.5f, 3.5f, 4.5f}, {1, 2, 3, 4}, {1, 2, 3, 4}, {255, 255, 255, 255}},
        {{-1, -0.0f, 254.5f, 255.5f}, {0, 0, 254, 255}, {0, 0, 254, 255}, {0, 0, 255, 255}},
        {{256, 65536, 16777216, 4294967296.0f}, {255, 255, 255, 255}, {256, 65536, 16777216, 0xffffffffu},
         {255, 255, 255, 255}},
        {{nan, inf, -inf, 0.5f}, {0, 255, 0, 0}, {0, 0xffffffffu, 0, 0}, {0, 255, 0, 128}},
        {{0.499f, 0.501f, 1.499f, 1.501f}, {0, 0, 1, 1}, {0, 0, 1, 1}, {127, 128, 255, 255}},
        {{4294967040.0f, std::numeric_limits<float>::max(), 255, 0}, {255, 255, 255, 0},
         {0xffffff00u, 0xffffffffu, 255, 0}, {255, 255, 255, 0}},
    };
    unsigned checks = 0;
    for (const auto& c : cases) {
        for (const VkFormat format : {VK_FORMAT_R8G8B8A8_UINT, VK_FORMAT_R32_UINT, VK_FORMAT_R32G32B32A32_UINT}) {
            for (const bool rect : {false, true}) {
                const auto& expected = format == VK_FORMAT_R8G8B8A8_UINT ? c.u8 : c.u32;
                if (!replay_color(format, c.color, rect)) return 1;
                for (unsigned i = 0; i < 4; ++i) {
                    if (captured.uint32[i] != expected[i]) {
                        std::fprintf(stderr, "UINT clear: format %d rect %d channel %u: got %u, expected %u\n",
                            int(format), int(rect), i, captured.uint32[i], expected[i]);
                        return 1;
                    }
                }
                ++checks;
            }
        }
        for (const VkFormat format : {VK_FORMAT_R8G8B8A8_UNORM, VK_FORMAT_R32_SFLOAT}) {
            for (const bool rect : {false, true}) {
                if (!replay_color(format, c.color, rect)) return 1;
                if (format == VK_FORMAT_R32_SFLOAT) {
                    if (std::memcmp(captured.float32, c.color.data(), sizeof(captured)) != 0) return 1;
                } else {
                    // D3D12 clamps and rounds FLOAT -> UNORM8 before Vulkan sees the value. In particular,
                    // 0.5 maps to 128/255, not the lower adjacent integer Vulkan may choose at the exact half.
                    for (unsigned i = 0; i < 4; ++i) {
                        const float expected = float(double(c.unorm8[i]) / 255.0);
                        if (captured.float32[i] != expected) {
                            std::fprintf(stderr, "UNORM8 clear: rect %d channel %u: got %.9g, expected %.9g\n",
                                int(rect), i, captured.float32[i], expected);
                            return 1;
                        }
                    }
                }
                ++checks;
            }
        }
    }
    // Every normalized RTV format in the device's DXGI map, except SRGB (its encoding is separately documented as
    // driver-dependent). Check exact half ties and adjacent floats, not a tolerance around the stored integer.
    const float below_half = std::nextafter(0.5f, 0.0f), above_half = std::nextafter(0.5f, 1.0f);
    const leonida::ClearColor unorm_half{0.5f, below_half, above_half, 0.5f};
    const leonida::ClearColor snorm_half{-0.5f, std::nextafter(-0.5f, 0.0f), std::nextafter(-0.5f, -1.0f), -0.5f};
    struct NormalizedCase {
        VkFormat format;
        std::array<std::uint32_t, 4> scale;
        std::array<std::int32_t, 4> half;
        bool snorm = false;
    };
    const NormalizedCase normalized[] = {
        {VK_FORMAT_R16G16B16A16_UNORM, {65535, 65535, 65535, 65535}, {32768, 32767, 32768, 32768}},
        {VK_FORMAT_A2B10G10R10_UNORM_PACK32, {1023, 1023, 1023, 3}, {512, 511, 512, 2}},
        {VK_FORMAT_R8G8B8A8_UNORM, {255, 255, 255, 255}, {128, 127, 128, 128}},
        {VK_FORMAT_R8G8B8A8_SNORM, {127, 127, 127, 127}, {-64, -63, -64, -64}, true},
        {VK_FORMAT_B8G8R8A8_UNORM, {255, 255, 255, 255}, {128, 127, 128, 128}},
        {VK_FORMAT_R5G6B5_UNORM_PACK16, {31, 63, 31, 0}, {16, 31, 16, 0}},
        {VK_FORMAT_B5G6R5_UNORM_PACK16, {31, 63, 31, 0}, {16, 31, 16, 0}},
        {VK_FORMAT_R16G16_UNORM, {65535, 65535, 0, 0}, {32768, 32767, 0, 0}},
        {VK_FORMAT_R8G8_UNORM, {255, 255, 0, 0}, {128, 127, 0, 0}},
        {VK_FORMAT_R16_UNORM, {65535, 0, 0, 0}, {32768, 0, 0, 0}},
        {VK_FORMAT_R8_UNORM, {255, 0, 0, 0}, {128, 0, 0, 0}},
    };
    for (const auto& c : normalized) {
        for (const bool rect : {false, true}) {
            if (!replay_color(c.format, c.snorm ? snorm_half : unorm_half, rect)) return 1;
            for (unsigned i = 0; i < 4; ++i) {
                const float expected = c.scale[i] ? float(double(c.half[i]) / double(c.scale[i])) : 0.0f;
                if (captured.float32[i] != expected) {
                    std::fprintf(stderr, "normalized clear: format %d rect %d channel %u: got %.9g, expected %.9g\n",
                        int(c.format), int(rect), i, captured.float32[i], expected);
                    return 1;
                }
            }
            if (c.format == VK_FORMAT_R5G6B5_UNORM_PACK16 || c.format == VK_FORMAT_B5G6R5_UNORM_PACK16) {
                const unsigned shifts[] = {11, 5, 0};
                std::uint16_t packed = 0;
                for (unsigned i = 0; i < 3; ++i)
                    packed |= std::uint16_t(std::lround(double(captured.float32[i]) * c.scale[i])) << shifts[i];
                if (packed != 0x83f0) {
                    std::fprintf(stderr, "packed 565 clear: got 0x%04x, expected 0x83f0\n", unsigned(packed));
                    return 1;
                }
            }
            ++checks;
        }
    }

    // The packed formats have opposite physical bit orders. Pure red/blue catches an accidental R5G6B5 mapping for
    // DXGI B5G6R5 even though the symmetric half-tie vector above packs to the same value in both layouts.
    const leonida::ClearColor packed_colors[] = {{1, 0, 0, 1}, {0, 0, 1, 1}};
    const std::uint16_t packed_expected[] = {0x001f, 0xf800};
    for (unsigned color_index = 0; color_index < 2; ++color_index) {
        for (const bool rect : {false, true}) {
            if (!replay_color(VK_FORMAT_B5G6R5_UNORM_PACK16, packed_colors[color_index], rect)) return 1;
            const auto packed = std::uint16_t((std::uint32_t(std::lround(double(captured.float32[2]) * 31)) << 11) |
                                              (std::uint32_t(std::lround(double(captured.float32[1]) * 63)) << 5) |
                                              std::uint32_t(std::lround(double(captured.float32[0]) * 31)));
            if (packed != packed_expected[color_index]) {
                std::fprintf(stderr, "B5G6R5 clear: got 0x%04x, expected 0x%04x\n", unsigned(packed),
                             unsigned(packed_expected[color_index]));
                return 1;
            }
            ++checks;
        }
    }

    // D16 and D24 use fixed-point UNORM conversion; D32 must remain bit-for-bit float. Exercise both Vulkan clear
    // paths and verify that combined-format stencil clears are unaffected by depth prequantization.
    struct DepthCase {
        VkFormat format;
        std::uint32_t maximum;
        std::array<std::uint32_t, 4> half;
        bool floating = false;
        VkFormat logical_format = VK_FORMAT_UNDEFINED;
    };
    const leonida::ClearColor depth_inputs{0.5f, below_half, above_half, 1.0f};
    const DepthCase depths[] = {
        {VK_FORMAT_D16_UNORM, 65535, {0x8000, 0x7fff, 0x8000, 0xffff}},
        {VK_FORMAT_D24_UNORM_S8_UINT, 0xffffff, {0x800000, 0x7fffff, 0x800000, 0xffffff}},
        {VK_FORMAT_D32_SFLOAT, 0, {}, true},
        {VK_FORMAT_D32_SFLOAT_S8_UINT, 0, {}, true},
        {VK_FORMAT_D32_SFLOAT_S8_UINT, 0xffffff, {0x800000, 0x7fffff, 0x800000, 0xffffff}, false,
         VK_FORMAT_D24_UNORM_S8_UINT},
    };
    for (const auto& c : depths) {
        for (unsigned i = 0; i < depth_inputs.size(); ++i) {
            for (const bool rect : {false, true}) {
                if (!replay_depth(c.format, depth_inputs[i], rect, c.logical_format)) return 1;
                const float expected = c.floating ? depth_inputs[i]
                    : float(double(c.half[i]) / double(c.maximum));
                if (captured_depth.depth != expected || captured_depth.stencil != 0x5a) {
                    std::fprintf(stderr, "depth clear: format %d rect %d input %.9g: got %.9g/0x%02x, expected %.9g/0x5a\n",
                        int(c.format), int(rect), depth_inputs[i], captured_depth.depth,
                        unsigned(captured_depth.stencil), expected);
                    return 1;
                }
                ++checks;
            }
        }
    }
    // D3D12 itself refuses out-of-range and NaN depths when clear_depth is requested, so neither Vulkan clear path
    // may see them through the public command list. Keep the replay conversion defensive as well: fixed-point
    // formats clamp and map NaN to zero, and the D24 logical / D32 physical fallback keeps D24 quantization.
    struct DepthEdge {
        float input;
        float expected;
    };
    const DepthEdge depth_edges[] = {{-0.25f, 0.0f}, {1.25f, 1.0f}, {inf, 1.0f}, {-inf, 0.0f}, {nan, 0.0f}};
    for (const auto& c : depths) {
        const auto logical = c.logical_format != VK_FORMAT_UNDEFINED ? c.logical_format : c.format;
        for (const auto& edge : depth_edges) {
            for (const bool rect : {false, true}) {
                leonida::CommandList list;
                const leonida::Rect rectangle{1, 1, 3, 3};
                if (list.clear_depth_stencil({1, 0, 0, 1}, leonida::clear_depth, edge.input, 0x5a,
                    rect ? std::span<const leonida::Rect>(&rectangle, 1) : std::span<const leonida::Rect>{}) ||
                    !list.commands().empty() || !list.close()) {
                    std::fprintf(stderr, "invalid depth accepted: format %d logical %d rect %d input %.9g\n",
                                 int(c.format), int(c.logical_format), int(rect), edge.input);
                    return 1;
                }
                ++checks;
            }
            if (leonida::detail::fixed_point_clear_depth(logical, edge.input) != edge.expected) {
                std::fprintf(stderr, "defensive depth conversion: format %d logical %d input %.9g: got %.9g, expected %.9g\n",
                             int(c.format), int(c.logical_format), edge.input,
                             leonida::detail::fixed_point_clear_depth(logical, edge.input), edge.expected);
                return 1;
            }
            ++checks;
        }
    }
    std::printf("clear_color_test: %u full/rectangle integer, normalized and depth replay checks passed\n", checks);
    return 0;
}
