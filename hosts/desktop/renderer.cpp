#include "renderer.h"

#include <DirectXMath.h>
#include <d3dcompiler.h>
#include <wincodec.h>

#include <algorithm>
#include <cmath>

namespace desktop {
namespace {
using namespace DirectX;
constexpr auto color_format = DXGI_FORMAT_R8G8B8A8_UNORM;

constexpr char ui_shader[] = R"(
cbuffer View : register(b0) { float2 clipScale; float2 padding; };
Texture2D<float> atlas : register(t0);
SamplerState linearClamp : register(s0);

struct Vertex {
    float2 pos : POSITION;
    float2 uv : TEXCOORD0;
    float4 color : COLOR;
    uint kind : TEXCOORD1;
    float2 sdf : TEXCOORD2;
    float4 borderColor : COLOR1;
    float2 panelParams : TEXCOORD3;
};
struct Pixel {
    float4 pos : SV_Position;
    float2 uv : TEXCOORD0;
    float4 color : COLOR;
    nointerpolation uint kind : TEXCOORD1;
    float2 sdf : TEXCOORD2;
    float4 borderColor : COLOR1;
    float2 panelParams : TEXCOORD3;
};
Pixel vs(Vertex input) {
    Pixel output;
    output.pos = float4(input.pos * clipScale + float2(-1, 1), 0, 1);
    output.uv = input.uv;
    output.color = input.color;
    output.kind = input.kind;
    output.sdf = input.sdf;
    output.borderColor = input.borderColor;
    output.panelParams = input.panelParams;
    return output;
}
float4 ps(Pixel input) : SV_Target {
    float4 color = input.color;
    if (input.kind == 1) {
        float distance = atlas.Sample(linearClamp, input.uv);
        float width = max(0.5 * fwidth(distance), 1.0 / 255.0);
        color.a *= smoothstep(input.sdf.y - width, input.sdf.y + width, distance);
    } else if (input.kind == 3) {
        float2 halfSize = input.sdf;
        float r = min(input.panelParams.x, min(halfSize.x, halfSize.y));
        float2 q = abs(input.uv) - (halfSize - r);
        float dist = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
        float aa = max(0.5 * fwidth(dist), 1e-4);
        float outerAlpha = 1.0 - smoothstep(-aa, aa, dist);
        float borderWidth = input.panelParams.y;
        float4 borderColor = input.borderColor;
        if (borderWidth > 0.0 && borderColor.a > 0.0) {
            float innerAlpha = 1.0 - smoothstep(-aa, aa, dist + borderWidth);
            float fillAlpha = color.a * innerAlpha;
            float borderAlpha = borderColor.a * (1.0 - innerAlpha);
            color.a = fillAlpha + borderAlpha;
            if (color.a > 0.0)
                color.rgb = (color.rgb * fillAlpha + borderColor.rgb * borderAlpha) / color.a;
        }
        color.a *= outerAlpha;
    }
    return color;
}
)";

constexpr char preview_shader[] = R"(
cbuffer Scene : register(b0) {
    row_major float4x4 viewProjection;
    float4 color;
    row_major float4x4 viewMatrix;
    float4 optics;
    float4 stripeParams;
    float4 stripeFirst;
    float4 stripeSecond;
    float4 noiseParams;
    float4 normalParams;
    uint4 noiseSeeds;
    row_major float3x4 inversePlacement;
};
struct Pixel {
    float4 pos : SV_Position;
    float3 normal : NORMAL;
    float2 uv : TEXCOORD0;
    float3 local : TEXCOORD1;
};
Pixel vs(float3 pos : POSITION, float3 normal : NORMAL, float2 uv : TEXCOORD0) {
    Pixel output;
    output.pos = mul(float4(pos, 1), viewProjection);
    output.normal = normal;
    output.local = mul(inversePlacement, float4(pos, 1));
    output.uv = uv;
    return output;
}
// Material equations shared with the PC Surface.shader contract.
// Integral of the second stripe's coverage over a unit-period square wave.
float StripeIntegral(float phase)
{
    return 0.5 * floor(phase) + max(frac(phase) - 0.5, 0.0);
}

float3 StripeColor(float2 uv)
{
    float repeat = stripeParams.x;
    float coordinate = stripeParams.y < 0.5 ? uv.x : uv.y;
    float phase = coordinate * repeat;
    float footprint = fwidth(coordinate) * repeat;
    float coverage = 0.5;
    if (footprint < 1024.0 && abs(phase) < 4194304.0)
    {
        // Work near zero so an accurate pixel width is retained at large repeats.
        phase = frac(phase);
        float width = max(footprint, 0.001);
        float halfWidth = 0.5 * width;
        coverage = saturate((StripeIntegral(phase + halfWidth) - StripeIntegral(phase - halfWidth)) / width);
    }
    return lerp(stripeFirst.rgb, stripeSecond.rgb, coverage);
}

float LatticeValue(int3 cell, uint seed)
{
    uint hash = seed
        ^ (asuint(cell.x) * 0x8da6b343u)
        ^ (asuint(cell.y) * 0xd8163841u)
        ^ (asuint(cell.z) * 0xcb1ab31fu);
    hash ^= hash >> 16;
    hash *= 0x85ebca6bu;
    hash ^= hash >> 13;
    hash *= 0xc2b2ae35u;
    hash ^= hash >> 16;
    return (hash >> 8) * (1.0 / 16777215.0);
}

// X is value in [0, 1]. YZW is its analytic gradient in lattice coordinates.
float4 SampleNoise(float3 position, float scale, uint seed)
{
    float3 latticePosition = position / scale;
    if (!all(abs(latticePosition) < 4194304.0))
        return float4(0.5, 0.0, 0.0, 0.0);

    int3 cell = (int3)floor(latticePosition);
    float3 fraction = frac(latticePosition);
    float3 blend = fraction * fraction * (3.0 - 2.0 * fraction);
    float3 slope = 6.0 * fraction * (1.0 - fraction);
    float a = LatticeValue(cell, seed);
    float b = LatticeValue(cell + int3(1, 0, 0), seed);
    float c = LatticeValue(cell + int3(0, 1, 0), seed);
    float d = LatticeValue(cell + int3(1, 1, 0), seed);
    float e = LatticeValue(cell + int3(0, 0, 1), seed);
    float f = LatticeValue(cell + int3(1, 0, 1), seed);
    float g = LatticeValue(cell + int3(0, 1, 1), seed);
    float h = LatticeValue(cell + int3(1, 1, 1), seed);

    float ab = lerp(a, b, blend.x);
    float cd = lerp(c, d, blend.x);
    float ef = lerp(e, f, blend.x);
    float gh = lerp(g, h, blend.x);
    float bottom = lerp(ab, cd, blend.y);
    float top = lerp(ef, gh, blend.y);
    float value = lerp(bottom, top, blend.z);
    float3 gradient = float3(
        lerp(lerp(b - a, d - c, blend.y), lerp(f - e, h - g, blend.y), blend.z),
        lerp(cd - ab, gh - ef, blend.z),
        top - bottom);
    return float4(value, gradient * slope);
}

float3 PerturbNormal(float3 normal, float3 gradient, float scale, float height)
{
    float3 tangentGradient = gradient - normal * dot(normal, gradient);
    // Divide both terms by the same value to keep extreme height / scale ratios finite.
    float divisor = max(scale, height);
    float3 shifted = normal * (scale / divisor) - tangentGradient * (height / divisor);
    return dot(shifted, shifted) > 1e-30 ? normalize(shifted) : normal;
}

static const float BRDF_PI = 3.141592653589793;
static const float3 VIEW = float3(0.0, 0.0, 1.0);

float3 DirectLight(float3 baseColor, float3 normal, float3 light, float intensity,
    float a2, float3 f0)
{
    float noL = saturate(dot(normal, light));
    float noV = saturate(dot(normal, VIEW));
    float3 halfSum = VIEW + light;
    if (noL <= 0.0 || noV <= 0.0 || dot(halfSum, halfSum) < 1e-12)
        return 0.0;

    float3 halfDir = normalize(halfSum);
    float noH = saturate(dot(normal, halfDir));
    float voH = saturate(dot(VIEW, halfDir));
    float d = (1.0 - noH * noH) + a2 * noH * noH;
    float distribution = a2 / (BRDF_PI * d * d);
    float3 fresnel = f0 + (1.0 - f0) * pow(1.0 - voH, 5.0);
    float gV = noL * sqrt(a2 + (1.0 - a2) * noV * noV);
    float gL = noV * sqrt(a2 + (1.0 - a2) * noL * noL);
    float visibility = 0.5 / max(gV + gL, 1e-6);
    float3 diffuse = (1.0 - fresnel) * (1.0 - optics.x) * baseColor / BRDF_PI;
    return (diffuse + distribution * visibility * fresnel) * intensity * noL;
}

static const float3 SKY = float3(0.62, 0.62, 0.62);
static const float3 GROUND = float3(0.32, 0.32, 0.32);

float3 Hemisphere(float directionY)
{
    return lerp(GROUND, SKY, 0.5 + 0.5 * directionY);
}

float3 EnvironmentLight(float3 baseColor, float3 normal, float3 f0)
{
    float3 view = float3(0.0, 0.0, 1.0);
    float noV = saturate(dot(normal, view));
    float roughness = optics.y;
    float3 reflection = reflect(-view, normal);
    float3 environment = lerp(Hemisphere(reflection.y), (SKY + GROUND) * 0.5, roughness);
    float4 r = roughness * float4(-1.0, -0.0275, -0.572, 0.022)
        + float4(1.0, 0.0425, 1.04, -0.04);
    float a004 = min(r.x * r.x, exp2(-9.28 * noV)) * r.x + r.y;
    float2 ab = float2(-1.04, 1.04) * a004 + r.zw;
    return (1.0 - optics.x) * baseColor * Hemisphere(normal.y) + environment * (f0 * ab.x + ab.y);
}

float3 LightSurface(float3 baseColor, float3 normal)
{
    float a = max(optics.y * optics.y, 0.0025);
    float a2 = a * a;
    float3 f0 = lerp(optics.zzz, baseColor, optics.x);
    return EnvironmentLight(baseColor, normal, f0)
        + DirectLight(baseColor, normal, normalize(float3(-0.35, 0.65, 0.75)), 2.0, a2, f0)
        + DirectLight(baseColor, normal, normalize(float3(0.65, -0.4, 0.15)), 0.55, a2, f0);
}

float LinearToSrgbChannel(float value)
{
    return value <= 0.0031308 ? 12.92 * value : 1.055 * pow(value, 1.0 / 2.4) - 0.055;
}

float4 ps(Pixel input) : SV_Target {
    float3 rgb = color.rgb;
    if (stripeParams.x > 0.0)
        rgb *= StripeColor(input.uv);

    #if COLOR_NOISE || NORMAL_NOISE
    float4 noise;
    #endif
    #if COLOR_NOISE
    noise = SampleNoise(input.local, noiseParams.x, noiseSeeds.x);
    rgb *= lerp(noiseParams.y, noiseParams.z, noise.x);
    #endif

    #if !UNLIT
    float3 normal = normalize(input.normal);
    #if NORMAL_NOISE
    #if COLOR_NOISE
    if (normalParams.x != noiseParams.x || noiseSeeds.y != noiseSeeds.x)
    #endif
        noise = SampleNoise(input.local, normalParams.x, noiseSeeds.y);
    float3 gradient = mul(noise.yzw, (float3x3)inversePlacement);
    normal = PerturbNormal(normal, gradient, normalParams.x, normalParams.y);
    #endif
    float3 viewNormal = normalize(mul(float4(normal, 0), viewMatrix).xyz);
    rgb = LightSurface(rgb, viewNormal);
    #endif

    rgb *= color.a;
    return float4(LinearToSrgbChannel(rgb.r), LinearToSrgbChannel(rgb.g), LinearToSrgbChannel(rgb.b), 1.0);
}
)";

