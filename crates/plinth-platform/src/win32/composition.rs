//! Spaces shown through `Windows.UI.Composition` (ROADMAP D12).
//!
//! A space window made with `WS_EX_NOREDIRECTIONBITMAP` has no bitmap of its
//! own; DWM shows its visual tree instead: a root visual clipped to the
//! space's corners, a backdrop sprite filled with the host backdrop brush
//! (the blur, for Acrylic and Blur), and a content sprite showing the
//! drawing surface the painter draws into. The blur is then a brush
//! Plinth owns, so it follows an animation's opacity and masks,
//! which the accent policy (`dwm`) cannot: while a frame leaves the window
//! see-through, the backdrop is shown through `alpha_mask` with a second
//! surface, the blur's mask, which the painter draws with the same frame
//! (`blur_shows` decides which). It renders on a window that is never
//! activated, as spaces never are (seen on build 26300).
//!
//! The choice is made once, at startup (`start`). Windows 10, "Transparency
//! effects" off, desktop-hosted or click-through spaces, and a failure to
//! start keep the accent policy, as does the desktop layer always.
//! https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/using-the-visual-layer-with-win32

use std::cell::RefCell;

use windows::Foundation::{Size, TypedEventHandler};
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::System::DispatcherQueueController;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionBackdropBrush, CompositionDrawingSurface, CompositionEffectBrush,
    CompositionEffectFactory, CompositionGraphicsDevice, CompositionRoundedRectangleGeometry,
    CompositionStretch, CompositionSurfaceBrush, Compositor, ContainerVisual, SpriteVisual,
};
use windows::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, ID2D1Device, ID2D1DeviceContext,
};
use windows::Win32::System::WinRT::Composition::{
    ICompositionDrawingSurfaceInterop, ICompositionGraphicsDeviceInterop,
    ICompositorDesktopInterop, ICompositorInterop,
};
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows::core::{HSTRING, Interface};
use windows_numerics::{Matrix3x2, Vector2, Vector3};

use plinth_core::theme::Backdrop;

use crate::error::PlatformError;
use crate::render::transition::VisualTransform;
use crate::render::{Painter, SpaceStyle, d2d};
use crate::win32::alpha_mask;
use crate::win32::runtime;
use crate::win32::system::transparency_enabled;
// The host backdrop brush needs Windows 11.
use crate::win32::system::{WINDOWS_11, windows_build};

/// What the UI thread's spaces are composed with, while composition runs.
struct Composition {
    // Fields drop in order: the devices and the compositor go before the
    // dispatcher queue that runs them.
    graphics: CompositionGraphicsDevice,
    /// Makes each space's masked blur (`alpha_mask`).
    masked_blur: CompositionEffectFactory,
    compositor: Compositor,
    _queue: DispatcherQueueController,
}

thread_local! {
    // Process state: this thread's compositor and its devices. A compositor is
    // per thread and needed from every space window, which gets no state
    // pointer. `start` sets it and `release` drops it.
    static COMPOSITION: RefCell<Option<Composition>> = const { RefCell::new(None) };
}

/// Starts composition for this thread's spaces unless something rules it
/// out, and logs which way spaces get their blur. Call once, on the UI
/// thread, after COM is initialised and before any space window exists.
pub(crate) fn start(hosted: bool, click_through: bool) -> bool {
    let reason = ruled_out(
        hosted,
        click_through,
        windows_build(),
        transparency_enabled(),
    );
    if let Some(reason) = reason {
        tracing::info!(reason, "spaces use the accent blur");
        return false;
    }
    match Composition::new() {
        Ok(composition) => {
            COMPOSITION.with(|cell| *cell.borrow_mut() = Some(composition));
            tracing::info!("spaces use composition");
            true
        }
        Err(error) => {
            tracing::warn!(%error, "composition failed to start; spaces use the accent blur");
            false
        }
    }
}

/// Why spaces keep the accent blur, if anything says so. An unknown build
/// counts as Windows 10, and "Transparency effects" counts as on when it is
/// unset, as Windows has it.
fn ruled_out(
    hosted: bool,
    click_through: bool,
    build: Option<u32>,
    transparency: Option<bool>,
) -> Option<&'static str> {
    if hosted {
        Some("spaces are hosted in the desktop")
    } else if click_through {
        Some("spaces are click-through, so layered")
    } else if build.is_none_or(|build| build < WINDOWS_11) {
        Some("this Windows has no host backdrop brush")
    } else if transparency == Some(false) {
        Some("Windows' Transparency effects is off")
    } else {
        None
    }
}

