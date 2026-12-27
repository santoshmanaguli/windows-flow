//! A window bent like cloth, by the graphics card.
//!
//! One picture of the window is taken in graphics memory, and drawn as a mesh of fine rows
//! at every refresh of the screen. This runs on a thread of its own, so that nothing else,
//! neither our work nor Explorer thinking about its taskbar, can make the movement stop.
//!
//! The picture: the compositor shows the window in a window of ours beside the screen (as
//! for `stage`, which works for minimised windows too), and Windows.Graphics.Capture hands
//! us that window of ours as a texture. It stays in the graphics card and is gone after the
//! movement. Where any of this is not possible, `genie` shrinks the window in one piece.

use flow_core::genie::{opacity, outline, Area};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::Relaxed},
        mpsc::{channel, Receiver, Sender},
        Arc,
    },
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Graphics::{
        Capture::*,
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
    },
    Win32::{
        Foundation::*,
        Graphics::{
            Direct3D::{Fxc::D3DCompile, *},
            Direct3D11::*,
            DirectComposition::*,
            Dwm::*,
            Dxgi::{Common::*, *},
        },
        System::{
            Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
            LibraryLoader::GetModuleHandleW,
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
            Threading::*,
            WinRT::{Direct3D11::*, Graphics::Capture::IGraphicsCaptureItemInterop, *},
        },
        UI::{
            Shell::{ITaskbarList, TaskbarList},
            WindowsAndMessaging::*,
        },
    },
};

/// Rows of the mesh. Costs the graphics card nothing.
const ROWS: usize = 160;
/// Longer than this nobody waits for a picture.
const PATIENCE: Duration = Duration::from_millis(220);
/// The camera is put away after so many milliseconds without use. While nothing moves in
/// front of it, it costs nothing but its memory.
const REST: u32 = 600_000;

pub const GETTING_READY: u8 = 0;
pub const MOVING: u8 = 1;
/// The window has arrived. The last picture stays until `let_go`.
pub const ARRIVED: u8 = 2;
pub const FAILED: u8 = 3;
pub const OVER: u8 = 4;

/// What the two threads know of a movement.
#[derive(Default)]
pub struct Shared {
    pub state: AtomicU8,
    /// Bits of the time, 0 the window as it stands, 1 inside the icon.
    t: AtomicU32,
    /// Towards the icon, or out of it.
    pub inward: AtomicBool,
    pub let_go: AtomicBool,
    pub frames: AtomicU32,
    pub late: AtomicU32,
    /// Microseconds.
    pub start: AtomicU32,
    pub longest: AtomicU32,
}

impl Shared {
    pub fn t(&self) -> f32 {
        f32::from_bits(self.t.load(Relaxed))
    }
}

struct Order {
    window: isize,
    /// Both on the screen.
    place: Area,
    icon: Area,
    /// Round corners of the window, in pixels.
    round: f32,
    /// Seconds in and out.
    time: (f32, f32),
    /// The window of ours below which this is shown.
    below: isize,
    shared: Arc<Shared>,
}

/// The way to the thread.
pub struct Mesh {
    /// Without an order: only get ready.
    to: Sender<Option<Order>>,
    thread: u32,
    /// Only one window at a time; others go in one piece.
    last: Option<Arc<Shared>>,
    broken: Arc<AtomicBool>,
    /// Everything is set up. The first time can take seconds on a computer that has just
    /// started.
    warm: Arc<AtomicBool>,
}

