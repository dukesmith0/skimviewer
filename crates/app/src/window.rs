//! Puts the picture of the model and egui's panels on the screen.

use egui::epaint::{ClippedPrimitive, ImageData, Primitive, Vertex, textures::TexturesDelta};
use egui::{Color32, ColorImage, TextureId};
use skimview_core::render::{PANEL_SHADERS, Renderer, made};
use std::collections::HashMap;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, PCSTR, Result};

pub struct Screen {
    pub renderer: Renderer,
    pub painter: Painter,
    swap_chain: IDXGISwapChain1,
    size: (u32, u32),
    back: Option<ID3D11Texture2D>,
}

/// Draws egui's panels.
pub struct Painter {
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    layout: ID3D11InputLayout,
    rasterizer: ID3D11RasterizerState,
    blend: ID3D11BlendState,
    sampler: ID3D11SamplerState,
    /// Kept in memory too, because egui only sends what changed, and a new graphics device starts with nothing.
    textures: HashMap<TextureId, (ColorImage, Option<ID3D11ShaderResourceView>)>,
    /// Not needed any more after the next picture.
    freed: Vec<TextureId>,
    /// What shines through where no panel and no picture covers a whole pixel.
    pub behind: Color32,
}

impl Screen {
    pub fn new(renderer: Renderer, window: HWND, (width, height): (u32, u32)) -> Result<Self> {
        let description = DXGI_SWAP_CHAIN_DESC1 {
            Width: width.max(1),
            Height: height.max(1),
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_NONE, // while the window is resized, show the old picture as it is and not stretched
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            ..Default::default()
        };
        // SAFETY: the description outlives its call, and the window is ours and open.
        let swap_chain = unsafe {
            let dxgi: IDXGIDevice1 = renderer.device.cast()?;
            dxgi.SetMaximumFrameLatency(1)?;
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let swap_chain = factory.CreateSwapChainForHwnd(&renderer.device, window, &description, None, None)?;
            factory.MakeWindowAssociation(window, DXGI_MWA_NO_ALT_ENTER)?;
            swap_chain
        };
        Ok(Self { swap_chain, size: (width, height), back: None, painter: Painter::new(&renderer)?, renderer })
    }

    /// Starts again after the graphics driver was restarted or removed.
    pub fn again(self, window: HWND) -> Result<Self> {
        let Self { size, painter, renderer, swap_chain, back } = self;
        let software = renderer.software;
        // SAFETY: plain calls. Without them the old swap chain would still be there for a moment.
        unsafe {
            renderer.context.ClearState();
            renderer.context.Flush();
        }
        drop((renderer, swap_chain, back)); // a window can only have one swap chain
        let mut new = Self::new(Renderer::new(software)?, window, size)?;
        new.painter.textures = painter.textures.into_iter().map(|(id, (image, _))| (id, (image, None))).collect();
        Ok(new)
    }

