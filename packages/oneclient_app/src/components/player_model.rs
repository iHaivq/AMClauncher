use std::cell::RefCell;
use std::rc::Rc;

use bytes::Bytes;
use freya::engine::prelude::{SkData, SkImage, SkRect};
use freya::prelude::*;
use plusrenderer::build::Buffers;
use plusrenderer::{Arms, Camera, Scene, bundle};
use skia_safe::vertices::VertexMode;
use skia_safe::{
    BlendMode, Canvas, FilterMode, ImageInfo, Matrix, MipmapMode, Paint, Point, SamplingOptions,
    Surface, TileMode, Vertices, surfaces,
};

use crate::hooks::use_player_cosmetics;

const PLAYER: usize = 0;
const CAPE: usize = 1;
const CAM_DIST: f32 = 52.;
/// How far the scroll wheel may pull the camera out or push it in
const WHEEL_ZOOM_RANGE: (f32, f32) = (0.7, 3.0);
const WHEEL_ZOOM_SPEED: f32 = 0.002;
const MODEL_CENTER_Y: f32 = 16.;
const DRAG_SENSITIVITY: f32 = 0.01;
const PITCH_LIMIT: f32 = 1.3;

#[derive(PartialEq, Clone)]
pub struct PlayerModel {
    uuid: String,
    width: Size,
    height: Size,
    yaw: f32,
    pitch: f32,
    skin: Option<(Bytes, bool)>,
    cape: Option<Bytes>,
    zoom: f32,
    focus_y: f32,
    draggable: bool,
    hide_profile_cape: bool,
}

impl PlayerModel {
    pub fn new(uuid: impl Into<String>) -> Self {
        Self {
            uuid: uuid.into(),
            width: Size::fill(),
            height: Size::fill(),
            yaw: 0.5,
            pitch: -0.1,
            skin: None,
            cape: None,
            zoom: 1.0,
            focus_y: 0.0,
            draggable: true,
            hide_profile_cape: false,
        }
    }

    pub fn hide_profile_cape(mut self, hide: bool) -> Self {
        self.hide_profile_cape = hide;
        self
    }

    pub fn skin(mut self, skin: Option<(Bytes, bool)>) -> Self {
        self.skin = skin;
        self
    }

    pub fn zoom(mut self, zoom: f32) -> Self {
        self.zoom = zoom;
        self
    }

    pub fn draggable(mut self, draggable: bool) -> Self {
        self.draggable = draggable;
        self
    }

    pub fn focus_y(mut self, focus_y: f32) -> Self {
        self.focus_y = focus_y;
        self
    }

    pub fn cape(mut self, cape: Option<Bytes>) -> Self {
        self.cape = cape;
        self
    }

    pub fn width(mut self, width: Size) -> Self {
        self.width = width;
        self
    }

    pub fn height(mut self, height: Size) -> Self {
        self.height = height;
        self
    }

    pub fn yaw(mut self, yaw: f32) -> Self {
        self.yaw = yaw;
        self
    }

    #[allow(dead_code)]
    pub fn pitch(mut self, pitch: f32) -> Self {
        self.pitch = pitch;
        self
    }
}

#[derive(PartialEq)]
struct Look {
    skin: Bytes,
    slim: bool,
    cape: Option<Bytes>,
}

const IDLE_ANIMATION_JSON: &str = r#"{
  "animations": {
    "animation.amc.idle": {
      "loop": true,
      "animation_length": 3.2,
      "bones": {
        "head": {
          "rotation": {
            "0.0": [0.0, 0.0, 0.0],
            "1.6": [-2.5, 4.5, 0.0],
            "3.2": [0.0, 0.0, 0.0]
          }
        },
        "rightArm": {
          "rotation": {
            "0.0": [2.2, 0.0, 3.2],
            "1.6": [-3.8, 0.0, 5.5],
            "3.2": [2.2, 0.0, 3.2]
          }
        },
        "leftArm": {
          "rotation": {
            "0.0": [-2.2, 0.0, -3.2],
            "1.6": [3.8, 0.0, -5.5],
            "3.2": [-2.2, 0.0, -3.2]
          }
        },
        "rightLeg": {
          "rotation": {
            "0.0": [-1.2, 0.0, 0.4],
            "1.6": [1.2, 0.0, 0.4],
            "3.2": [-1.2, 0.0, 0.4]
          }
        },
        "leftLeg": {
          "rotation": {
            "0.0": [1.2, 0.0, -0.4],
            "1.6": [-1.2, 0.0, -0.4],
            "3.2": [1.2, 0.0, -0.4]
          }
        }
      }
    }
  }
}"#;