constexpr char particle_shader[] = R"(
cbuffer Scene : register(b0) { row_major float4x4 viewProjection; };
struct Pixel {
    float4 pos : SV_Position;
    float2 uv : TEXCOORD0;
    float4 color : COLOR;
    nointerpolation uint shape : TEXCOORD1;
};
Pixel vs(float3 pos : POSITION, float2 uv : TEXCOORD0, float4 color : COLOR, uint shape : TEXCOORD1) {
    Pixel output;
    output.pos = mul(float4(pos, 1), viewProjection);
    output.uv = uv;
    output.color = color;
    output.shape = shape;
    return output;
}
float4 ps(Pixel input) : SV_Target {
    float2 uv = input.uv;
    float r = length(uv), fw = max(fwidth(r), 0.01);
    float d = abs(uv.x) + abs(uv.y), dfw = max(fwidth(d), 0.01);
    float q = max(1 - dot(uv, uv), 0);
    float mask = q * q;
    if (input.shape == 1) mask = 1 - smoothstep(1 - fw, 1, r);
    if (input.shape == 2) mask = 1 - smoothstep(1 - dfw, 1, d);
    if (input.shape == 3) mask = pow(q, 1.5);
    if (input.shape == 4) mask = 1 - smoothstep(0.19 - fw, 0.19 + fw, abs(r - 0.81));
    return float4(input.color.rgb, 1) * (input.color.a * mask);
}
)";

XMMATRIX preview_view(const ScriptSaberPreviewScene& scene) {
    auto vector = [](const float* p) { return XMVectorSet(p[0], p[1], p[2], 0); };
    return XMMatrixLookAtRH(vector(scene.eye_m), vector(scene.target_m), vector(scene.up));
}

