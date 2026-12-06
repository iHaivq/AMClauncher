use bytes::Bytes;
use freya::elements::image::{ImageHandle, image};
use freya::engine::prelude::{Paint, SkData, SkImage, SkRect, raster_n32_premul};
use freya::prelude::*;
use skia_safe::canvas::SrcRectConstraint;

use crate::hooks::use_player_skin;
use crate::theme::rounded;

const AVATAR_SIZE: f32 = 32.;
const FACE: f32 = 8.;
const HEAD_FACE: (f32, f32) = (8., 8.);
const HEAD_OVERLAY: (f32, f32) = (40., 8.);

#[derive(PartialEq, Clone)]
pub struct Avatar {
    uuid: String,
    size: f32,
    radius: Option<f32>,
    layout: LayoutData,
}

impl Avatar {
    pub fn new(uuid: impl Into<String>) -> Self {
        Self {
            uuid: uuid.into(),
            size: AVATAR_SIZE,
            radius: None,
            layout: LayoutData::default(),
        }
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = Some(radius);
        self
    }
}

impl LayoutExt for Avatar {
    fn layout_mut(&mut self) -> &mut LayoutData {
        &mut self.layout
    }
}

impl ContainerSizeExt for Avatar {}

impl Component for Avatar {
    fn render(&self) -> impl IntoElement {
        let (skin_bytes, _is_slim) = use_player_skin(self.uuid.clone());

        let scale_factor = *Platform::get().current_window().scale_factor.read() as f32;
        let texel = texel_px(self.size, scale_factor);
        let face = face_size(texel, scale_factor);

        let mut cache = use_state(|| None::<(Bytes, u32, ImageHandle)>);
        let head = resolve_cached_head(&mut cache, skin_bytes, texel, compose_head);

        let radius = rounded(self.radius.unwrap_or(self.size / 4.));
        let mut nudge = use_state(|| (0f32, 0f32));
        let inset = (self.size - face) / 2.;
        let (dx, dy) = *nudge.read();

        rect()
            .width(Size::px(self.size))
            .height(Size::px(self.size))
            .corner_radius(radius)
            .on_sized(move |e: Event<SizedEventData>| {
                let snap = |at: f32| {
                    let physical = (at + inset) * scale_or_one(scale_factor);
                    (physical.round() - physical) / scale_or_one(scale_factor)
                };
                nudge.set_if_modified((snap(e.area.min_x()), snap(e.area.min_y())));
            })
            .maybe_child(head.map(|holder| {
                image(holder)
                    .position(Position::new_absolute().left(inset + dx).top(inset + dy))
                    .width(Size::px(face))
                    .height(Size::px(face))
                    .aspect_ratio(AspectRatio::None)
                    .sampling_mode(SamplingMode::Nearest)
                    .corner_radius(radius)
            }))
    }
}

fn resolve_cached_head(
    cache: &mut State<Option<(Bytes, u32, ImageHandle)>>,
    skin_bytes: Bytes,
    texel: u32,
    compose: impl FnOnce(&Bytes, u32) -> Option<ImageHandle>,
) -> Option<ImageHandle> {
    if let Some((cached_bytes, scale, holder)) = cache.peek().as_ref()
        && *cached_bytes == skin_bytes
        && *scale == texel
    {
        return Some(holder.clone());
    }

    let holder = compose(&skin_bytes, texel);
    if let Some(holder) = &holder {
        cache.set(Some((skin_bytes, texel, holder.clone())));
    }
    holder
}

fn scale_or_one(scale_factor: f32) -> f32 {
    if scale_factor > 0. { scale_factor } else { 1. }
}

fn texel_px(size: f32, scale_factor: f32) -> u32 {
    (size * scale_or_one(scale_factor) / FACE).floor().max(1.) as u32
}

fn face_size(texel: u32, scale_factor: f32) -> f32 {
    texel as f32 * FACE / scale_or_one(scale_factor)
}