/// Releases the compositor and its devices. Must run after every space
/// window is destroyed and before `OleUninitialize`, as the Direct2D
/// factories do.
pub(crate) fn release() {
    COMPOSITION.with(|cell| cell.borrow_mut().take());
}

impl Composition {
    fn new() -> Result<Self, PlatformError> {
        // A compositor needs a dispatcher queue on its thread, run by the
        // thread's message loop.
        // SAFETY: called on the UI thread with a fully initialised options
        // struct.
        let queue = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            })?
        };
        let compositor = Compositor::new()?;
        let device = d2d::create_device()?;
        let interop: ICompositorInterop = compositor.cast()?;
        // SAFETY: a live compositor and a Direct2D device from the shared
        // factory.
        let graphics = unsafe { interop.CreateGraphicsDevice(&device)? };
        // A lost device is replaced by the first painter to find it
        // (`render::d2d`), and every surface's content goes with it.
        graphics.RenderingDeviceReplaced(&TypedEventHandler::new(|_, _| {
            runtime::invalidate_spaces();
            Ok(())
        }))?;
        let masked_blur = compositor.CreateEffectFactory(&alpha_mask::effect()?)?;
        Ok(Self {
            graphics,
            masked_blur,
            compositor,
            _queue: queue,
        })
    }
}

/// A space window's visual tree.
pub(crate) struct SpaceVisuals {
    root: ContainerVisual,
    corners: CompositionRoundedRectangleGeometry,
    backdrop: SpriteVisual,
    /// The backdrop's brush at rest: the blur, whole.
    blur: CompositionBackdropBrush,
    /// The backdrop's brush while a frame masks it: the blur through
    /// `blur_mask`'s alpha.
    masked_blur: CompositionEffectBrush,
    /// A frame masks the blur (`mask_blur`).
    masked: bool,
    /// The style asks for the blur (Acrylic, Blur).
    blurred: bool,
    /// The blur is not stepped aside (`show_material`).
    material_shown: bool,
    /// What the backdrop shows now, from the three above (`blur_shows`).
    shows: BlurShows,
    /// Last opacity applied to `root` so steady frames skip redundant COM calls.
    opacity: f32,
    surface: CompositionDrawingSurface,
    /// Where the painter draws how much of the blur shows.
    blur_mask: CompositionDrawingSurface,
    graphics: CompositionGraphicsDevice,
    // Kept alive for as long as the window shows the tree.
    _target: DesktopWindowTarget,
}

impl SpaceVisuals {
    /// Builds `window`'s tree, styled for `style` and sized to its client
    /// area.
    ///
    /// # Safety
    /// `window` is a live top-level window of this thread made with
    /// `WS_EX_NOREDIRECTIONBITMAP`.
    pub(crate) unsafe fn create(window: HWND, style: SpaceStyle) -> Result<Self, PlatformError> {
        let (compositor, graphics, masked_blur) = COMPOSITION
            .with(|cell| {
                cell.borrow().as_ref().map(|composition| {
                    (
                        composition.compositor.clone(),
                        composition.graphics.clone(),
                        composition.masked_blur.CreateBrush(),
                    )
                })
            })
            .ok_or(PlatformError::NotRunning)?;
        let interop: ICompositorDesktopInterop = compositor.cast()?;
        // SAFETY: the caller's contract. Not topmost: the tree is the
        // window's only content.
        let target = unsafe { interop.CreateDesktopWindowTarget(window, false)? };

        let root = compositor.CreateContainerVisual()?;
        let corners = compositor.CreateRoundedRectangleGeometry()?;
        root.SetClip(&compositor.CreateGeometricClipWithGeometry(&corners)?)?;
        target.SetRoot(&root)?;

        let whole = Vector2::new(1.0, 1.0);
        let blur = compositor.CreateHostBackdropBrush()?;
        let backdrop = compositor.CreateSpriteVisual()?;
        backdrop.SetRelativeSizeAdjustment(whole)?;
        backdrop.SetBrush(&blur)?;

        // Both surfaces are resized with the window by its painter.
        let surface = drawing_surface(&graphics)?;
        let blur_mask = drawing_surface(&graphics)?;
        let masked_blur = masked_blur?;
        // The effect gets a backdrop brush of its own, so the plain one is
        // never two brushes' source at once.
        masked_blur.SetSourceParameter(
            &HSTRING::from(alpha_mask::SOURCE),
            &compositor.CreateHostBackdropBrush()?,
        )?;
        masked_blur.SetSourceParameter(
            &HSTRING::from(alpha_mask::MASK),
            &surface_brush(&compositor, &blur_mask)?,
        )?;

        let content = compositor.CreateSpriteVisual()?;
        content.SetRelativeSizeAdjustment(whole)?;
        content.SetBrush(&surface_brush(&compositor, &surface)?)?;

        let children = root.Children()?;
        children.InsertAtBottom(&backdrop)?;
        children.InsertAtTop(&content)?;

        let mut visuals = Self {
            root,
            corners,
            backdrop,
            blur,
            masked_blur,
            masked: false,
            blurred: false,
            material_shown: true,
            // A new sprite is visible, and its brush is the whole blur.
            shows: BlurShows::Whole,
            opacity: 1.0,
            surface,
            blur_mask,
            graphics,
            _target: target,
        };
        visuals.set_style(style)?;
        visuals.fit(window)?;
        Ok(visuals)
    }