constexpr char trail_shader[] = R"(
cbuffer Scene : register(b0) { row_major float4x4 viewProjection; };
struct Pixel { float4 pos : SV_Position; float4 color : COLOR; };
Pixel vs(float3 pos : POSITION, float4 color : COLOR) {
    Pixel output;
    output.pos = mul(float4(pos, 1), viewProjection);
    output.color = color;
    return output;
}
float4 ps(Pixel input) : SV_Target { return float4(input.color.rgb * input.color.a, input.color.a); }
)";

struct PreviewConstants {
    XMFLOAT4X4 view_projection;
    float color[4];
    XMFLOAT4X4 view_matrix;
    float optics[4];
    float stripes[4];
    float stripe_first[4];
    float stripe_second[4];
    float noise[4];
    float normals[4];
    uint32_t noise_seeds[4];
    ScriptSaberPreviewRigidTransform inverse;
};

struct TrailVertex { XMFLOAT3 position; float color[4]; };

void linear_rgb(uint32_t color, float (&channels)[4]) {
    for (uint32_t channel = 0; channel < 3; ++channel) {
        const auto value = static_cast<float>((color >> (channel * 8)) & 255) / 255.0f;
        channels[channel] = value <= 0.04045f ? value / 12.92f : std::pow((value + 0.055f) / 1.055f, 2.4f);
    }
}

winrt::com_ptr<ID3DBlob> compile(std::string_view source, const char* entry, const char* model, unsigned features = 0) {
    winrt::com_ptr<ID3DBlob> shader;
    winrt::com_ptr<ID3DBlob> diagnostics;
    const D3D_SHADER_MACRO defines[]{
        {"COLOR_NOISE", features & 1 ? "1" : "0"}, {"NORMAL_NOISE", features & 2 ? "1" : "0"},
        {"UNLIT", features & 4 ? "1" : "0"}, {nullptr, nullptr}};
    const auto result = D3DCompile(source.data(), source.size(), nullptr, defines, nullptr, entry, model,
                                   D3DCOMPILE_ENABLE_STRICTNESS, 0, shader.put(), diagnostics.put());
    if (FAILED(result) && diagnostics) {
        throw std::runtime_error(std::string(static_cast<const char*>(diagnostics->GetBufferPointer())));
    }
    check_hresult(result, "Compile D3D11 shader");
    return shader;
}

winrt::com_ptr<ID3D11Buffer> buffer(ID3D11Device* device, uint32_t bind, size_t length, const void* data) {
    winrt::com_ptr<ID3D11Buffer> result;
    D3D11_BUFFER_DESC description{};
    description.ByteWidth = static_cast<UINT>(length);
    description.BindFlags = bind;
    description.Usage = data ? D3D11_USAGE_IMMUTABLE : D3D11_USAGE_DEFAULT;
    D3D11_SUBRESOURCE_DATA initial{data, 0, 0};
    check_hresult(device->CreateBuffer(&description, data ? &initial : nullptr, result.put()), "Create GPU buffer");
    return result;
}

D3D11_TEXTURE2D_DESC texture_desc(UINT width, UINT height, DXGI_FORMAT format, UINT bind) {
    D3D11_TEXTURE2D_DESC desc{};
    desc.Width = width;
    desc.Height = height;
    desc.MipLevels = 1;
    desc.ArraySize = 1;
    desc.Format = format;
    desc.SampleDesc.Count = 1;
    desc.BindFlags = bind;
    return desc;
}

D3D11_RECT scissor(const float (&rect)[4], float dpi, LONG width, LONG height) {
    // Scissor edges exclude pixels whose centers are outside the logical rectangle.
    const auto edge = [dpi](float coordinate, LONG limit) {
        return std::clamp(static_cast<LONG>(std::ceil(coordinate * dpi - 0.5f)), 0L, limit);
    };
    return {edge(rect[0], width), edge(rect[1], height), edge(rect[2], width), edge(rect[3], height)};
}

}

std::string BgraImage::png() const {
    winrt::com_ptr<IWICImagingFactory> factory;
    check_hresult(CoCreateInstance(CLSID_WICImagingFactory, nullptr, CLSCTX_INPROC_SERVER,
                                  IID_PPV_ARGS(factory.put())), "Create WIC imaging factory");
    winrt::com_ptr<IWICBitmap> bitmap;
    check_hresult(factory->CreateBitmapFromMemory(width, height, GUID_WICPixelFormat32bppBGRA, width * 4,
                                                   static_cast<UINT>(pixels.size()), const_cast<BYTE*>(pixels.data()),
                                                   bitmap.put()), "Read BGRA pixels for PNG");
    winrt::com_ptr<IStream> stream;
    check_hresult(CreateStreamOnHGlobal(nullptr, TRUE, stream.put()), "Create PNG stream");
    winrt::com_ptr<IWICBitmapEncoder> encoder;
    check_hresult(factory->CreateEncoder(GUID_ContainerFormatPng, nullptr, encoder.put()), "Create PNG encoder");
    check_hresult(encoder->Initialize(stream.get(), WICBitmapEncoderNoCache), "Initialize PNG encoder");
    winrt::com_ptr<IWICBitmapFrameEncode> frame;
    check_hresult(encoder->CreateNewFrame(frame.put(), nullptr), "Create PNG frame");
    check_hresult(frame->Initialize(nullptr), "Initialize PNG frame");
    check_hresult(frame->SetSize(width, height), "Set PNG dimensions");
    WICPixelFormatGUID format = GUID_WICPixelFormat32bppRGBA;
    check_hresult(frame->SetPixelFormat(&format), "Set PNG pixel format");
    winrt::com_ptr<IWICFormatConverter> converter;
    check_hresult(factory->CreateFormatConverter(converter.put()), "Create PNG format converter");
    check_hresult(converter->Initialize(bitmap.get(), format, WICBitmapDitherTypeNone, nullptr, 0.0,
                                        WICBitmapPaletteTypeCustom), "Convert PNG pixels");
    check_hresult(frame->WriteSource(converter.get(), nullptr), "Encode PNG pixels");
    check_hresult(frame->Commit(), "Commit PNG frame");
    check_hresult(encoder->Commit(), "Commit PNG image");
    STATSTG info{};
    check_hresult(stream->Stat(&info, STATFLAG_NONAME), "Size PNG stream");
    check_hresult(stream->Seek({}, STREAM_SEEK_SET, nullptr), "Rewind PNG stream");
    std::string result(info.cbSize.LowPart, '\0');
    ULONG size = 0;
    check_hresult(stream->Read(result.data(), info.cbSize.LowPart, &size), "Read PNG stream");
    if (size != result.size()) throw std::runtime_error("Incomplete PNG stream");
    return result;
}