#[derive(PartialEq, Clone, Copy)]
struct Frame {
    yaw: f32,
    pitch: f32,
    distance: f32,
    target_y: f32,
    size: (f32, f32),
    scale: f32,
    seconds: f32,
}

#[derive(Default)]
struct Player {
    look: Option<Look>,
    scene: Scene,
    textures: Vec<Option<SkImage>>,
    surface: Option<Surface>,
    frame: Option<(Frame, SkImage)>,
}

impl Player {
    // Freya repaints every visible model each frame, so draw from the last frame's image while nothing changed.
    fn paint(&mut self, canvas: &Canvas, frame: Frame) {
        let (w, h) = frame.size;
        let pixels = (
            (w * frame.scale).ceil() as i32,
            (h * frame.scale).ceil() as i32,
        );
        if self.frame.as_ref().map(|(last, _)| last) != Some(&frame) {
            self.frame = None;
            if self.surface.as_ref().map(|s| (s.width(), s.height())) != Some(pixels) {
                let info = ImageInfo::new_n32_premul(pixels, None);
                self.surface = canvas
                    .new_surface(&info, None)
                    .or_else(|| surfaces::raster(&info, None, None));
            }
            // Fit the full height, or twice the width when the box is narrow.
            let fit = h.min(w * 2.);
            let camera = Camera::orbit(
                -frame.yaw.to_degrees(),
                frame.pitch.to_degrees(),
                frame.distance,
                [0., frame.target_y, 0.],
            );
            self.scene.pose(frame.seconds);
            let Some(surface) = self.surface.as_mut() else {
                return;
            };

            let buffers = self.scene.build(&camera, [w, fit]);

            let offscreen = surface.canvas();
            offscreen.clear(skia_safe::Color::TRANSPARENT);
            offscreen.save();
            offscreen.scale((frame.scale, frame.scale));
            offscreen.translate((0., (h - fit) / 2.));
            draw(offscreen, buffers, &self.textures);
            offscreen.restore();
            self.frame = Some((frame, surface.image_snapshot()));
        }

        if let Some((_, image)) = &self.frame {
            canvas.draw_image_rect(image, None, SkRect::from_wh(w, h), &Paint::default());
        }
    }

    fn load(&mut self, look: Look) {
        let mut scene = Scene::default();
        let mut textures = vec![decode(&look.skin), None];

        scene.load_player(PLAYER, if look.slim { Arms::Slim } else { Arms::Wide });
        if let Err(err) = scene.load_animation(PLAYER, IDLE_ANIMATION_JSON) {
            tracing::warn!("failed to load idle player animation: {err}");
        } else {
            scene.play(PLAYER, 0.0);
        }

        if let Some(cape) = look.cape.as_ref().and_then(decode) {
            let [w, h] = [cape.width() as u32, cape.height() as u32];
            if w >= 2 && h >= 1 && h >= w / 2 {
                let (frames, frame_seconds) = bundle::cape_sheet([w, w / 2], [w, h], "cape.sheet");
                scene.load_cape(CAPE, frames, frame_seconds);
                textures[CAPE] = Some(cape);
            }
        }

        self.scene = scene;
        self.textures = textures;
        self.frame = None;
        self.look = Some(look);
    }
}