    /// A painter that draws into this tree's content.
    pub(crate) fn painter(&self) -> Result<Painter, PlatformError> {
        Painter::on_surface(&self.surface, &self.blur_mask, &self.graphics)
    }

    /// Shows the blur for Acrylic and Blur, and rounds the corners as the
    /// window's frame does (`space_window::Frame`).
    pub(crate) fn set_style(&mut self, style: SpaceStyle) -> Result<(), PlatformError> {
        self.blurred = matches!(style.backdrop, Backdrop::Acrylic | Backdrop::Blur);
        self.sync_backdrop()?;
        let radius = if style.chrome {
            style.corner_radius.max(0) as f32
        } else {
            0.0
        };
        self.corners.SetCornerRadius(Vector2::new(radius, radius))?;
        Ok(())
    }

    /// Steps the blur aside, or brings it back (`space_window::show_backing`).
    pub(crate) fn show_material(&mut self, shown: bool) -> Result<(), PlatformError> {
        self.material_shown = shown;
        self.sync_backdrop()
    }

    /// Shows the blur through the mask the painter last drew, or whole.
    /// Call after painting a frame, so a new mask is drawn before it shows.
    pub(crate) fn mask_blur(&mut self, masked: bool) -> Result<(), PlatformError> {
        self.masked = masked;
        self.sync_backdrop()
    }

    /// Makes the backdrop show what `blur_shows` says, changing only what
    /// differs.
    fn sync_backdrop(&mut self) -> Result<(), PlatformError> {
        let shows = blur_shows(self.blurred, self.material_shown, self.masked);
        if shows == self.shows {
            return Ok(());
        }
        match shows {
            BlurShows::Nothing => self.backdrop.SetIsVisible(false)?,
            BlurShows::Whole => {
                self.backdrop.SetBrush(&self.blur)?;
                self.backdrop.SetIsVisible(true)?;
            }
            BlurShows::Masked => {
                self.backdrop.SetBrush(&self.masked_blur)?;
                self.backdrop.SetIsVisible(true)?;
            }
        }
        self.shows = shows;
        Ok(())
    }

    /// Sizes the tree to `window`'s client area.
    pub(crate) fn fit(&self, window: HWND) -> Result<(), PlatformError> {
        let mut client = RECT::default();
        // SAFETY: `window` is the live window this tree belongs to.
        unsafe { GetClientRect(window, &mut client)? };
        let size = Vector2::new(
            (client.right - client.left) as f32,
            (client.bottom - client.top) as f32,
        );
        self.root.SetSize(size)?;
        self.corners.SetSize(size)?;
        Ok(())
    }

    /// Sets the root visual's whole-space opacity (`0.0..=1.0`), skipping the
    /// COM call when unchanged.
    pub(crate) fn set_opacity(&mut self, opacity: f32) -> Result<(), PlatformError> {
        let clamped = opacity.clamp(0.0, 1.0);
        if (self.opacity - clamped).abs() < 1e-4 {
            return Ok(());
        }
        self.root.SetOpacity(clamped)?;
        self.opacity = clamped;
        Ok(())
    }