Renderer::Renderer(HWND window) {
    const D3D_FEATURE_LEVEL levels[] = {D3D_FEATURE_LEVEL_11_0};
    check_hresult(D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, levels, ARRAYSIZE(levels),
                                    D3D11_SDK_VERSION, device_.put(), nullptr, context_.put()),
                  "Create hardware D3D11 device");
    if (window) {
        auto dxgi = device_.as<IDXGIDevice>();
        winrt::com_ptr<IDXGIAdapter> adapter;
        check_hresult(dxgi->GetAdapter(adapter.put()), "Get display adapter");
        winrt::com_ptr<IDXGIFactory2> factory;
        check_hresult(adapter->GetParent(IID_PPV_ARGS(factory.put())), "Get DXGI factory");
        DXGI_SWAP_CHAIN_DESC1 description{};
        description.Format = color_format;
        description.SampleDesc.Count = 1;
        description.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
        description.BufferCount = 2;
        description.SwapEffect = DXGI_SWAP_EFFECT_FLIP_DISCARD;
        check_hresult(factory->CreateSwapChainForHwnd(device_.get(), window, &description, nullptr, nullptr,
                                                       swap_.put()), "Create window swap chain");
        check_hresult(factory->MakeWindowAssociation(window, DXGI_MWA_NO_ALT_ENTER), "Configure swap chain");
    }

    for (UINT count : {4u, 2u}) {
        UINT rgb = 0, depth = 0;
        if (SUCCEEDED(device_->CheckMultisampleQualityLevels(color_format, count, &rgb)) && rgb &&
            SUCCEEDED(device_->CheckMultisampleQualityLevels(DXGI_FORMAT_D24_UNORM_S8_UINT, count, &depth)) && depth) {
            samples_ = count;
            break;
        }
    }
    D3D11_RASTERIZER_DESC rasterizer{};
    rasterizer.MultisampleEnable = samples_ > 1;
    rasterizer.FillMode = D3D11_FILL_SOLID;
    rasterizer.CullMode = D3D11_CULL_NONE;
    rasterizer.DepthClipEnable = TRUE;
    rasterizer.ScissorEnable = TRUE;
    check_hresult(device_->CreateRasterizerState(&rasterizer, rasterizer_.put()), "Create scissor state");
    rasterizer.CullMode = D3D11_CULL_BACK;
    // The right-handed preview view projects outward mesh faces counterclockwise.
    rasterizer.FrontCounterClockwise = TRUE;
    check_hresult(device_->CreateRasterizerState(&rasterizer, mesh_rasterizer_.put()), "Create mesh scissor and culling state");

    D3D11_BLEND_DESC blend{};
    auto& color = blend.RenderTarget[0];
    color.BlendEnable = TRUE;
    color.SrcBlend = D3D11_BLEND_SRC_ALPHA;
    color.DestBlend = D3D11_BLEND_INV_SRC_ALPHA;
    color.BlendOp = D3D11_BLEND_OP_ADD;
    color.SrcBlendAlpha = D3D11_BLEND_ONE;
    color.DestBlendAlpha = D3D11_BLEND_INV_SRC_ALPHA;
    color.BlendOpAlpha = D3D11_BLEND_OP_ADD;
    color.RenderTargetWriteMask = D3D11_COLOR_WRITE_ENABLE_ALL;
    check_hresult(device_->CreateBlendState(&blend, blend_.put()), "Create straight alpha blend state");

    color.SrcBlend = D3D11_BLEND_ONE;
    check_hresult(device_->CreateBlendState(&blend, overlay_.put()), "Create premultiplied trail blend state");
    color.DestBlend = D3D11_BLEND_ONE;
    check_hresult(device_->CreateBlendState(&blend, additive_.put()), "Create additive preview blend state");
    D3D11_DEPTH_STENCIL_DESC depth{};
    depth.DepthEnable = TRUE;
    depth.DepthFunc = D3D11_COMPARISON_LESS_EQUAL;
    check_hresult(device_->CreateDepthStencilState(&depth, trail_depth_.put()), "Create read-only trail depth state");

    D3D11_SAMPLER_DESC sampler{};
    sampler.Filter = D3D11_FILTER_MIN_MAG_MIP_LINEAR;
    sampler.AddressU = sampler.AddressV = sampler.AddressW = D3D11_TEXTURE_ADDRESS_CLAMP;
    sampler.ComparisonFunc = D3D11_COMPARISON_NEVER;
    sampler.MaxLOD = D3D11_FLOAT32_MAX;
    check_hresult(device_->CreateSamplerState(&sampler, sampler_.put()), "Create SDF sampler");

    const D3D11_INPUT_ELEMENT_DESC ui_elements[] = {
        {"POSITION", 0, DXGI_FORMAT_R32G32_FLOAT, 0, offsetof(ScriptSaberUiVertex, pos)},
        {"TEXCOORD", 0, DXGI_FORMAT_R32G32_FLOAT, 0, offsetof(ScriptSaberUiVertex, uv)},
        {"COLOR", 0, DXGI_FORMAT_R8G8B8A8_UNORM, 0, offsetof(ScriptSaberUiVertex, color)},
        {"TEXCOORD", 1, DXGI_FORMAT_R32_UINT, 0, offsetof(ScriptSaberUiVertex, kind)},
        {"TEXCOORD", 2, DXGI_FORMAT_R32G32_FLOAT, 0, offsetof(ScriptSaberUiVertex, sdf_params)},
        {"COLOR", 1, DXGI_FORMAT_R8G8B8A8_UNORM, 0, offsetof(ScriptSaberUiVertex, border_color)},
        {"TEXCOORD", 3, DXGI_FORMAT_R32G32_FLOAT, 0, offsetof(ScriptSaberUiVertex, corner_radius)},
    };
    const D3D11_INPUT_ELEMENT_DESC preview_elements[] = {
        {"POSITION", 0, DXGI_FORMAT_R32G32B32_FLOAT, 0, offsetof(ScriptSaberMeshVertex, position)},
        {"NORMAL", 0, DXGI_FORMAT_R32G32B32_FLOAT, 0, offsetof(ScriptSaberMeshVertex, normal)},
        {"TEXCOORD", 0, DXGI_FORMAT_R32G32_FLOAT, 0, offsetof(ScriptSaberMeshVertex, uv)},
    };
    const D3D11_INPUT_ELEMENT_DESC trail_elements[] = {
        {"POSITION", 0, DXGI_FORMAT_R32G32B32_FLOAT, 0, offsetof(TrailVertex, position)},
        {"COLOR", 0, DXGI_FORMAT_R32G32B32A32_FLOAT, 0, offsetof(TrailVertex, color)},
    };
    auto pipeline = [&](std::string_view source, auto& elements, auto& vs, auto& ps, auto& layout) {
        auto vert = compile(source, "vs", "vs_5_0");
        auto frag = compile(source, "ps", "ps_5_0");
        check_hresult(device_->CreateVertexShader(vert->GetBufferPointer(), vert->GetBufferSize(), nullptr,
                                                   vs.put()), "Create vertex shader");
        check_hresult(device_->CreatePixelShader(frag->GetBufferPointer(), frag->GetBufferSize(), nullptr,
                                                  ps.put()), "Create pixel shader");
        check_hresult(device_->CreateInputLayout(elements, ARRAYSIZE(elements), vert->GetBufferPointer(),
                                                  vert->GetBufferSize(), layout.put()), "Create input layout");
    };
    pipeline(ui_shader, ui_elements, ui_vs_, ui_ps_, ui_layout_);
    pipeline(preview_shader, preview_elements, preview_vs_, preview_ps_[0], preview_layout_);
    for (unsigned features = 1; features < preview_ps_.size(); ++features) {
        const auto frag = compile(preview_shader, "ps", "ps_5_0", features);
        check_hresult(device_->CreatePixelShader(frag->GetBufferPointer(), frag->GetBufferSize(), nullptr,
                                                  preview_ps_[features].put()), "Create material variant");
    }
    const D3D11_INPUT_ELEMENT_DESC particle_elements[] = {
        {"POSITION", 0, DXGI_FORMAT_R32G32B32_FLOAT, 0, offsetof(ScriptSaberParticleVertex, position)},
        {"TEXCOORD", 0, DXGI_FORMAT_R32G32_FLOAT, 0, offsetof(ScriptSaberParticleVertex, uv)},
        {"COLOR", 0, DXGI_FORMAT_R32G32B32A32_FLOAT, 0, offsetof(ScriptSaberParticleVertex, rgb)},
        {"TEXCOORD", 1, DXGI_FORMAT_R32_UINT, 0, offsetof(ScriptSaberParticleVertex, shape)},
    };
    pipeline(particle_shader, particle_elements, particle_vs_, particle_ps_, particle_layout_);
    pipeline(trail_shader, trail_elements, trail_vs_, trail_ps_, trail_layout_);
    ui_constants_ = buffer(device_.get(), D3D11_BIND_CONSTANT_BUFFER, sizeof(float) * 4, nullptr);
    preview_constants_ = buffer(device_.get(), D3D11_BIND_CONSTANT_BUFFER, sizeof(PreviewConstants), nullptr);
}

