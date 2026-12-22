//! 显卡这一层：设备、三段着色器、贴图。不知道画的是什么。
use std::mem::size_of;
use windows::{
    core::{s, Interface, Result},
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::*,
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
    },
};

macro_rules! code {
    ($n:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $n))
    };
}
pub const FORMAT: DXGI_FORMAT = DXGI_FORMAT_B8G8R8A8_UNORM;
/// 一次最多画几颗火花
pub const DOTS: usize = 900;

struct Prog(ID3D11VertexShader, ID3D11PixelShader);
#[derive(Clone)]
pub struct Tex(ID3D11ShaderResourceView);

/// 一颗火花。和 dot.hlsl 的输入一一对应
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Dot {
    pub head: [f32; 2],
    pub tail: [f32; 2],
    pub color: [f32; 4],
    pub radius: f32,
    pub kind: f32,
}

pub struct Gpu {
    pub dev: ID3D11Device,
    pub ctx: ID3D11DeviceContext,
    pub d2d: ID2D1DeviceContext,
    fx: Prog,
    dot: Prog,
    pic: Prog,
    layout: ID3D11InputLayout,
    blend: ID3D11BlendState,
    smp: ID3D11SamplerState,
    cb: ID3D11Buffer,
    vb: ID3D11Buffer,
}