impl Mesh {
    pub fn start() -> Option<Self> {
        let (to, from) = channel();
        let (tell, told) = channel();
        let broken = Arc::new(AtomicBool::new(false));
        let warm = Arc::new(AtomicBool::new(false));
        let (known, heated) = (broken.clone(), warm.clone());
        std::thread::spawn(move || {
            unsafe {
                let _ = tell.send(GetCurrentThreadId());
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
                // It needs a queue before anyone can wake it.
                let mut m = MSG::default();
                let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);
                let _ = RoInitialize(RO_INIT_MULTITHREADED);
            }
            work(from, &known, &heated);
        });
        let thread = told.recv().ok()?;
        let mesh = Self { to, thread, last: None, broken, warm };
        mesh.warm();
        Some(mesh)
    }

    fn send(&self, order: Option<Order>) -> Option<()> {
        self.to.send(order).ok()?;
        unsafe { PostThreadMessageW(self.thread, WM_APP, WPARAM(0), LPARAM(0)) }.ok()
    }

    /// Set everything up, so that no window has to wait for it.
    fn warm(&self) {
        self.send(None);
    }

    /// Can it take a window now?
    pub fn free(&self) -> bool {
        let done = |s: &Arc<Shared>| matches!(s.state.load(Relaxed), FAILED | OVER);
        self.warm.load(Relaxed) && !self.broken.load(Relaxed) && self.last.as_ref().is_none_or(done)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        window: HWND,
        place: RECT,
        icon: RECT,
        inward: bool,
        round: f32,
        time: (f32, f32),
        below: HWND,
    ) -> Option<Arc<Shared>> {
        let area = |r: RECT| [r.left as f32, r.top as f32, r.right as f32, r.bottom as f32];
        let shared = Arc::new(Shared::default());
        shared.inward.store(inward, Relaxed);
        shared.t.store(if inward { 0.0f32 } else { 1.0 }.to_bits(), Relaxed);
        let order = Order {
            window: window.0 as isize,
            place: area(place),
            icon: area(icon),
            round,
            time,
            below: below.0 as isize,
            shared: shared.clone(),
        };
        self.send(Some(order))?;
        self.last = Some(shared.clone());
        Some(shared)
    }
}

fn pump() {
    unsafe {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&m);
        }
    }
}

fn work(from: Receiver<Option<Order>>, broken: &AtomicBool, warm: &AtomicBool) {
    let mut card: Option<Card> = None;
    let mut failures = 0;
    loop {
        // Windows of ours live here, so messages have to be answered while we wait.
        unsafe {
            MsgWaitForMultipleObjectsEx(None, REST, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        }
        pump();
        let mut worked = false;
        while let Ok(order) = from.try_recv() {
            worked = true;
            let went = (|| -> Result<()> {
                if card.as_ref().is_none_or(|c| c.screen != screen()) {
                    card = None;
                    card = Some(Card::new()?);
                }
                let card = card.as_mut().ok_or_else(Error::empty)?;
                match &order {
                    Some(order) => card.play(order),
                    None => card.ready(),
                }
            })();
            if let Err(e) = &went {
                crate::store::write("mesh.txt", &format!("{e}\n"));
                // The driver was changed, or this computer cannot do it.
                card = None;
                failures += 1;
                broken.store(failures >= 3, Relaxed);
                if let Some(o) = order {
                    o.shared.state.store(FAILED, Relaxed);
                }
            } else {
                failures = 0;
                warm.store(true, Relaxed);
                if let Some(o) = order {
                    o.shared.state.store(OVER, Relaxed);
                }
            }
        }
        if !worked {
            if let Some(c) = card.as_mut().filter(|c| c.used.elapsed().as_millis() as u32 >= REST - 500) {
                c.camera = None;
            }
        }
    }
}

/// Size of the main screen.
fn screen() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

/// Of no interest to the taskbar, the switchers and the keyboard.
fn unseen(h: HWND) {
    unsafe {
        let style = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let more = (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE).0 as isize;
        SetWindowLongPtrW(h, GWL_EXSTYLE, style | more);
    }
}

/// Windows that hold nothing themselves and never take a click.
fn window(x: i32, size: (i32, i32)) -> Result<HWND> {
    unsafe {
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(plain),
            hInstance: inst,
            lpszClassName: w!("WindowsFlowPicture"),
            ..Default::default()
        };
        // Says no the second time.
        RegisterClassW(&class);
        let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT;
        let (name, title) = (class.lpszClassName, w!(""));
        let h =
            CreateWindowExW(ex, name, title, WS_POPUP, x, 0, size.0, size.1, None, None, Some(inst), None)?;
        SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA)?;
        Ok(h)
    }
}

unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    DefWindowProcW(h, m, w, l)
}

struct Own(HWND);