void Renderer::resize(uint32_t width, uint32_t height) {
    if (window_surface_.width == width && window_surface_.height == height) return;
    auto surface = create_surface(width, height);
    context_->OMSetRenderTargets(0, nullptr, nullptr);
    if (swap_) {
        check_hresult(swap_->ResizeBuffers(0, width, height, DXGI_FORMAT_UNKNOWN, 0), "Resize window swap chain");
    }
    window_surface_ = std::move(surface);
}

Renderer::Surface Renderer::create_surface(uint32_t width, uint32_t height) {
    if (!width || !height || width > 16384 || height > 16384) throw std::runtime_error("Invalid GPU viewport size");
    Surface surface{};
    surface.width = width;
    surface.height = height;
    auto color = texture_desc(width, height, DXGI_FORMAT_R8G8B8A8_TYPELESS, D3D11_BIND_RENDER_TARGET);
    check_hresult(device_->CreateTexture2D(&color, nullptr, surface.color.put()), "Create offscreen color target");
    if (samples_ > 1) {
        color.SampleDesc.Count = samples_;
        check_hresult(device_->CreateTexture2D(&color, nullptr, surface.multisampled.put()), "Create multisample color target");
    }
    auto draw_color = surface.multisampled ? surface.multisampled.get() : surface.color.get();
    D3D11_RENDER_TARGET_VIEW_DESC view{};
    view.ViewDimension = samples_ > 1 ? D3D11_RTV_DIMENSION_TEXTURE2DMS : D3D11_RTV_DIMENSION_TEXTURE2D;
    view.Format = color_format;
    check_hresult(device_->CreateRenderTargetView(draw_color, &view, surface.target.put()), "Create color target view");
    view.Format = DXGI_FORMAT_R8G8B8A8_UNORM_SRGB;
    check_hresult(device_->CreateRenderTargetView(draw_color, &view, surface.linear_blend.put()), "Create linear blending view");
    auto depth = texture_desc(width, height, DXGI_FORMAT_D24_UNORM_S8_UINT, D3D11_BIND_DEPTH_STENCIL);
    depth.SampleDesc.Count = samples_;
    winrt::com_ptr<ID3D11Texture2D> depth_texture;
    check_hresult(device_->CreateTexture2D(&depth, nullptr, depth_texture.put()), "Create preview depth target");
    check_hresult(device_->CreateDepthStencilView(depth_texture.get(), nullptr, surface.depth.put()), "Create depth view");
    return surface;
}

Renderer::Geometry Renderer::upload(const void* vertices, size_t byte_count, const std::vector<uint32_t>& indices) {
    Geometry geometry;
    if (indices.empty()) return geometry;
    geometry.vertices = buffer(device_.get(), D3D11_BIND_VERTEX_BUFFER, byte_count, vertices);
    geometry.indices = buffer(device_.get(), D3D11_BIND_INDEX_BUFFER, indices.size() * sizeof(uint32_t), indices.data());
    geometry.count = static_cast<uint32_t>(indices.size());
    return geometry;
}

void Renderer::invalidate_session() {
    ui_generation_ = atlas_generation_ = scene_generation_ = 0;
    atlas_.clear();
}