    /// Sets a center-anchored rotation and uniform scale on the root visual,
    /// resetting back to identity when `transform` is `None`.
    pub(crate) fn set_transform(
        &self,
        window: HWND,
        transform: Option<VisualTransform>,
    ) -> Result<(), PlatformError> {
        let mut client = RECT::default();
        // SAFETY: `window` is the live window this tree belongs to.
        unsafe { GetClientRect(window, &mut client)? };
        let cx = (client.right - client.left) as f32 * 0.5;
        let cy = (client.bottom - client.top) as f32 * 0.5;
        self.root.SetCenterPoint(Vector3::new(cx, cy, 0.0))?;
        match transform {
            Some(t) => {
                self.root.SetRotationAngle(t.rotation)?;
                self.root.SetScale(Vector3::new(t.scale, t.scale, 1.0))?;
            }
            None => {
                self.root.SetRotationAngle(0.0)?;
                self.root.SetScale(Vector3::new(1.0, 1.0, 1.0))?;
            }
        }
        Ok(())
    }
}

/// A click-through composition overlay window's visual tree: one root
/// `SpriteVisual` backed by a `CompositionDrawingSurface` on the UI thread's
/// `Compositor` (ROADMAP D12, GPU flames).
pub(crate) struct OverlayVisuals {
    surface: ICompositionDrawingSurfaceInterop,
    graphics: ICompositionGraphicsDeviceInterop,
    drawing: Option<ID2D1DeviceContext>,
    size: (u32, u32),
    _sprite: SpriteVisual,
    _surface: CompositionDrawingSurface,
    _target: DesktopWindowTarget,
}

impl OverlayVisuals {
    /// Attaches a composition visual tree to `window` at `size` physical pixels.
    ///
    /// # Safety
    /// `window` is a live popup window on this thread created with
    /// `WS_EX_NOREDIRECTIONBITMAP`.
    pub(crate) unsafe fn create(window: HWND, size: (u32, u32)) -> Result<Self, PlatformError> {
        let size = (size.0.max(1), size.1.max(1));
        let (compositor, graphics) = COMPOSITION
            .with(|cell| {
                cell.borrow()
                    .as_ref()
                    .map(|c| (c.compositor.clone(), c.graphics.clone()))
            })
            .ok_or(PlatformError::NotRunning)?;
        let interop: ICompositorDesktopInterop = compositor.cast()?;
        // SAFETY: caller's contract — live `WS_EX_NOREDIRECTIONBITMAP` window.
        let target = unsafe { interop.CreateDesktopWindowTarget(window, false)? };
        let surface = drawing_surface(&graphics)?;
        let surface_interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
        // SAFETY: resizing a freshly created surface outside any draw.
        unsafe {
            surface_interop.Resize(SIZE {
                cx: size.0 as i32,
                cy: size.1 as i32,
            })?;
        }
        let sprite = compositor.CreateSpriteVisual()?;
        sprite.SetSize(Vector2::new(size.0 as f32, size.1 as f32))?;
        sprite.SetBrush(&surface_brush(&compositor, &surface)?)?;
        target.SetRoot(&sprite)?;
        let graphics_interop: ICompositionGraphicsDeviceInterop = graphics.cast()?;
        Ok(Self {
            surface: surface_interop,
            graphics: graphics_interop,
            drawing: None,
            size,
            _sprite: sprite,
            _surface: surface,
            _target: target,
        })
    }

    /// Returns the shared Direct2D device backing this composition surface.
    pub(crate) fn device(&self) -> Result<ID2D1Device, PlatformError> {
        // SAFETY: live composition graphics device.
        Ok(unsafe { self.graphics.GetRenderingDevice()? }.cast()?)
    }