impl Drop for Own {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

/// Takes pictures of a window beside the screen, in which the compositor shows another.
struct Camera {
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    host: Own,
}

impl Drop for Camera {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

impl Camera {
    fn new(device: &IDirect3DDevice, size: (i32, i32)) -> Result<Self> {
        unsafe {
            let host = Own(window(-size.0 - 3000, size)?);
            let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            SetWindowPos(host.0, Some(HWND_BOTTOM), 0, 0, 0, 0, how)?;
            let make = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
            // The compositor hears of a new window at its next picture.
            let mut item: Result<GraphicsCaptureItem> = make.CreateForWindow(host.0);
            for _ in 0..6 {
                if item.is_ok() {
                    break;
                }
                pump();
                let _ = DwmFlush();
                item = make.CreateForWindow(host.0);
            }
            let item = item?;
            let format = DirectXPixelFormat::B8G8R8A8UIntNormalized;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(device, format, 2, item.Size()?)?;
            let session = pool.CreateCaptureSession(&item)?;
            let _ = session.SetIsCursorCaptureEnabled(false);
            let _ = session.SetIsBorderRequired(false);
            session.StartCapture()?;
            // Windows 11 24H2 takes no pictures of windows marked as `unseen` does it, neither
            // before nor later. So this one only has no title, which keeps it out of every
            // switcher, and is taken off the taskbar.
            let bar: Result<ITaskbarList> = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER);
            let _ = bar.and_then(|b| b.HrInit().and_then(|_| b.DeleteTab(host.0)));
            Ok(Self { session, pool, host })
        }
    }