void Renderer::update(Runtime& runtime, const ScriptSaberStepInfo& step, ScriptSaberFrameSample sample) {
    if (ui_generation_ != step.mesh_generations[SCRIPTSABER_PANE_MAIN]) {
        auto data = runtime.ui();
        ui_ = upload(data.vertices.data(), data.vertices.size() * sizeof(ScriptSaberUiVertex), data.indices);
        ui_vertices_ = static_cast<uint32_t>(data.vertices.size());
        batches_ = std::move(data.batches);
        ui_generation_ = step.mesh_generations[SCRIPTSABER_PANE_MAIN];
    }
    if (atlas_generation_ != step.atlas_generation) {
        atlas_.resize(step.atlas_pages);
        for (uint32_t index = 0; index < atlas_.size(); ++index) {
            auto& page = atlas_[index];
            auto data = runtime.atlas(index, page.generation);
            if (data.pixels.empty()) continue;
            const auto& info = data.info;
            auto desc = texture_desc(info.width, info.height, DXGI_FORMAT_R8_UNORM, D3D11_BIND_SHADER_RESOURCE);
            desc.Usage = D3D11_USAGE_IMMUTABLE;
            D3D11_SUBRESOURCE_DATA initial{data.pixels.data(), info.width, 0};
            winrt::com_ptr<ID3D11Texture2D> texture;
            check_hresult(device_->CreateTexture2D(&desc, &initial, texture.put()), "Upload R8 SDF page");
            auto view = winrt::com_ptr<ID3D11ShaderResourceView>();
            check_hresult(device_->CreateShaderResourceView(texture.get(), nullptr, view.put()), "Create SDF view");
            page.texture = std::move(view);
            page.generation = info.generation;
        }
        atlas_generation_ = step.atlas_generation;
    }
    preview_clock_ = step.preview_time_s;
    if (scene_generation_ == step.scene_generation
        && sample.time_s == sample_.time_s && sample.speed_mps == sample_.speed_mps) return;
    scene_ = runtime.preview();
    meshes_.clear();
    trails_.clear();
    grid_ = nullptr;
    if (scene_.grid_count) {
        const auto lines = runtime.preview_grid(scene_.grid_count);
        std::vector<TrailVertex> vertices;
        vertices.reserve(lines.size() * 2);
        for (auto line = lines.rbegin(); line != lines.rend(); ++line) {
            TrailVertex point{XMFLOAT3(line->start_m), {}};
            for (unsigned i = 0; i < 4; ++i)
                point.color[i] = ((line->color >> (i * 8)) & 255) / 255.0f;
            vertices.push_back(point);
            point.position = XMFLOAT3(line->end_m);
            vertices.push_back(point);
        }
        grid_ = buffer(device_.get(), D3D11_BIND_VERTEX_BUFFER, vertices.size() * sizeof(TrailVertex), vertices.data());
    }
    saber_ = runtime.saber();
    sample_ = sample;
    for (uint32_t index = 0; index < scene_.mesh_count; ++index) {
        auto data = runtime.mesh(index);
        meshes_.push_back({upload(data.vertices.data(), data.vertices.size() * sizeof(ScriptSaberMeshVertex),
                                  data.indices), data.info, runtime.preview_material(index), runtime.preview_mesh_inverse(index)});
    }
    if (!scene_.studio && scene_.hand != SCRIPTSABER_PREVIEW_LEFT && sample.speed_mps >= 0) {
        for (const auto& update : runtime.evaluate(sample)) {
            if (update.target == SCRIPTSABER_PAINT_MESH && update.index < saber_.mesh_count
                && saber_.mesh_count <= meshes_.size()) {
                // Viewer meshes are grouped by hand, left first. The diagnostic sample uses the right hand.
                meshes_[meshes_.size() - saber_.mesh_count + update.index].info.color = update.paint.stops[0].color;
            }
        }
    }
    for (uint32_t index = 0; index < scene_.trail_count; ++index) {
        auto data = runtime.preview_trail(index);
        std::vector<TrailVertex> vertices;
        vertices.reserve(data.vertices.size());
        for (const auto& vertex : data.vertices) {
            TrailVertex point{XMFLOAT3(vertex.position), {}};
            linear_rgb(vertex.color, point.color);
            for (unsigned i = 0; i < 3; ++i) point.color[i] *= data.info.emission;
            point.color[3] = vertex.intensity;
            vertices.push_back(point);
        }
        trails_.push_back({upload(vertices.data(), vertices.size() * sizeof(TrailVertex), data.indices), data.info});
    }
    if (scene_.visible) update_particles(runtime);
    scene_generation_ = step.scene_generation;
}

void Renderer::update_particles(Runtime& runtime) {
    XMFLOAT4X4 view;
    XMStoreFloat4x4(&view, preview_view(scene_));
    ScriptSaberParticleCamera camera{};
    for (int i = 0; i < 3; ++i) {
        camera.position[i] = scene_.eye_m[i];
        camera.right[i] = view.m[i][0];
        camera.up[i] = view.m[i][1];
        camera.forward[i] = -view.m[i][2];
    }
    constexpr uint32_t capacity = 256;
    ScriptSaberParticleVertex vertices[8 * capacity];
    uint32_t indices[12 * capacity];
    uint32_t total = 0;
    additive_indices_ = 0;
    for (auto hand : {SCRIPTSABER_HAND_LEFT, SCRIPTSABER_HAND_RIGHT}) {
        auto first = indices + total * 6;
        auto counts = runtime.particles(hand, camera, vertices + total * 4, first, capacity);
        auto end = first + (counts.additive + counts.alpha) * 6;
        for (auto id = first; id != end; ++id) *id += total * 4;
        // Merge the two back-to-front alpha runs after both additive runs.
        auto dest = indices + additive_indices_;
        if (dest != first) {
            uint32_t left[6 * capacity];
            auto limit = std::copy(dest, first, left);
            auto right = first + counts.additive * 6;
            dest = std::copy(first, right, dest);
            auto distance_sq = [&](uint32_t id) {
                const auto a = vertices[id].position;
                const auto b = vertices[id + 2].position;
                float sum = 0;
                for (int i = 0; i < 3; ++i) {
                    float d = (a[i] + b[i]) * 0.5f - camera.position[i];
                    sum += d * d;
                }
                return sum;
            };
            for (auto next = left; next != limit;) {
                auto& source = right != end && distance_sq(*right) > distance_sq(*next) ? right : next;
                dest = std::copy_n(source, 6, dest);
                source += 6;
            }
        }
        additive_indices_ += counts.additive * 6;
        total += counts.additive + counts.alpha;
    }
    particles_.count = total * 6;
    if (!total) return;
    auto write = [&](auto& dest, UINT bind, UINT size, const void* data, size_t bytes) {
        if (!dest) {
            D3D11_BUFFER_DESC desc{size, D3D11_USAGE_DYNAMIC, bind, D3D11_CPU_ACCESS_WRITE};
            check_hresult(device_->CreateBuffer(&desc, nullptr, dest.put()), "Create particle buffer");
        }
        D3D11_MAPPED_SUBRESOURCE mapped{};
        check_hresult(context_->Map(dest.get(), 0, D3D11_MAP_WRITE_DISCARD, 0, &mapped), "Map particle buffer");
        memcpy(mapped.pData, data, bytes);
        context_->Unmap(dest.get(), 0);
    };
    write(particles_.vertices, D3D11_BIND_VERTEX_BUFFER, sizeof(vertices), vertices, total * 4 * sizeof(*vertices));
    write(particles_.indices, D3D11_BIND_INDEX_BUFFER, sizeof(indices), indices, particles_.count * sizeof(*indices));
}

void Renderer::draw_geometry(const Geometry& geometry, uint32_t stride, uint32_t offset, uint32_t count) {
    if (!count) return;
    UINT start = 0;
    auto vertices = geometry.vertices.get();
    context_->IASetVertexBuffers(0, 1, &vertices, &stride, &start);
    context_->IASetIndexBuffer(geometry.indices.get(), DXGI_FORMAT_R32_UINT, 0);
    context_->DrawIndexed(count, offset, 0);
}

