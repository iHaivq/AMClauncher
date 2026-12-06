use std::cell::RefCell;

use freya::engine::prelude::{
    CubicResampler, Paint, SamplingOptions, SkData, SkImage, SkRect,
};
use freya::prelude::*;

static AMC_ICON_BYTES: &[u8] = include_bytes!("../../icons/128x128.png");

thread_local! {
    static CACHED_BRAND_IMAGE: RefCell<Option<SkImage>> = const { RefCell::new(None) };
}

fn cached_brand_image() -> Option<SkImage> {
    CACHED_BRAND_IMAGE.with(|slot| {
        if let Some(img) = slot.borrow().as_ref() {
            return Some(img.clone());
        }
        let data = SkData::new_copy(AMC_ICON_BYTES);
        let decoded = SkImage::from_encoded(data)?;
        let raster = decoded.make_raster_image(None, None).unwrap_or(decoded);
        *slot.borrow_mut() = Some(raster.clone());
        Some(raster)
    })
}

#[derive(Clone, PartialEq)]
struct BrandMark {
    size: f32,
}

impl Component for BrandMark {
    fn render(&self) -> impl IntoElement {
        let size = self.size;
        let image = use_hook(cached_brand_image);

        let render_cb = RenderCallback::new(move |ctx: &mut FillRenderContext| {
            let RenderTarget::Background { canvas, .. } = &ctx.target else {
                return;
            };
            let Some(image) = &image else {
                return;
            };
            let (w, h) = (ctx.size.width, ctx.size.height);
            if w <= 0.0 || h <= 0.0 {
                return;
            }
            let dst = SkRect::new(0.0, 0.0, w, h);
            let mut paint = Paint::default();
            paint.set_anti_alias(true);
            let sampling = SamplingOptions::from(CubicResampler::mitchell());
            canvas.draw_image_rect_with_sampling_options(image, None, dst, sampling, &paint);
        });

        rect()
            .width(Size::px(size))
            .height(Size::px(size))
            .background(render_cb)
    }
}

/// Renders the embedded AMC Golden Trophy icon crisp and properly scaled to `size` logical pixels.
pub fn brand_mark(size: f32) -> Element {
    BrandMark { size }.into_element()
}