fn compose_head(skin_bytes: &Bytes, texel: u32) -> Option<ImageHandle> {
    let data = unsafe { SkData::new_bytes(skin_bytes) };
    let skin = SkImage::from_encoded(data)?;
    let skin = skin.make_raster_image(None, None).unwrap_or(skin);

    let img_w = skin.width().max(1) as f32;
    let img_h = skin.height().max(1) as f32;
    let uv_scale = (img_w / 64.0).max(1.0);
    let face_side = FACE * uv_scale;

    let side = (FACE as u32 * texel) as i32;
    let dst = SkRect::from_wh(side as f32, side as f32);
    let mut surface = raster_n32_premul((side, side))?;
    {
        let canvas = surface.canvas();
        let paint = Paint::default();
        let face_src = SkRect::from_xywh(
            HEAD_FACE.0 * uv_scale,
            HEAD_FACE.1 * uv_scale,
            face_side,
            face_side,
        );
        canvas.draw_image_rect(&skin, Some((&face_src, SrcRectConstraint::Fast)), dst, &paint);

        let overlay_x = HEAD_OVERLAY.0 * uv_scale;
        let overlay_y = HEAD_OVERLAY.1 * uv_scale;
        if img_w >= overlay_x + face_side && img_h >= overlay_y + face_side {
            let overlay_src = SkRect::from_xywh(overlay_x, overlay_y, face_side, face_side);
            canvas.draw_image_rect(
                &skin,
                Some((&overlay_src, SrcRectConstraint::Fast)),
                dst,
                &paint,
            );
        }
    }

    let head = surface.image_snapshot();
    Some(ImageHandle::new(head, skin_bytes.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_skin(width: u32, height: u32) -> Bytes {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(width, height, image::Rgba([229, 181, 47, 255]))
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        Bytes::from(out.into_inner())
    }

    #[test]
    fn faces_snap_down_to_whole_texels() {
        assert_eq!(texel_px(28., 1.), 3);
        assert_eq!(face_size(3, 1.), 24.);
        assert_eq!(texel_px(32., 1.), 4);
        assert_eq!(texel_px(16., 1.), 2);
    }

    #[test]
    fn snapping_follows_the_display_scale() {
        assert_eq!(texel_px(28., 1.25), 4);
        assert_eq!(face_size(4, 1.25), 25.6);
        assert_eq!(texel_px(32., 1.5), 6);
    }

    #[test]
    fn compose_head_handles_classic_and_hd_skins() {
        assert!(compose_head(&test_skin(64, 32), 4).is_some());
        assert!(compose_head(&test_skin(64, 64), 4).is_some());
        assert!(compose_head(&test_skin(256, 256), 4).is_some());
        assert!(compose_head(&Bytes::new(), 4).is_none());
    }

    #[test]
    fn cached_head_ignores_new_byte_allocations_and_does_not_loop() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use freya_testing::prelude::*;

        static RENDERS: AtomicUsize = AtomicUsize::new(0);
        static COMPOSES: AtomicUsize = AtomicUsize::new(0);
        RENDERS.store(0, Ordering::SeqCst);
        COMPOSES.store(0, Ordering::SeqCst);

        fn solid_skin(rgba: [u8; 4]) -> Vec<u8> {
            let mut out = std::io::Cursor::new(Vec::new());
            image::RgbaImage::from_pixel(64, 64, image::Rgba(rgba))
                .write_to(&mut out, image::ImageFormat::Png)
                .unwrap();
            out.into_inner()
        }

        fn app() -> Element {
            let mut tick = use_state(|| 0usize);
            let t = *tick.read();
            RENDERS.fetch_add(1, Ordering::SeqCst);

            // Fresh allocation every render (different pointer address).
            let bytes = Bytes::from(if t < 3 {
                solid_skin([229, 181, 47, 255])
            } else {
                solid_skin([64, 128, 255, 255])
            });

            let mut cache = use_state(|| None::<(Bytes, u32, ImageHandle)>);
            let head = resolve_cached_head(&mut cache, bytes, 4, |b, texel| {
                COMPOSES.fetch_add(1, Ordering::SeqCst);
                compose_head(b, texel)
            });

            rect()
                .width(Size::px(100.))
                .height(Size::px(100.))
                .on_press(move |_| {
                    let next = *tick.peek() + 1;
                    tick.set(next);
                })
                .maybe_child(
                    head.map(|holder| image(holder).width(Size::px(32.)).height(Size::px(32.))),
                )
                .into_element()
        }

        let _rt = tokio::runtime::Runtime::new().unwrap();
        let _guard = _rt.enter();

        let mut test = launch_test(app);
        for _ in 0..4 {
            test.sync_and_update();
        }
        assert_eq!(RENDERS.load(Ordering::SeqCst), 1);
        assert_eq!(COMPOSES.load(Ordering::SeqCst), 1);

        // Force parent re-renders with identical bytes at new heap addresses.
        test.click_cursor((50., 50.));
        for _ in 0..4 {
            test.sync_and_update();
        }
        test.click_cursor((50., 50.));
        for _ in 0..4 {
            test.sync_and_update();
        }
        assert_eq!(RENDERS.load(Ordering::SeqCst), 3);
        assert_eq!(COMPOSES.load(Ordering::SeqCst), 1);

        // Changing skin bytes recomposes exactly once.
        test.click_cursor((50., 50.));
        for _ in 0..4 {
            test.sync_and_update();
        }
        assert_eq!(RENDERS.load(Ordering::SeqCst), 4);
        assert_eq!(COMPOSES.load(Ordering::SeqCst), 2);
    }
}