impl Component for PlayerModel {
    fn render(&self) -> impl IntoElement {
        let (profile_skin, profile_slim, profile_cape) = use_player_cosmetics(self.uuid.clone());
        let (skin, slim) = self.skin.clone().unwrap_or((profile_skin, profile_slim));
        let cape = self.cape.clone().or_else(|| {
            if self.hide_profile_cape {
                None
            } else {
                profile_cape
            }
        });

        let player = use_hook(|| Rc::new(RefCell::new(Player::default())));
        let look = Look {
            skin,
            slim,
            cape,
        };
        {
            let mut player = player.borrow_mut();
            if player.look.as_ref() != Some(&look) {
                player.load(look);
            }
        }

        let mut yaw = use_state({
            let v = self.yaw;
            move || v
        });

        let mut pitch = use_state({
            let v = self.pitch;
            move || v
        });

        let mut drag = use_state(|| None::<(f32, f32, f32, f32)>);
        let mut wheel_zoom = use_state(|| 1f32);

        let view = (self.uuid.clone(), self.yaw.to_bits(), self.pitch.to_bits());
        let target_yaw = self.yaw;
        let target_pitch = self.pitch;
        use_side_effect_with_deps(&view, move |_| {
            yaw.set(target_yaw);
            pitch.set(target_pitch);
            drag.set(None);
            wheel_zoom.set(1.);
        });

        let draggable = self.draggable;
        let mut anim_seconds = use_state(|| if draggable { 0.0_f32 } else { 0.35_f32 });
        let alive = use_hook(|| std::rc::Rc::new(std::cell::Cell::new(true)));
        {
            let alive = alive.clone();
            use_drop(move || alive.set(false));
        }
        use_hook(move || {
            if !draggable {
                return;
            }
            spawn(async move {
                let start = std::time::Instant::now();
                let mut interval =
                    tokio::time::interval(std::time::Duration::from_millis(33));
                interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                loop {
                    interval.tick().await;
                    if !alive.get() {
                        break;
                    }
                    anim_seconds.set(start.elapsed().as_secs_f32());
                }
            });
        });

        let draggable = self.draggable;
        let distance = CAM_DIST / (self.zoom * *wheel_zoom.read());
        let target_y = MODEL_CENTER_Y + self.focus_y;
        let (cur_yaw, cur_pitch, cur_seconds) = (yaw(), pitch(), anim_seconds());
        let draw_player = player.clone();

        let render_cb = RenderCallback::new(move |ctx: &mut FillRenderContext| {
            let RenderTarget::Background { canvas, .. } = &ctx.target else {
                return;
            };
            let (w, h) = (ctx.size.width, ctx.size.height);
            if w <= 0.0 || h <= 0.0 {
                return;
            }

            draw_player.borrow_mut().paint(
                canvas,
                Frame {
                    yaw: cur_yaw,
                    pitch: cur_pitch,
                    distance,
                    target_y,
                    size: (w, h),
                    scale: canvas.local_to_device_as_3x3().scale_x(),
                    seconds: cur_seconds,
                },
            );
        });

        rect()
            .width(self.width.clone())
            .height(self.height.clone())
            .cursor(if draggable {
                CursorIcon::Grab
            } else {
                CursorIcon::Pointer
            })
            .background(render_cb)
            .on_pointer_down(move |e: Event<PointerEventData>| {
                if !draggable {
                    return;
                }
                let loc = e.global_location();
                drag.set(Some((loc.x as f32, loc.y as f32, yaw(), pitch())));
            })
            .on_global_pointer_move(move |e: Event<PointerEventData>| {
                let Some((sx, sy, yaw0, pitch0)) = *drag.read() else {
                    return;
                };
                let loc = e.global_location();
                if loc.to_tuple() == (-1.0, -1.0) {
                    return;
                }

                let dx = loc.x as f32 - sx;
                let dy = loc.y as f32 - sy;

                yaw.set(yaw0 - dx * DRAG_SENSITIVITY);
                pitch.set((pitch0 + dy * DRAG_SENSITIVITY).clamp(-PITCH_LIMIT, PITCH_LIMIT));

                Platform::get().current_window().request_redraw();
            })
            .on_wheel(move |e: Event<WheelEventData>| {
                if !draggable {
                    return;
                }
                e.stop_propagation();
                let factor = (e.delta_y as f32 * WHEEL_ZOOM_SPEED).exp();
                let (min, max) = WHEEL_ZOOM_RANGE;
                let next = (*wheel_zoom.peek() * factor).clamp(min, max);
                if next != *wheel_zoom.peek() {
                    wheel_zoom.set(next);
                }
            })
            // Global so a release outside the widget still ends the drag
            .on_global_pointer_up(move |_: Event<PointerEventData>| {
                if drag.peek().is_some() {
                    drag.set(None);
                }
            })
    }
}

