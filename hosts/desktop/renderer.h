#pragma once

#include "runtime.h"

#include <d3d11.h>
#include <dxgi1_2.h>

#include <array>

namespace desktop {
struct BgraImage {
    uint32_t width;
    uint32_t height;
    std::vector<uint8_t> pixels;
    std::string png() const;
};

class Renderer {
public:
    explicit Renderer(HWND window);
    void resize(uint32_t width, uint32_t height);
    void update(Runtime& runtime, const ScriptSaberStepInfo& step, ScriptSaberFrameSample sample);
    void invalidate_session();
    void draw(float dpi);
    void present();
    void capture(const fs::path& path);
    BgraImage capture_preview(const std::array<double, 4>& rect, float dpi);
    JsonObject snapshot() const;

private:
    struct Geometry {
        winrt::com_ptr<ID3D11Buffer> vertices;
        winrt::com_ptr<ID3D11Buffer> indices;
        uint32_t count = 0;
    };
    struct FontPage {
        uint32_t generation = 0;
        winrt::com_ptr<ID3D11ShaderResourceView> texture;
    };
    struct PreviewMesh {
        Geometry geometry;
        ScriptSaberMeshInfo info;
        ScriptSaberMaterialInfo material;
    };

    struct PreviewTrail {
        Geometry geometry;
        ScriptSaberPreviewTrailInfo info;
    };

    Geometry upload(const void* vertices, size_t byte_count, const std::vector<uint32_t>& indices);
    void draw_geometry(const Geometry& geometry, uint32_t stride, uint32_t offset, uint32_t count);
    void draw_ui(float dpi);
    void draw_preview(float dpi);
    BgraImage readback(const D3D11_BOX& region);

    winrt::com_ptr<ID3D11Device> device_;
    winrt::com_ptr<ID3D11DeviceContext> context_;
    winrt::com_ptr<IDXGISwapChain1> swap_;
    UINT samples_ = 1;
    winrt::com_ptr<ID3D11Texture2D> multisampled_;
    winrt::com_ptr<ID3D11Texture2D> color_;
    winrt::com_ptr<ID3D11RenderTargetView> target_;
    winrt::com_ptr<ID3D11DepthStencilView> depth_;
    winrt::com_ptr<ID3D11RasterizerState> rasterizer_;
    winrt::com_ptr<ID3D11RasterizerState> mesh_rasterizer_;
    winrt::com_ptr<ID3D11BlendState> blend_;
    winrt::com_ptr<ID3D11BlendState> additive_;
    winrt::com_ptr<ID3D11DepthStencilState> trail_depth_;
    winrt::com_ptr<ID3D11SamplerState> sampler_;
    winrt::com_ptr<ID3D11VertexShader> ui_vs_;
    winrt::com_ptr<ID3D11PixelShader> ui_ps_;
    winrt::com_ptr<ID3D11InputLayout> ui_layout_;
    winrt::com_ptr<ID3D11Buffer> ui_constants_;
    winrt::com_ptr<ID3D11VertexShader> preview_vs_;
    winrt::com_ptr<ID3D11PixelShader> preview_ps_;
    winrt::com_ptr<ID3D11InputLayout> preview_layout_;
    winrt::com_ptr<ID3D11Buffer> preview_constants_;

    winrt::com_ptr<ID3D11VertexShader> trail_vs_;
    winrt::com_ptr<ID3D11PixelShader> trail_ps_;
    winrt::com_ptr<ID3D11InputLayout> trail_layout_;

    uint32_t width_ = 0;
    uint32_t height_ = 0;
    uint32_t ui_generation_ = 0;
    uint32_t atlas_generation_ = 0;
    uint32_t scene_generation_ = 0;
    uint32_t ui_vertices_ = 0;
    Geometry ui_;
    std::vector<ScriptSaberUiDrawBatch> batches_;
    std::vector<FontPage> atlas_;
    ScriptSaberPreviewScene scene_{};
    ScriptSaberSaberInfo saber_{};
    ScriptSaberFrameSample sample_{};
    std::vector<PreviewMesh> meshes_;
    std::vector<PreviewTrail> trails_;
};
}