    /// Begins a draw on the overlay's surface, clipping to its sub-rect in the
    /// composition atlas and returning `(context, origin)`.
    pub(crate) fn begin_draw(&mut self) -> windows::core::Result<(ID2D1DeviceContext, Vector2)> {
        let mut offset = POINT::default();
        // SAFETY: `offset` is a valid out-pointer; `end_draw` closes the draw.
        let context: ID2D1DeviceContext = unsafe { self.surface.BeginDraw(None, &mut offset)? };
        let origin = Vector2::new(offset.x as f32, offset.y as f32);
        // SAFETY: active draw on `context`; clip keeps `Clear` inside our atlas slot.
        unsafe {
            context.SetDpi(96.0, 96.0);
            context.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            context.SetTransform(&Matrix3x2::identity());
            context.PushAxisAlignedClip(
                &windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F {
                    left: origin.X,
                    top: origin.Y,
                    right: origin.X + self.size.0 as f32,
                    bottom: origin.Y + self.size.1 as f32,
                },
                D2D1_ANTIALIAS_MODE_ALIASED,
            );
        }
        self.drawing = Some(context.clone());
        Ok((context, origin))
    }

    /// Flushes and closes the active surface draw.
    pub(crate) fn end_draw(&mut self) -> windows::core::Result<()> {
        // SAFETY: closes the draw `begin_draw` opened.
        unsafe {
            let flushed = match self.drawing.take() {
                Some(context) => {
                    context.SetTransform(&Matrix3x2::identity());
                    context.PopAxisAlignedClip();
                    context.Flush(None, None)
                }
                None => Ok(()),
            };
            let ended = self.surface.EndDraw();
            flushed.and(ended)
        }
    }
}

/// What a space's backdrop sprite shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlurShows {
    Nothing,
    /// The blur, whole: at rest.
    Whole,
    /// The blur through the painter's mask: while a frame leaves the window
    /// see-through.
    Masked,
}

/// What the backdrop shows: nothing unless the style asks for the blur
/// (`blurred`) and it is not stepped aside (`material_shown`), and then the
/// blur through the mask while a frame `masked` it, or whole.
fn blur_shows(blurred: bool, material_shown: bool, masked: bool) -> BlurShows {
    match (blurred && material_shown, masked) {
        (false, _) => BlurShows::Nothing,
        (true, false) => BlurShows::Whole,
        (true, true) => BlurShows::Masked,
    }
}

/// A drawing surface to resize before drawing: 1 px until then.
fn drawing_surface(
    graphics: &CompositionGraphicsDevice,
) -> Result<CompositionDrawingSurface, PlatformError> {
    Ok(graphics.CreateDrawingSurface(
        Size {
            Width: 1.0,
            Height: 1.0,
        },
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        DirectXAlphaMode::Premultiplied,
    )?)
}

/// A brush showing `surface` at its own size from the top-left corner,
/// never stretched.
fn surface_brush(
    compositor: &Compositor,
    surface: &CompositionDrawingSurface,
) -> Result<CompositionSurfaceBrush, PlatformError> {
    let brush = compositor.CreateSurfaceBrushWithSurface(surface)?;
    brush.SetStretch(CompositionStretch::None)?;
    brush.SetHorizontalAlignmentRatio(0.0)?;
    brush.SetVerticalAlignmentRatio(0.0)?;
    Ok(brush)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ELEVEN: Option<u32> = Some(26300);

    #[test]
    fn windows_11_with_transparency_composes() {
        assert_eq!(ruled_out(false, false, ELEVEN, Some(true)), None);
        assert_eq!(ruled_out(false, false, ELEVEN, None), None, "unset is on");
    }

    #[test]
    fn everything_else_keeps_the_accent_blur() {
        assert!(ruled_out(true, false, ELEVEN, Some(true)).is_some());
        assert!(ruled_out(false, true, ELEVEN, Some(true)).is_some());
        assert!(ruled_out(false, false, Some(19045), Some(true)).is_some());
        assert!(ruled_out(false, false, None, Some(true)).is_some());
        assert!(ruled_out(false, false, ELEVEN, Some(false)).is_some());
    }

    #[test]
    fn the_blur_shows_only_where_the_style_asks_and_nothing_stepped_it_aside() {
        assert_eq!(blur_shows(true, true, false), BlurShows::Whole);
        assert_eq!(blur_shows(true, true, true), BlurShows::Masked);
        for masked in [false, true] {
            assert_eq!(
                blur_shows(false, true, masked),
                BlurShows::Nothing,
                "Clear, Solid"
            );
            assert_eq!(
                blur_shows(true, false, masked),
                BlurShows::Nothing,
                "stepped aside"
            );
        }
    }
}