    /// The window `h` as it looks, copied into `to`. Returns its size.
    fn take(
        &self,
        h: HWND,
        card: &ID3D11DeviceContext,
        to: &ID3D11Texture2D,
        most: (i32, i32),
    ) -> Result<SIZE> {
        struct Thumb(isize);
        impl Drop for Thumb {
            fn drop(&mut self) {
                unsafe {
                    let _ = DwmUnregisterThumbnail(self.0);
                }
            }
        }
        unsafe {
            while self.pool.TryGetNextFrame().is_ok() {}
            let thumb = Thumb(DwmRegisterThumbnail(self.host.0, h)?);
            let size = DwmQueryThumbnailSourceSize(thumb.0)?;
            if size.cx < 8 || size.cy < 8 || size.cx > most.0 || size.cy > most.1 {
                return Err(E_INVALIDARG.into());
            }
            let look = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
                rcDestination: RECT { left: 0, top: 0, right: size.cx, bottom: size.cy },
                opacity: 255,
                fVisible: true.into(),
                ..Default::default()
            };
            let asked = ticks();
            DwmUpdateThumbnailProperties(thumb.0, &look)?;
            let begin = Instant::now();
            while begin.elapsed() < PATIENCE {
                pump();
                if let Ok(frame) = self.pool.TryGetNextFrame() {
                    // One from before we asked shows an empty window.
                    if frame.SystemRelativeTime()?.Duration > asked {
                        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
                        let picture: ID3D11Texture2D = access.GetInterface()?;
                        let part = D3D11_BOX {
                            left: 0,
                            top: 0,
                            front: 0,
                            right: size.cx as u32,
                            bottom: size.cy as u32,
                            back: 1,
                        };
                        card.CopySubresourceRegion(to, 0, 0, 0, 0, &picture, 0, Some(&part));
                        return Ok(size);
                    }
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        Err(E_FAIL.into())
    }
}

/// Now, in the units of a captured frame.
fn ticks() -> i64 {
    let (mut now, mut per) = (0, 0);
    unsafe {
        let _ = QueryPerformanceCounter(&mut now);
        let _ = QueryPerformanceFrequency(&mut per);
    }
    (now as i128 * 10_000_000 / per.max(1) as i128) as i64
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Point {
    at: [f32; 2],
    /// Pixel of the picture.
    from: [f32; 2],
}

/// Numbers for the shaders, in groups of four.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Numbers {
    screen: [f32; 2],
    picture: [f32; 2],
    texture: [f32; 2],
    round: f32,
    strength: f32,
}

const SHADER: &str = r#"
cbuffer Numbers : register(b0) { float2 screen, picture, texture_size; float round, strength; };
Texture2D window : register(t0);
SamplerState smooth : register(s0);
struct Bent { float4 at : SV_Position; float2 from : FROM; };

Bent bend(float2 at : AT, float2 from : FROM) {
    Bent b;
    b.at = float4(at.x / screen.x * 2 - 1, 1 - at.y / screen.y * 2, 0, 1);
    b.from = from;
    return b;
}

float4 paint(Bent b) : SV_Target {
    // Distance to the round-cornered edge, in pixels of the picture and then of the screen.
    float2 q = abs(b.from - picture / 2) - picture / 2 + round;
    float far = length(max(q, 0)) + min(max(q.x, q.y), 0) - round;
    float edge = saturate(0.5 - far / max(fwidth(far), 0.0001));
    float2 inside = clamp(b.from, 0.5, picture - 0.5);
    float3 c = window.Sample(smooth, inside / texture_size).rgb;
    float a = edge * strength;
    return float4(c * a, a);
}
"#;

fn compile(name: PCSTR, model: PCSTR) -> Result<Vec<u8>> {
    unsafe {
        let mut code = None;
        let p = SHADER.as_ptr().cast();
        let mut said = None;
        let r = D3DCompile(p, SHADER.len(), None, None, None, name, model, 0, 0, &mut code, Some(&mut said));
        if let (Err(e), Some(said)) = (&r, &said) {
            let text = std::slice::from_raw_parts(said.GetBufferPointer().cast::<u8>(), said.GetBufferSize());
            return Err(Error::new(e.code(), String::from_utf8_lossy(text)));
        }
        r?;
        let code = code.ok_or_else(Error::empty)?;
        Ok(std::slice::from_raw_parts(code.GetBufferPointer().cast::<u8>(), code.GetBufferSize()).to_vec())
    }
}

/// Everything in the graphics card, for one size of the screen.
struct Card {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    winrt: IDirect3DDevice,
    camera: Option<Camera>,
    picture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    chain: IDXGISwapChain1,
    points: ID3D11Buffer,
    numbers: ID3D11Buffer,
    // Alive as long as the window shows anything.
    _tree: (IDCompositionDevice, IDCompositionTarget, IDCompositionVisual),
    stage: Own,
    screen: (i32, i32),
    used: Instant,
}

/// Say which part did not work.
fn step<T>(name: &str, r: Result<T>) -> Result<T> {
    r.map_err(|e| Error::new(e.code(), format!("{name}: {e}")))
}

fn made<T>(t: Option<T>) -> Result<T> {
    t.ok_or_else(Error::empty)
}

impl Card {
    fn new() -> Result<Self> {
        let size = screen();
        let (w, h) = (size.0 as u32, size.1 as u32);
        unsafe {
            let (mut device, mut context) = (None, None);
            // The test computers have no graphics card, and draw by hand.
            let how = if std::env::var_os("FLOW_WARP").is_some() {
                D3D_DRIVER_TYPE_WARP
            } else {
                D3D_DRIVER_TYPE_HARDWARE
            };
            let first = D3D11CreateDevice(
                None,
                how,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            );
            step("device", first)?;
            let (device, context) = (step("device", made(device))?, made(context)?);
            let dxgi: IDXGIDevice1 = device.cast()?;
            dxgi.SetMaximumFrameLatency(1)?;
            let winrt: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dxgi)?.cast()?;

            // A picture with its smaller copies, for the way into a small icon.
            let desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 0,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_SHADER_RESOURCE | D3D11_BIND_RENDER_TARGET).0 as u32,
                MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
                ..Default::default()
            };
            let mut picture = None;
            device.CreateTexture2D(&desc, None, Some(&mut picture))?;
            let picture = made(picture)?;
            let mut view = None;
            device.CreateShaderResourceView(&picture, None, Some(&mut view))?;

            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w,
                Height: h,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let chain = step("swap chain", factory.CreateSwapChainForComposition(&device, &desc, None))?;
            let stage = Own(window(0, size)?);
            unseen(stage.0);
            let tree: IDCompositionDevice = step("composition", DCompositionCreateDevice(&dxgi))?;
            let target = tree.CreateTargetForHwnd(stage.0, true)?;
            let visual = tree.CreateVisual()?;
            visual.SetContent(&chain)?;
            target.SetRoot(&visual)?;
            tree.Commit()?;

            let buffer = |bytes: usize, bind: D3D11_BIND_FLAG| -> Result<ID3D11Buffer> {
                let desc = D3D11_BUFFER_DESC {
                    ByteWidth: bytes as u32,
                    Usage: D3D11_USAGE_DYNAMIC,
                    BindFlags: bind.0 as u32,
                    CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                    ..Default::default()
                };
                let mut b = None;
                device.CreateBuffer(&desc, None, Some(&mut b))?;
                made(b)
            };
            let points = buffer(size_of::<Point>() * 2 * (ROWS + 1), D3D11_BIND_VERTEX_BUFFER)?;
            let numbers = buffer(size_of::<Numbers>(), D3D11_BIND_CONSTANT_BUFFER)?;

            let (bend, paint) = (
                step("bend", compile(s!("bend"), s!("vs_4_0")))?,
                step("paint", compile(s!("paint"), s!("ps_4_0")))?,
            );
            let (mut vs, mut ps, mut layout) = (None, None, None);
            device.CreateVertexShader(&bend, None, Some(&mut vs))?;
            device.CreatePixelShader(&paint, None, Some(&mut ps))?;
            let part = |name, offset| D3D11_INPUT_ELEMENT_DESC {
                SemanticName: name,
                Format: DXGI_FORMAT_R32G32_FLOAT,
                AlignedByteOffset: offset,
                InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                ..Default::default()
            };
            device.CreateInputLayout(&[part(s!("AT"), 0), part(s!("FROM"), 8)], &bend, Some(&mut layout))?;
            let desc = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_ANISOTROPIC,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                MaxAnisotropy: 4,
                ComparisonFunc: D3D11_COMPARISON_NEVER,
                MaxLOD: D3D11_FLOAT32_MAX,
                ..Default::default()
            };
            let mut sampler = None;
            device.CreateSamplerState(&desc, Some(&mut sampler))?;
            let mut cull = None;
            let desc = D3D11_RASTERIZER_DESC {
                FillMode: D3D11_FILL_SOLID,
                CullMode: D3D11_CULL_NONE,
                DepthClipEnable: true.into(),
                ..Default::default()
            };
            device.CreateRasterizerState(&desc, Some(&mut cull))?;

