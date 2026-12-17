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
    BgraImage capture_offscreen(uint32_t width, uint32_t height);
    JsonObject snapshot() const;

private:
    struct Surface {
        uint32_t width;
        uint32_t height;
        winrt::com_ptr<ID3D11Texture2D> multisampled;
        winrt::com_ptr<ID3D11Texture2D> color;
        winrt::com_ptr<ID3D11RenderTargetView> target;
        winrt::com_ptr<ID3D11RenderTargetView> linear_blend;
        winrt::com_ptr<ID3D11DepthStencilView> depth;
    };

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
        ScriptSaberPreviewRigidTransform inverse;
    };

    struct PreviewTrail {
        Geometry geometry;
        ScriptSaberPreviewTrailInfo info;
    };

    Geometry upload(const void* vertices, size_t byte_count, const std::vector<uint32_t>& indices);
    void draw_geometry(const Geometry& geometry, uint32_t stride, uint32_t offset, uint32_t count);
    Surface create_surface(uint32_t width, uint32_t height);
    void draw(float dpi, const Surface& surface);
    void draw_ui(float dpi, const Surface& surface);
    void draw_preview(float dpi, const Surface& surface);
    BgraImage readback(const Surface& surface, const D3D11_BOX& region);

    winrt::com_ptr<ID3D11Device> device_;
    winrt::com_ptr<ID3D11DeviceContext> context_;
    winrt::com_ptr<IDXGISwapChain1> swap_;
    UINT samples_ = 1;
    Surface window_surface_{};
    winrt::com_ptr<ID3D11RasterizerState> rasterizer_;
    winrt::com_ptr<ID3D11RasterizerState> mesh_rasterizer_;
    winrt::com_ptr<ID3D11BlendState> blend_;
    winrt::com_ptr<ID3D11BlendState> overlay_;
    winrt::com_ptr<ID3D11BlendState> additive_;
    winrt::com_ptr<ID3D11DepthStencilState> trail_depth_;
    winrt::com_ptr<ID3D11SamplerState> sampler_;
    winrt::com_ptr<ID3D11VertexShader> ui_vs_;
    winrt::com_ptr<ID3D11PixelShader> ui_ps_;
    winrt::com_ptr<ID3D11InputLayout> ui_layout_;
    winrt::com_ptr<ID3D11Buffer> ui_constants_;
    winrt::com_ptr<ID3D11VertexShader> preview_vs_;
    std::array<winrt::com_ptr<ID3D11PixelShader>, 6> preview_ps_;
    winrt::com_ptr<ID3D11InputLayout> preview_layout_;
    winrt::com_ptr<ID3D11Buffer> preview_constants_;

    winrt::com_ptr<ID3D11VertexShader> trail_vs_;
    winrt::com_ptr<ID3D11PixelShader> trail_ps_;
    winrt::com_ptr<ID3D11InputLayout> trail_layout_;

    uint32_t ui_generation_ = 0;
    uint32_t atlas_generation_ = 0;
    uint32_t scene_generation_ = 0;
    uint32_t ui_vertices_ = 0;
    void update_particles(Runtime& runtime);
    winrt::com_ptr<ID3D11VertexShader> particle_vs_;
    winrt::com_ptr<ID3D11PixelShader> particle_ps_;
    winrt::com_ptr<ID3D11InputLayout> particle_layout_;
    Geometry particles_;
    uint32_t additive_indices_ = 0;
    Geometry ui_;
    std::vector<ScriptSaberUiDrawBatch> batches_;
    std::vector<FontPage> atlas_;
    ScriptSaberPreviewScene scene_{};
    ScriptSaberSaberInfo saber_{};
    ScriptSaberFrameSample sample_{};
    double preview_clock_ = 0;
    std::vector<PreviewMesh> meshes_;
    std::vector<PreviewTrail> trails_;
    winrt::com_ptr<ID3D11Buffer> grid_;
};
}