fn decode(bytes: &Bytes) -> Option<SkImage> {
    let image = SkImage::from_encoded(unsafe { SkData::new_bytes(bytes) })?;
    Some(image.make_raster_image(None, None).unwrap_or(image))
}

fn texture_shader(image: &SkImage) -> Option<skia_safe::Shader> {
    let matrix = Matrix::scale((
        1.0 / image.width().max(1) as f32,
        1.0 / image.height().max(1) as f32,
    ));
    let sampling = SamplingOptions::new(FilterMode::Nearest, MipmapMode::None);
    image.to_shader((TileMode::Clamp, TileMode::Clamp), sampling, &matrix)
}

// plusrenderer-skia's `draw`, on the Skia build Freya links (the crate pins a newer one).
fn draw(canvas: &Canvas, buffers: &Buffers, textures: &[Option<SkImage>]) {
    let points = |v: &[f32]| {
        v.as_chunks::<2>()
            .0
            .iter()
            .map(|&[x, y]| Point::new(x, y))
            .collect::<Vec<_>>()
    };
    let positions = points(&buffers.positions);
    let uvs = points(&buffers.uvs);
    let colors: Vec<skia_safe::Color> = buffers
        .colors
        .iter()
        .map(|&c| skia_safe::Color::new(c))
        .collect();

    for run in &buffers.runs {
        let Some(Some(image)) = textures.get(run.texture as usize) else {
            continue;
        };

        let Some(shader) = texture_shader(image) else {
            continue;
        };

        let indices = &buffers.indices[run.start as usize..(run.start + run.count) as usize];
        let (Some(&first), Some(&last)) = (indices.iter().min(), indices.iter().max()) else {
            continue;
        };
        let range = first as usize..=last as usize;
        let local: Vec<u16> = indices.iter().map(|&i| i - first).collect();
        let vertices = Vertices::new_copy(
            VertexMode::Triangles,
            &positions[range.clone()],
            &uvs[range.clone()],
            &colors[range],
            Some(&local),
        );

        let mut paint = Paint::default();
        paint.set_shader(shader);
        canvas.draw_vertices(&vertices, BlendMode::Modulate, &paint);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank_png(width: u32, height: u32) -> Bytes {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(width, height, image::Rgba([255, 255, 255, 255]))
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        Bytes::from(out.into_inner())
    }

    #[test]
    fn loads_skin_and_optional_cape_into_scene() {
        let mut player = Player::default();
        player.load(Look {
            skin: blank_png(64, 64),
            slim: true,
            cape: Some(blank_png(64, 32)),
        });

        assert!(player.textures.get(PLAYER).and_then(|t| t.as_ref()).is_some());
        assert!(player.textures.get(CAPE).and_then(|t| t.as_ref()).is_some());
    }

    #[test]
    fn idle_animation_loads_and_poses_across_frames() {
        let mut player = Player::default();
        player.load(Look {
            skin: blank_png(64, 64),
            slim: false,
            cape: None,
        });
        player.scene.pose(0.0);
        player.scene.pose(1.6);
        assert!(player.scene.is_animating());
    }
}