            // There is only this one way of drawing, so it is set up once.
            let (stride, zero) = (size_of::<Point>() as u32, 0);
            context.IASetVertexBuffers(0, 1, Some(&Some(points.clone())), Some(&stride), Some(&zero));
            context.IASetInputLayout(&made(layout)?);
            context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            context.VSSetShader(&made(vs)?, None);
            context.PSSetShader(&made(ps)?, None);
            context.VSSetConstantBuffers(0, Some(&[Some(numbers.clone())]));
            context.PSSetConstantBuffers(0, Some(&[Some(numbers.clone())]));
            context.PSSetSamplers(0, Some(&[sampler]));
            context.RSSetState(&made(cull)?);
            context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                Width: w as f32,
                Height: h as f32,
                MaxDepth: 1.0,
                ..Default::default()
            }]));
            Ok(Self {
                device,
                context,
                winrt,
                camera: None,
                picture,
                view: made(view)?,
                chain,
                points,
                numbers,
                _tree: (tree, target, visual),
                stage,
                screen: size,
                used: Instant::now(),
            })
        }
    }

    fn fill<T: Copy>(&self, buffer: &ID3D11Buffer, with: &[T]) -> Result<()> {
        unsafe {
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut m))?;
            std::ptr::copy_nonoverlapping(with.as_ptr(), m.pData.cast(), with.len());
            self.context.Unmap(buffer, 0);
        }
        Ok(())
    }

    /// Draw the window at time `t` and wait for the screen. Without a time, draw nothing.
    fn draw(&self, order: &Order, size: SIZE, t: Option<f32>) -> Result<()> {
        unsafe {
            let back: ID3D11Texture2D = self.chain.GetBuffer(0)?;
            let mut target = None;
            self.device.CreateRenderTargetView(&back, None, Some(&mut target))?;
            let target = made(target)?;
            self.context.ClearRenderTargetView(&target, &[0.0; 4]);
            if let Some(t) = t {
                let (w, h) = (size.cx as f32, size.cy as f32);
                self.fill(
                    &self.numbers,
                    &[Numbers {
                        screen: [self.screen.0 as f32, self.screen.1 as f32],
                        picture: [w, h],
                        texture: [self.screen.0 as f32, self.screen.1 as f32],
                        round: order.round,
                        strength: opacity(t),
                    }],
                )?;
                let lines = outline(order.place, order.icon, t, ROWS);
                let mut points = Vec::with_capacity(2 * lines.len());
                for (i, [y, left, right]) in lines.iter().copied().enumerate() {
                    let v = i as f32 / ROWS as f32 * h;
                    // Two pixels of room outside, where the edge fades.
                    let more = 2.0 * w / (right - left).max(1.0);
                    let (y, v) = match i {
                        0 => (y - 2.0, v - 2.0),
                        ROWS => (y + 2.0, v + 2.0),
                        _ => (y, v),
                    };
                    points.push(Point { at: [left - 2.0, y], from: [-more, v] });
                    points.push(Point { at: [right + 2.0, y], from: [w + more, v] });
                }
                self.fill(&self.points, &points)?;
                self.context.PSSetShaderResources(0, Some(&[Some(self.view.clone())]));
                self.context.OMSetRenderTargets(Some(&[Some(target)]), None);
                self.context.Draw(points.len() as u32, 0);
            }
            self.chain.Present(1, DXGI_PRESENT(0)).ok()
        }
    }

    fn ready(&mut self) -> Result<()> {
        self.used = Instant::now();
        if self.camera.is_none() {
            self.camera = Some(step("camera", Camera::new(&self.winrt, self.screen))?);
        }
        Ok(())
    }

    fn play(&mut self, order: &Order) -> Result<()> {
        let begin = Instant::now();
        let shared = &order.shared;
        self.ready()?;
        let camera = self.camera.as_ref().ok_or_else(Error::empty)?;
        let h = HWND(order.window as *mut _);
        let size = step("picture", camera.take(h, &self.context, &self.picture, self.screen))?;
        unsafe {
            self.context.GenerateMips(&self.view);
        }
        if shared.let_go.load(Relaxed) {
            return Ok(());
        }
        let mut t = shared.t();
        self.draw(order, size, Some(t))?;
        unsafe {
            let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            SetWindowPos(self.stage.0, Some(HWND(order.below as *mut _)), 0, 0, 0, 0, how)?;
            let _ = DwmFlush();
        }
        shared.start.store(begin.elapsed().as_micros() as u32, Relaxed);
        shared.state.store(MOVING, Relaxed);

        let period = period();
        let mut last = Instant::now();
        let mut held = None;
        let went = loop {
            pump();
            let passed = last.elapsed().as_secs_f32();
            last = Instant::now();
            let steps = (passed / period).round().max(1.0);
            // After a pause go on from where it was, not in one leap.
            let dt = (steps * period).min(3.0 * period);
            let inward = shared.inward.load(Relaxed);
            t = if inward { t + dt / order.time.0 } else { t - dt / order.time.1 }.clamp(0.0, 1.0);
            shared.t.store(t.to_bits(), Relaxed);
            if held.is_none() {
                let n = shared.frames.fetch_add(1, Relaxed);
                shared.late.fetch_add((steps > 1.0 && n > 0) as u32, Relaxed);
                if n > 0 {
                    shared.longest.fetch_max((passed * 1e6) as u32, Relaxed);
                }
            }
            if let Err(e) = self.draw(order, size, Some(t)) {
                break Err(e);
            }
            if inward && t >= 1.0 {
                break Ok(());
            }
            if !inward && t <= 0.0 {
                shared.state.store(ARRIVED, Relaxed);
                // The real window needs a moment to appear below us.
                let since: Instant = *held.get_or_insert_with(Instant::now);
                if shared.let_go.load(Relaxed) || since.elapsed() > Duration::from_millis(900) {
                    break Ok(());
                }
            } else if shared.let_go.load(Relaxed) {
                break Ok(());
            }
        };
        unsafe {
            let _ = ShowWindow(self.stage.0, SW_HIDE);
        }
        // Nothing of the old picture may flash up next time.
        went.and_then(|_| self.draw(order, size, None))
    }
}

fn period() -> f32 {
    crate::app::refresh_period().unwrap_or(1.0 / 60.0)
}