    /// `model` is a picture and where its left top corner goes.
    pub fn present(&mut self, size: (u32, u32), model: Option<(&ID3D11Texture2D, u32, u32)>, panels: &[ClippedPrimitive], scale: f32) -> Result<()> {
        // SAFETY: the back buffer is let go of before the swap chain changes its size.
        unsafe {
            if size != self.size {
                self.back = None;
                self.renderer.context.ClearState();
                self.swap_chain.ResizeBuffers(0, size.0, size.1, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
                self.size = size;
            }
            let back = match self.back.take() {
                Some(back) => back,
                None => self.swap_chain.GetBuffer(0)?,
            };
            self.painter.paint(&self.renderer, &back, size, model, panels, scale)?;
            self.back = Some(back);
            self.swap_chain.Present(1, DXGI_PRESENT(0)).ok()
        }
    }
}

impl Painter {
    pub fn new(renderer: &Renderer) -> Result<Self> {
        let d = &renderer.device;
        let element = |name: &'static std::ffi::CStr, format, offset| D3D11_INPUT_ELEMENT_DESC {
            SemanticName: PCSTR(name.as_ptr().cast()),
            Format: format,
            AlignedByteOffset: offset,
            InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
            ..Default::default()
        };
        const { assert!(size_of::<Vertex>() == 20) };
        let elements = [
            element(c"POSITION", DXGI_FORMAT_R32G32_FLOAT, 0),
            element(c"TEXCOORD", DXGI_FORMAT_R32G32_FLOAT, 8),
            element(c"COLOR", DXGI_FORMAT_R8G8B8A8_UNORM, 16),
        ];
        let rasterizer = D3D11_RASTERIZER_DESC { FillMode: D3D11_FILL_SOLID, CullMode: D3D11_CULL_NONE, ScissorEnable: true.into(), ..Default::default() };
        let mut blend = D3D11_BLEND_DESC::default();
        blend.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            SrcBlend: D3D11_BLEND_ONE,
            DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D11_BLEND_OP_ADD,
            SrcBlendAlpha: D3D11_BLEND_ONE,
            DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOpAlpha: D3D11_BLEND_OP_ADD,
            RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
        };
        let sampler = D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            ComparisonFunc: D3D11_COMPARISON_NEVER,
            MaxLOD: f32::MAX,
            ..Default::default()
        };
        // SAFETY: every description outlives its call, and `made` passes a valid out pointer.
        unsafe {
            Ok(Self {
                vs: made(|o| d.CreateVertexShader(PANEL_SHADERS[0], None, Some(o)))?,
                ps: made(|o| d.CreatePixelShader(PANEL_SHADERS[1], None, Some(o)))?,
                layout: made(|o| d.CreateInputLayout(&elements, PANEL_SHADERS[0], Some(o)))?,
                rasterizer: made(|o| d.CreateRasterizerState(&rasterizer, Some(o)))?,
                blend: made(|o| d.CreateBlendState(&blend, Some(o)))?,
                sampler: made(|o| d.CreateSamplerState(&sampler, Some(o)))?,
                textures: HashMap::new(),
                freed: Vec::new(),
                behind: Color32::TRANSPARENT,
            })
        }
    }

    fn texture(device: &ID3D11Device, image: &ColorImage) -> Result<ID3D11ShaderResourceView> {
        let [width, height] = image.resolution().map(|v| v as u32);
        let description = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_IMMUTABLE,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            ..Default::default()
        };
        assert_eq!(image.pixels().len(), (width * height) as usize);
        let initial = D3D11_SUBRESOURCE_DATA { pSysMem: image.pixels().as_ptr().cast(), SysMemPitch: width * 4, SysMemSlicePitch: 0 };
        // SAFETY: the image has `height` rows of `width` pixels of 4 bytes, and outlives the call.
        unsafe {
            let texture = made(|o| device.CreateTexture2D(&description, Some(&initial), Some(o)))?;
            made(|o| device.CreateShaderResourceView(&texture, None, Some(o)))
        }
    }

    /// Marks the whole image to be sent again even if a part changed: that is only when new letters are needed.
    pub fn update(&mut self, mut delta: TexturesDelta) {
        self.textures.retain(|id, _| !self.freed.contains(id));
        self.freed = std::mem::take(&mut delta.free).into_iter().collect();
        for (id, changes) in std::mem::take(&mut delta.set) {
            let (whole, view) = self.textures.entry(id).or_default();
            *view = None;
            for change in changes {
                let ImageData::Color(part) = change.image;
                let Some([left, top]) = change.pos else {
                    *whole = (*part).clone();
                    continue;
                };
                for y in 0..part.height() {
                    let to = (top + y) * whole.width() + left;
                    whole.pixels_mut()[to..to + part.width()].copy_from_slice(&part.pixels()[y * part.width()..][..part.width()]);
                }
            }
        }
    }

    pub fn paint(&mut self, renderer: &Renderer, target: &ID3D11Texture2D, size: (u32, u32), model: Option<(&ID3D11Texture2D, u32, u32)>, panels: &[ClippedPrimitive], scale: f32) -> Result<()> {
        let missing: Vec<TextureId> = self.textures.iter().filter(|(_, t)| t.1.is_none()).map(|(id, _)| *id).collect();
        for id in missing {
            let view = Self::texture(&renderer.device, &self.textures[&id].0)?;
            self.textures.entry(id).and_modify(|t| t.1 = Some(view));
        }
        let c = &renderer.context;
        // SAFETY: everything bound here belongs to this device and lives until the end of the call. The ranges come
        // from the buffers made just above them.
        unsafe {
            let view = made(|o| renderer.device.CreateRenderTargetView(target, None, Some(o)))?;
            c.ClearRenderTargetView(&view, &self.behind.to_normalized_gamma_f32());
            if let Some((picture, left, top)) = model {
                c.CopySubresourceRegion(target, 0, left, top, 0, picture, 0, None);
            }

            let meshes = panels.iter().filter_map(|p| if let Primitive::Mesh(m) = &p.primitive { Some((p.clip_rect, m)) } else { None });
            let vertices: Vec<Vertex> = meshes.clone().flat_map(|(_, m)| m.vertices.iter().copied()).collect();
            let indices: Vec<u32> = meshes.clone().flat_map(|(_, m)| m.indices.iter().copied()).collect();
            let vertices = renderer.buffer::<[u32; 5]>(bytemuck::cast_slice(&vertices), D3D11_BIND_VERTEX_BUFFER)?;
            let indices = renderer.buffer(&indices, D3D11_BIND_INDEX_BUFFER)?;
            let points = renderer.buffer(&[size.0 as f32 / scale, size.1 as f32 / scale, 0., 0.], D3D11_BIND_CONSTANT_BUFFER)?;
            c.OMSetRenderTargets(Some(&[Some(view)]), None);
            c.OMSetBlendState(&self.blend, None, u32::MAX);
            c.RSSetState(&self.rasterizer);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: size.0 as f32, Height: size.1 as f32, MaxDepth: 1., ..Default::default() }]));
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.IASetInputLayout(&self.layout);
            c.IASetVertexBuffers(0, 1, Some(&Some(vertices)), Some(&(size_of::<Vertex>() as u32)), Some(&0));
            c.IASetIndexBuffer(&indices, DXGI_FORMAT_R32_UINT, 0);
            c.VSSetShader(&self.vs, None);
            c.VSSetConstantBuffers(1, Some(&[Some(points)]));
            c.PSSetShader(&self.ps, None);
            c.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            let (mut index, mut vertex) = (0, 0);
            for (clip, mesh) in meshes {
                let edge = |v: f32, most: u32| (v * scale).round().clamp(0., most as f32) as i32;
                let clip = RECT { left: edge(clip.min.x, size.0), top: edge(clip.min.y, size.1), right: edge(clip.max.x, size.0), bottom: edge(clip.max.y, size.1) };
                if let Some((_, texture @ Some(_))) = self.textures.get(&mesh.texture_id) {
                    c.RSSetScissorRects(Some(&[clip]));
                    c.PSSetShaderResources(0, Some(std::slice::from_ref(texture)));
                    c.DrawIndexed(mesh.indices.len() as u32, index, vertex);
                }
                index += mesh.indices.len() as u32;
                vertex += mesh.vertices.len() as i32;
            }
            c.PSSetShaderResources(0, Some(&[None]));
            c.OMSetRenderTargets(None, None);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP};
    use windows::core::w;

    /// Windows allows one swap chain for each window, and does not always remove the old one at once.
    #[test]
    fn a_new_graphics_device_takes_over_the_window() {
        // SAFETY: a plain window that never becomes visible.
        let window = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WS_POPUP, 0, 0, 64, 48, None, None, None, None) }.unwrap();
        let mut screen = Screen::new(Renderer::new(true).unwrap(), window, (64, 48)).unwrap();
        let mut news = TexturesDelta::default();
        news.set.entry(TextureId::default()).or_default().push(egui::epaint::ImageDelta::full(ColorImage::filled([2, 2], egui::Color32::WHITE), Default::default()));
        screen.painter.update(news);
        for size in [(64, 48), (80, 40)] {
            screen.present(size, None, &[], 1.).unwrap();
        }
        let mut screen = screen.again(window).unwrap();
        assert_eq!(screen.painter.textures.len(), 1);
        screen.present((64, 48), None, &[], 1.).unwrap();
        // SAFETY: the window is ours.
        unsafe { DestroyWindow(window) }.unwrap();
    }
}