void Renderer::draw_ui(float dpi, const Surface& surface) {
    D3D11_VIEWPORT viewport{0.0f, 0.0f, static_cast<float>(surface.width), static_cast<float>(surface.height), 0.0f, 1.0f};
    context_->RSSetViewports(1, &viewport);
    auto color = surface.target.get();
    context_->OMSetRenderTargets(1, &color, nullptr);
    const float constants[] = {2.0f * dpi / surface.width, -2.0f * dpi / surface.height, 0.0f, 0.0f};
    context_->UpdateSubresource(ui_constants_.get(), 0, nullptr, constants, 0, 0);
    context_->IASetInputLayout(ui_layout_.get());
    context_->VSSetShader(ui_vs_.get(), nullptr, 0);
    context_->PSSetShader(ui_ps_.get(), nullptr, 0);
    auto cb = ui_constants_.get();
    context_->VSSetConstantBuffers(0, 1, &cb);
    auto sampler = sampler_.get();
    context_->PSSetSamplers(0, 1, &sampler);
    for (const auto& batch : batches_) {
        const auto clip = scissor(batch.clip_rect, dpi, surface.width, surface.height);
        if (clip.right <= clip.left || clip.bottom <= clip.top) continue;
        auto atlas = batch.atlas_page == SCRIPTSABER_NO_ATLAS_PAGE ? nullptr : atlas_.at(batch.atlas_page).texture.get();
        context_->PSSetShaderResources(0, 1, &atlas);
        context_->RSSetScissorRects(1, &clip);
        draw_geometry(ui_, sizeof(ScriptSaberUiVertex), batch.index_offset, batch.index_count);
    }
    ID3D11ShaderResourceView* none = nullptr;
    context_->PSSetShaderResources(0, 1, &none);
}

void Renderer::draw_preview(float dpi, const Surface& surface) {
    if (!scene_.visible) return;
    const auto& rect = scene_.clip_rect;
    const auto clip = scissor(rect, dpi, surface.width, surface.height);
    if (clip.right <= clip.left || clip.bottom <= clip.top) return;
    D3D11_VIEWPORT viewport{rect[0] * dpi, rect[1] * dpi, (rect[2] - rect[0]) * dpi,
                            (rect[3] - rect[1]) * dpi, 0.0f, 1.0f};
    auto color = surface.target.get();
    context_->ClearDepthStencilView(surface.depth.get(), D3D11_CLEAR_DEPTH, 1.0f, 0);
    context_->RSSetScissorRects(1, &clip);
    context_->RSSetViewports(1, &viewport);
    auto cb = preview_constants_.get();
    context_->VSSetConstantBuffers(0, 1, &cb);
    context_->PSSetConstantBuffers(0, 1, &cb);
    const auto view = preview_view(scene_);
    const auto projection = XMMatrixPerspectiveFovRH(scene_.fov_y_radians, viewport.Width / viewport.Height,
                                                      scene_.near_m, scene_.far_m);
    PreviewConstants constants{};
    XMStoreFloat4x4(&constants.view_projection, view * projection);
    XMStoreFloat4x4(&constants.view_matrix, view);
    context_->UpdateSubresource(cb, 0, nullptr, &constants, 0, 0);
    if (grid_) {
        context_->OMSetRenderTargets(1, &color, nullptr);
        context_->OMSetBlendState(overlay_.get(), nullptr, UINT_MAX);
        context_->IASetInputLayout(trail_layout_.get());
        context_->VSSetShader(trail_vs_.get(), nullptr, 0);
        context_->PSSetShader(trail_ps_.get(), nullptr, 0);
        context_->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_LINELIST);
        UINT stride = sizeof(TrailVertex), offset = 0;
        auto vertices = grid_.get();
        context_->IASetVertexBuffers(0, 1, &vertices, &stride, &offset);
        context_->Draw(scene_.grid_count * 2, 0);
        context_->OMSetBlendState(blend_.get(), nullptr, UINT_MAX);
        context_->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
    }
    context_->OMSetRenderTargets(1, &color, surface.depth.get());
    context_->IASetInputLayout(preview_layout_.get());
    context_->VSSetShader(preview_vs_.get(), nullptr, 0);
    context_->RSSetState(mesh_rasterizer_.get());
    for (const auto& mesh : meshes_) {
        const auto& material = mesh.material;
        const unsigned features = (material.texture == SCRIPTSABER_TEXTURE_NOISE ? 1u : 0u)
            | (material.unlit ? 4u : material.normal_map && material.normal_height > 0 ? 2u : 0u);
        context_->PSSetShader(preview_ps_[features].get(), nullptr, 0);
        linear_rgb(mesh.info.color, constants.color);
        constants.color[3] = material.emission;
        linear_rgb(material.stripe_colors[0], constants.stripe_first);
        linear_rgb(material.stripe_colors[1], constants.stripe_second);
        const float optics[]{material.metallic, material.roughness, material.fresnel, 0.0f};
        const float noise[]{material.noise_scale, material.noise_range[0], material.noise_range[1]};
        const float stripes[]{static_cast<float>(material.stripe_repeat), static_cast<float>(material.stripe_axis)};
        const float normals[]{material.normal_scale, material.normal_height};
        std::ranges::copy(optics, constants.optics);
        std::ranges::copy(noise, constants.noise);
        std::ranges::copy(stripes, constants.stripes);
        std::ranges::copy(normals, constants.normals);
        constants.noise_seeds[0] = material.noise_seed;
        constants.noise_seeds[1] = material.normal_seed;
        constants.inverse = mesh.inverse;
        context_->UpdateSubresource(preview_constants_.get(), 0, nullptr, &constants, 0, 0);
        draw_geometry(mesh.geometry, sizeof(ScriptSaberMeshVertex), 0, mesh.geometry.count);
    }
    context_->RSSetState(rasterizer_.get());
    context_->IASetInputLayout(trail_layout_.get());
    context_->VSSetShader(trail_vs_.get(), nullptr, 0);
    context_->PSSetShader(trail_ps_.get(), nullptr, 0);
    color = surface.linear_blend.get();
    context_->OMSetRenderTargets(1, &color, surface.depth.get());
    context_->OMSetDepthStencilState(trail_depth_.get(), 0);
    for (const auto& trail : trails_) {
        context_->OMSetBlendState(trail.info.blend == SCRIPTSABER_BLEND_ALPHA ? overlay_.get() : additive_.get(), nullptr, UINT_MAX);
        draw_geometry(trail.geometry, sizeof(TrailVertex), 0, trail.geometry.count);
    }
    if (particles_.count) {
        context_->IASetInputLayout(particle_layout_.get());
        context_->VSSetShader(particle_vs_.get(), nullptr, 0);
        context_->PSSetShader(particle_ps_.get(), nullptr, 0);
        context_->OMSetBlendState(additive_.get(), nullptr, UINT_MAX);
        draw_geometry(particles_, sizeof(ScriptSaberParticleVertex), 0, additive_indices_);
        context_->OMSetBlendState(overlay_.get(), nullptr, UINT_MAX);
        draw_geometry(particles_, sizeof(ScriptSaberParticleVertex), additive_indices_, particles_.count - additive_indices_);
    }
    context_->OMSetDepthStencilState(nullptr, 0);
}

