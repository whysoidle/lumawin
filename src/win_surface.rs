//! Per-window graphics resources. The main window and non-layered flyout each use a composition
//! swap chain. A layered click-through HUD or a failed device uses solid pixels.
use std::{
    cell::{Cell, RefCell},
    mem::ManuallyDrop,
    ops::Deref,
};
use windows::Win32::{
    Foundation::{E_FAIL, HMODULE, HWND},
    Graphics::{
        Direct2D::{Common::*, *},
        Direct3D::D3D_DRIVER_TYPE_HARDWARE,
        Direct3D11::{D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice},
        DirectComposition::{
            DCompositionCreateDevice, IDCompositionDevice, IDCompositionEffectGroup,
            IDCompositionTarget,
        },
        Dxgi::{Common::*, *},
    },
};
use windows_core::{Interface, Result};
use windows_numerics::Matrix3x2;

struct Composition {
    target: IDCompositionTarget,
    effect: IDCompositionEffectGroup,
    chain: IDXGISwapChain1,
    device: IDCompositionDevice,
    opacity: Cell<f32>,
}

impl Composition {
    fn bind_buffer(chain: &IDXGISwapChain1, context: &ID2D1DeviceContext) -> Result<()> {
        unsafe {
            let buffer: IDXGISurface = chain.GetBuffer(0)?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let bitmap = context.CreateBitmapFromDxgiSurface(&buffer, Some(&props))?;
            context.SetTarget(&bitmap);
            Ok(())
        }
    }

    fn create(
        hwnd: HWND,
        size: D2D_SIZE_U,
        factory: &ID2D1Factory,
    ) -> Result<(ID2D1RenderTarget, Self)> {
        unsafe {
            let mut gpu = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut gpu),
                None,
                None,
            )?;
            let gpu = gpu.ok_or(E_FAIL)?;
            let dxgi: IDXGIDevice = gpu.cast()?;
            let parent: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: size.width,
                Height: size.height,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let chain = parent.CreateSwapChainForComposition(&gpu, &desc, None)?;
            // Use the same factory for geometries and the device context.
            let f: ID2D1Factory1 = factory.cast()?;
            let context = f
                .CreateDevice(&dxgi)?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            Self::bind_buffer(&chain, &context)?;
            let device: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            let target = device.CreateTargetForHwnd(hwnd, true)?;
            let root = device.CreateVisual()?;
            let effect = device.CreateEffectGroup()?;
            root.SetContent(&chain)?;
            root.SetEffect(&effect)?;
            target.SetRoot(&root)?;
            // Commit the initial tree only after the first complete frame.
            Ok((
                context.into(),
                Self {
                    target,
                    effect,
                    chain,
                    device,
                    opacity: Cell::new(-1.0),
                },
            ))
        }
    }
}

impl Drop for Composition {
    fn drop(&mut self) {
        unsafe {
            let _ = self.target.SetRoot(None);
            let _ = self.device.Commit();
        }
    }
}

pub struct Surface {
    layers: RefCell<Vec<ID2D1Layer>>,
    linear: RefCell<Vec<([D2D1_COLOR_F; 2], ID2D1LinearGradientBrush)>>,
    radial: RefCell<Vec<(D2D1_COLOR_F, ID2D1RadialGradientBrush)>>,
    rt: ID2D1RenderTarget,
    composition: Option<Composition>,
}

impl Deref for Surface {
    type Target = ID2D1RenderTarget;
    fn deref(&self) -> &Self::Target {
        &self.rt
    }
}

impl Surface {
    pub fn new(
        factory: &ID2D1Factory,
        hwnd: HWND,
        size: D2D_SIZE_U,
        compose: bool,
    ) -> Result<Self> {
        let composed = compose
            .then(|| Composition::create(hwnd, size, factory))
            .and_then(Result::ok);
        let (rt, composition) = if let Some((rt, device)) = composed {
            (rt, Some(device))
        } else {
            let mut props = D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                ..Default::default()
            };
            let window = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd,
                pixelSize: size,
                presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
            };
            let target =
                unsafe { factory.CreateHwndRenderTarget(&props, &window) }.or_else(|_| {
                    props.r#type = D2D1_RENDER_TARGET_TYPE_SOFTWARE;
                    unsafe { factory.CreateHwndRenderTarget(&props, &window) }
                })?;
            (target.into(), None)
        };
        Ok(Self {
            rt,
            composition,
            layers: RefCell::default(),
            linear: RefCell::default(),
            radial: RefCell::default(),
        })
    }

    /// Reuse the composition target and device throughout live resizing.
    /// On failure the caller discards the unusable render target.
    pub fn resize(&self, size: D2D_SIZE_U) -> Result<()> {
        unsafe {
            if self.GetPixelSize() == size {
                return Ok(());
            }
            if let Some(c) = &self.composition {
                let context: ID2D1DeviceContext = self.rt.cast()?;
                context.SetTarget(None);
                c.chain.ResizeBuffers(
                    0,
                    size.width,
                    size.height,
                    DXGI_FORMAT_UNKNOWN,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )?;
                Composition::bind_buffer(&c.chain, &context)?;
                c.device.Commit()?;
            } else {
                self.rt.cast::<ID2D1HwndRenderTarget>()?.Resize(&size)?;
            }
        }
        Ok(())
    }

    pub fn composed(&self) -> bool {
        self.composition.is_some()
    }

    pub fn finish(&self, opacity: f32) -> Result<()> {
        unsafe {
            self.EndDraw(None, None)?;
            if let Some(c) = &self.composition {
                c.chain.Present(0, DXGI_PRESENT(0)).ok()?;
                if c.opacity.get() != opacity {
                    c.effect.SetOpacity2(opacity)?;
                    c.device.Commit()?;
                    c.opacity.set(opacity);
                }
            }
        }
        Ok(())
    }

    // Brushes belong to just this render target. Bound both caches even during
    // palette transitions. Repositioning a brush does not change recorded draws.
    pub fn linear(
        &self,
        props: &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
        stops: &[D2D1_GRADIENT_STOP; 2],
    ) -> Result<ID2D1LinearGradientBrush> {
        let key = [stops[0].color, stops[1].color];
        let cached = self
            .linear
            .borrow()
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, b)| b.clone());
        unsafe {
            if let Some(brush) = cached {
                brush.SetStartPoint(props.startPoint);
                brush.SetEndPoint(props.endPoint);
                return Ok(brush);
            }
            let colors =
                self.CreateGradientStopCollection(stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let brush = self.CreateLinearGradientBrush(props, None, &colors)?;
            let mut cache = self.linear.borrow_mut();
            if cache.len() >= 32 {
                cache.remove(0);
            }
            cache.push((key, brush.clone()));
            Ok(brush)
        }
    }

    pub fn radial(
        &self,
        props: &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
        stops: &[D2D1_GRADIENT_STOP; 3],
    ) -> Result<ID2D1RadialGradientBrush> {
        let key = stops[0].color;
        let cached = self
            .radial
            .borrow()
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, b)| b.clone());
        unsafe {
            if let Some(brush) = cached {
                brush.SetCenter(props.center);
                brush.SetRadiusX(props.radiusX);
                brush.SetRadiusY(props.radiusY);
                return Ok(brush);
            }
            let colors =
                self.CreateGradientStopCollection(stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let brush = self.CreateRadialGradientBrush(props, None, &colors)?;
            let mut cache = self.radial.borrow_mut();
            if cache.len() >= 8 {
                cache.remove(0);
            }
            cache.push((key, brush.clone()));
            Ok(brush)
        }
    }
}