impl Gpu {
    pub fn new() -> Result<Self> {
        unsafe {
            let (mut dev, mut ctx) = (None, None);
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT
                    | D3D11_CREATE_DEVICE_SINGLETHREADED
                    // 画得少，不用驱动另开一堆线程
                    | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut dev),
                None,
                Some(&mut ctx),
            )?;
            let (dev, ctx) = (dev.unwrap(), ctx.unwrap());
            let d2d = D2D1CreateDevice(&dev.cast::<IDXGIDevice>()?, None)?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let prog = |vs: &[u8], ps: &[u8]| -> Result<Prog> {
                let (mut v, mut p) = (None, None);
                dev.CreateVertexShader(vs, None, Some(&mut v))?;
                dev.CreatePixelShader(ps, None, Some(&mut p))?;
                Ok(Prog(v.unwrap(), p.unwrap()))
            };
            let item = |name, format, at| D3D11_INPUT_ELEMENT_DESC {
                SemanticName: name,
                Format: format,
                AlignedByteOffset: at,
                InputSlotClass: D3D11_INPUT_PER_INSTANCE_DATA,
                InstanceDataStepRate: 1,
                ..Default::default()
            };
            let mut layout = None;
            dev.CreateInputLayout(
                &[
                    item(s!("SEG"), DXGI_FORMAT_R32G32B32A32_FLOAT, 0),
                    item(s!("COLOR"), DXGI_FORMAT_R32G32B32A32_FLOAT, 16),
                    item(s!("SHAPE"), DXGI_FORMAT_R32G32_FLOAT, 32),
                ],
                code!("dot.vs"),
                Some(&mut layout),
            )?;
            let mut bd = D3D11_BLEND_DESC::default();
            bd.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            let mut blend = None;
            dev.CreateBlendState(&bd, Some(&mut blend))?;
            let mut smp = None;
            dev.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    ComparisonFunc: D3D11_COMPARISON_NEVER,
                    MaxLOD: f32::MAX,
                    ..Default::default()
                },
                Some(&mut smp),
            )?;
            let buffer = |bytes: usize, bind: D3D11_BIND_FLAG| -> Result<ID3D11Buffer> {
                let mut b = None;
                dev.CreateBuffer(
                    &D3D11_BUFFER_DESC {
                        ByteWidth: bytes as u32,
                        Usage: D3D11_USAGE_DYNAMIC,
                        BindFlags: bind.0 as u32,
                        CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                        ..Default::default()
                    },
                    None,
                    Some(&mut b),
                )?;
                Ok(b.unwrap())
            };
            Ok(Self {
                fx: prog(code!("fx.vs"), code!("fx.ps"))?,
                dot: prog(code!("dot.vs"), code!("dot.ps"))?,
                pic: prog(code!("pic.vs"), code!("pic.ps"))?,
                layout: layout.unwrap(),
                blend: blend.unwrap(),
                smp: smp.unwrap(),
                cb: buffer(size_of::<Uniforms>(), D3D11_BIND_CONSTANT_BUFFER)?,
                vb: buffer(DOTS * size_of::<Dot>(), D3D11_BIND_VERTEX_BUFFER)?,
                dev,
                ctx,
                d2d,
            })
        }
    }

    /// 字节必须是预乘过透明度的 RGBA
    pub fn texture(&self, w: u32, h: u32, rgba: &[u8]) -> Result<Tex> {
        assert_eq!(rgba.len(), (w * h * 4) as usize);
        unsafe {
            let (mut t, mut v) = (None, None);
            self.dev.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Width: w,
                    Height: h,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_IMMUTABLE,
                    BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                    ..Default::default()
                },
                Some(&D3D11_SUBRESOURCE_DATA {
                    pSysMem: rgba.as_ptr().cast(),
                    SysMemPitch: w * 4,
                    SysMemSlicePitch: 0,
                }),
                Some(&mut t),
            )?;
            self.dev
                .CreateShaderResourceView(&t.unwrap(), None, Some(&mut v))?;
            Ok(Tex(v.unwrap()))
        }
    }

    pub fn target(&self, t: &ID3D11Texture2D) -> Result<ID3D11RenderTargetView> {
        let mut v = None;
        unsafe { self.dev.CreateRenderTargetView(t, None, Some(&mut v))? };
        Ok(v.unwrap())
    }

    /// 让 Direct2D 往这张图上画
    pub fn canvas(&self, s: &IDXGISurface) -> Result<ID2D1Bitmap1> {
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: FORMAT,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        unsafe { self.d2d.CreateBitmapFromDxgiSurface(s, Some(&props)) }
    }

    pub fn begin(&self, rtv: &ID3D11RenderTargetView, w: u32, h: u32) {
        unsafe {
            let c = &self.ctx;
            c.ClearRenderTargetView(rtv, &[0.0; 4]);
            c.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
            c.OMSetBlendState(&self.blend, None, u32::MAX);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT {
                Width: w as f32,
                Height: h as f32,
                MaxDepth: 1.0,
                ..Default::default()
            }]));
            let cb = [Some(self.cb.clone())];
            c.VSSetConstantBuffers(0, Some(&cb));
            c.PSSetConstantBuffers(0, Some(&cb));
            c.PSSetSamplers(0, Some(&[Some(self.smp.clone())]));
        }
    }
    pub fn end(&self) {
        unsafe { self.ctx.OMSetRenderTargets(None, None) }
    }

    unsafe fn upload<T: Copy>(&self, b: &ID3D11Buffer, data: &[T]) -> Result<()> {
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        self.ctx
            .Map(b, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut m))?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), m.pData.cast(), data.len());
        self.ctx.Unmap(b, 0);
        Ok(())
    }
    unsafe fn use_prog(&self, p: &Prog, strip: bool) {
        self.ctx.VSSetShader(&p.0, None);
        self.ctx.PSSetShader(&p.1, None);
        self.ctx.IASetPrimitiveTopology(if strip {
            D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP
        } else {
            D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST
        });
    }

    pub fn full(&self, u: &Uniforms) -> Result<()> {
        unsafe {
            self.upload(&self.cb, std::slice::from_ref(u))?;
            self.use_prog(&self.fx, false);
            self.ctx.Draw(3, 0);
        }
        Ok(())
    }
    pub fn dots(&self, res: [f32; 2], dots: &[Dot]) -> Result<()> {
        let n = dots.len().min(DOTS);
        if n == 0 {
            return Ok(());
        }
        unsafe {
            self.upload(&self.cb, &[res])?;
            self.upload(&self.vb, &dots[..n])?;
            self.use_prog(&self.dot, true);
            let c = &self.ctx;
            c.IASetInputLayout(&self.layout);
            c.IASetVertexBuffers(
                0,
                1,
                Some(&Some(self.vb.clone())),
                Some(&(size_of::<Dot>() as u32)),
                Some(&0),
            );
            c.DrawInstanced(4, n as u32, 0, 0);
            c.IASetInputLayout(None);
        }
        Ok(())
    }
    /// `dst`、`src` 都是左、上、右、下，0～1
    pub fn pic(&self, t: &Tex, dst: [f32; 4], src: [f32; 4], alpha: f32, glow: f32) -> Result<()> {
        unsafe {
            self.upload(&self.cb, &[dst, src, [alpha, glow, 0.0, 0.0]])?;
            self.use_prog(&self.pic, true);
            self.ctx.PSSetShaderResources(0, Some(&[Some(t.0.clone())]));
            self.ctx.Draw(4, 0);
            self.ctx.PSSetShaderResources(0, Some(&[None]));
        }
        Ok(())
    }

    /// 画完读回内存，给测试看图用
    pub fn read(&self, t: &ID3D11Texture2D) -> Result<Vec<u8>> {
        unsafe {
            let mut d = D3D11_TEXTURE2D_DESC::default();
            t.GetDesc(&mut d);
            let (w, h) = (d.Width as usize, d.Height as usize);
            d.Usage = D3D11_USAGE_STAGING;
            d.BindFlags = 0;
            d.MiscFlags = 0;
            d.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let mut copy = None;
            self.dev.CreateTexture2D(&d, None, Some(&mut copy))?;
            let copy = copy.unwrap();
            self.ctx.CopyResource(&copy, t);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let mut out = Vec::with_capacity(w * h * 4);
            for y in 0..h {
                let row = m.pData.cast::<u8>().add(y * m.RowPitch as usize);
                out.extend_from_slice(std::slice::from_raw_parts(row, w * 4));
            }
            self.ctx.Unmap(&copy, 0);
            Ok(out)
        }
    }
}

/// 和 fx.hlsl 开头那一块一一对应
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Uniforms {
    pub res: [f32; 2],
    pub t: f32,
    pub edge: f32,
    pub a: [f32; 3],
    pub width: f32,
    pub b: [f32; 3],
    pub flash: f32,
    pub flash_color: [f32; 3],
    pub flash_style: f32,
    pub mode: i32,
    pub pad: [f32; 3],
    pub shock: [[f32; 4]; 4],
}