void Renderer::draw(float dpi) {
    draw(dpi, window_surface_);
}

void Renderer::draw(float dpi, const Surface& surface) {
    const float clear[4]{0, 0, 0, 1};
    context_->ClearRenderTargetView(surface.target.get(), clear);
    context_->RSSetState(rasterizer_.get());
    context_->OMSetBlendState(blend_.get(), nullptr, UINT_MAX);
    context_->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
    draw_ui(dpi, surface);
    draw_preview(dpi, surface);
    context_->OMSetRenderTargets(0, nullptr, nullptr);
    if (surface.multisampled) {
        context_->ResolveSubresource(surface.color.get(), 0, surface.multisampled.get(), 0, color_format);
    }
}

void Renderer::present() {
    if (!swap_) return;
    winrt::com_ptr<ID3D11Texture2D> back;
    check_hresult(swap_->GetBuffer(0, IID_PPV_ARGS(back.put())), "Get window back buffer");
    context_->CopyResource(back.get(), window_surface_.color.get());
    check_hresult(swap_->Present(1, 0), "Present window frame");
}

void Renderer::capture(const fs::path& path) {
    const auto& surface = window_surface_;
    write_bytes(path, readback(surface, {0, 0, 0, surface.width, surface.height, 1}).png());
}

BgraImage Renderer::capture_preview(const std::array<double, 4>& rect, float dpi) {
    auto edge = [dpi](double logical, UINT min, UINT max, bool upper) {
        if (!std::isfinite(logical)) throw std::runtime_error("Invalid preview rectangle");
        const auto pixel = logical * dpi;
        return static_cast<UINT>(std::clamp(upper ? std::ceil(pixel) : std::floor(pixel),
                                           static_cast<double>(min), static_cast<double>(max)));
    };
    const auto& surface = window_surface_;
    const auto left = edge(rect[0], 0, surface.width - 1, false);
    const auto top = edge(rect[1], 0, surface.height - 1, false);
    const auto right = edge(rect[2], left + 1, surface.width, true);
    const auto bottom = edge(rect[3], top + 1, surface.height, true);
    return readback(surface, {left, top, 0, right, bottom, 1});
}

BgraImage Renderer::capture_offscreen(uint32_t width, uint32_t height) {
    const auto surface = create_surface(width, height);
    D3D11_VIEWPORT viewport{};
    UINT count = 1;
    context_->RSGetViewports(&count, &viewport);
    try {
        draw(1.0f, surface);
    } catch (...) {
        context_->OMSetRenderTargets(0, nullptr, nullptr);
        context_->RSSetViewports(count, &viewport);
        throw;
    }
    context_->RSSetViewports(count, &viewport);
    return readback(surface, {0, 0, 0, width, height, 1});
}

BgraImage Renderer::readback(const Surface& surface, const D3D11_BOX& region) {
    const auto width = region.right - region.left;
    const auto height = region.bottom - region.top;
    const size_t stride = static_cast<size_t>(width) * 4;
    BgraImage image{width, height, std::vector<uint8_t>(stride * height)};
    auto description = texture_desc(width, height, color_format, 0);
    description.Usage = D3D11_USAGE_STAGING;
    description.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
    winrt::com_ptr<ID3D11Texture2D> staging;
    check_hresult(device_->CreateTexture2D(&description, nullptr, staging.put()), "Create GPU readback texture");
    context_->CopySubresourceRegion(staging.get(), 0, 0, 0, 0, surface.color.get(), 0, &region);
    D3D11_MAPPED_SUBRESOURCE pixels{};
    check_hresult(context_->Map(staging.get(), 0, D3D11_MAP_READ, 0, &pixels), "Read GPU frame");
    for (UINT y = 0; y < height; ++y) {
        const auto source = static_cast<const uint8_t*>(pixels.pData) + static_cast<size_t>(y) * pixels.RowPitch;
        auto row = image.pixels.data() + y * stride;
        memcpy(row, source, stride);
        for (size_t x = 0; x < stride; x += 4) std::swap(row[x], row[x + 2]);
    }
    context_->Unmap(staging.get(), 0);
    return image;
}

JsonObject Renderer::snapshot() const {
    JsonObject result;
    field(result, L"renderer", L"D3D11 hardware");
    field(result, L"samples", samples_);
    field(result, L"width", window_surface_.width);
    field(result, L"height", window_surface_.height);
    field(result, L"uiGeneration", ui_generation_);
    field(result, L"uiVertices", ui_vertices_);
    field(result, L"uiIndices", ui_.count);
    field(result, L"uiBatches", static_cast<double>(batches_.size()));
    field(result, L"atlasGeneration", atlas_generation_);
    field(result, L"atlasPages", static_cast<double>(atlas_.size()));
    field(result, L"sceneGeneration", scene_generation_);
    flag(result, L"previewVisible", scene_.visible != 0);
    field(result, L"previewGridLines", scene_.grid_count);
    field(result, L"previewHand", scene_.hand);
    flag(result, L"studioPreview", scene_.studio != 0);
    field(result, L"previewModelScale", scene_.model_scale);
    JsonArray clip;
    for (float edge : scene_.clip_rect) clip.Append(JsonValue::CreateNumberValue(edge));
    result.SetNamedValue(L"previewClip", clip);
    JsonArray meshes;
    for (const auto& mesh : meshes_) {
        JsonObject info;
        field(info, L"part", mesh.info.part);
        field(info, L"vertices", mesh.info.vertex_count);
        field(info, L"indices", mesh.info.index_count);
        field(info, L"color", mesh.info.color);
        meshes.Append(info);
    }
    result.SetNamedValue(L"previewMeshes", meshes);
    flag(result, L"enabled", saber_.enabled != 0);
    flag(result, L"stockTrail", saber_.stock_trail != 0);
    field(result, L"eventMask", saber_.event_mask);
    field(result, L"previewTime", preview_clock_);
    field(result, L"diagnosticTime", sample_.time_s);
    field(result, L"previewSpeed", sample_.speed_mps >= 0 && !scene_.studio ? sample_.speed_mps : scene_.speed_mps);
    JsonArray trails;
    for (const auto& trail : trails_) {
        JsonObject info;
        field(info, L"blend", trail.info.blend);
        field(info, L"sections", trail.info.vertex_count / 2);
        field(info, L"emission", trail.info.emission);
        trails.Append(info);
    }
    result.SetNamedValue(L"previewTrails", trails);
    return result;
}
}