// One guard owns the mask and one successful scope. The layer stack is
// unwound before the ABI's manually managed interface reference is released.
pub struct Layer<'a> {
    rt: &'a Surface,
    params: D2D1_LAYER_PARAMETERS,
    layer: Option<ID2D1Layer>,
}
impl<'a> Layer<'a> {
    pub fn push(
        rt: &'a Surface,
        bounds: D2D_RECT_F,
        opacity: f32,
        mask: Option<ID2D1Geometry>,
    ) -> Option<Self> {
        if bounds.right <= bounds.left || bounds.bottom <= bounds.top {
            return None;
        }
        let reusable = rt.layers.borrow_mut().pop();
        let layer = reusable.or_else(|| unsafe { rt.CreateLayer(None) }.ok())?;
        let params = D2D1_LAYER_PARAMETERS {
            contentBounds: bounds,
            geometricMask: ManuallyDrop::new(mask),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: opacity.clamp(0.0, 1.0),
            opacityBrush: ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS_NONE,
        };
        unsafe {
            rt.PushLayer(&params, &layer);
        }
        Some(Self {
            rt,
            params,
            layer: Some(layer),
        })
    }
}
impl Drop for Layer<'_> {
    fn drop(&mut self) {
        unsafe {
            self.rt.PopLayer();
            ManuallyDrop::drop(&mut self.params.geometricMask);
            ManuallyDrop::drop(&mut self.params.opacityBrush);
        }
        if let Some(layer) = self.layer.take() {
            self.rt.layers.borrow_mut().push(layer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WS_EX_NOACTIVATE, WS_POPUP,
    };
    use windows_core::w;

    // Windows CI exercises real ID2D1Layer lifetimes without an interactive
    // desktop or a visible window. EndDraw reports mismatched clip/layer calls.
    #[test]
    fn nested_masks_unwind_on_early_return_and_reuse_layers() -> Result<()> {
        struct Window(HWND);
        impl Drop for Window {
            fn drop(&mut self) {
                unsafe {
                    let _ = DestroyWindow(self.0);
                }
            }
        }
        fn draw(rt: &Surface, f: &ID2D1Factory) -> Result<()> {
            let r = D2D_RECT_F {
                left: 0.,
                top: 0.,
                right: 32.,
                bottom: 32.,
            };
            let _outer = Layer::push(rt, r, 0.5, None).unwrap();
            let shape = unsafe {
                f.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT {
                    rect: r,
                    radiusX: 4.,
                    radiusY: 4.,
                })?
            };
            let _inner = Layer::push(rt, r, 1., Some(shape.into())).unwrap();
            if rt.layers.borrow().is_empty() {
                return Ok(());
            }
            panic!("nested layers must be distinct");
        }
        unsafe {
            let window = Window(CreateWindowExW(
                WS_EX_NOACTIVATE,
                w!("STATIC"),
                None,
                WS_POPUP,
                0,
                0,
                64,
                64,
                None,
                None,
                None,
                None,
            )?);
            let f: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let rt = Surface::new(
                &f,
                window.0,
                D2D_SIZE_U {
                    width: 64,
                    height: 64,
                },
                false,
            )?;
            for dpi in [96., 120., 144., 192.] {
                let size = D2D_SIZE_U {
                    width: dpi as u32,
                    height: 80,
                };
                rt.resize(size)?;
                assert_eq!(rt.GetPixelSize(), size);
                rt.SetDpi(dpi, dpi);
                rt.BeginDraw();
                draw(&rt, &f)?;
                rt.finish(1.)?;
                assert_eq!(rt.layers.borrow().len(), 2);
            }
        }
        Ok(())
    }
}
