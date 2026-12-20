#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Intent {
    #[default]
    Capture,
    Translation,
    Smart,
}
use crate::ai::Turn;
use image::{codecs::png::PngEncoder, ExtendedColorType, ImageEncoder, RgbaImage};
use serde::{Deserialize, Serialize};

const MAX_FRAME_PIXELS: u64 = 16_777_216;
const MAX_PREVIEW_BYTES: usize = 16 * 1024 * 1024;
const MIN_SELECTION_EDGE: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureError {
    Unavailable,
    DisplayChanged,
    InvalidSelection,
    SelectionTooSmall,
    TooLarge,
    StaleSession,
    PreviewFailed,
    Busy,
    WrongWindow,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
}

impl Display {
    pub fn from_monitor(monitor: &tauri::Monitor) -> Self {
        Self {
            x: monitor.position().x,
            y: monitor.position().y,
            width: monitor.size().width,
            height: monitor.size().height,
            scale: monitor.scale_factor(),
        }
    }

    pub fn contains(self, x: f64, y: f64) -> bool {
        let x = x - f64::from(self.x);
        let y = y - f64::from(self.y);
        (0.0..f64::from(self.width)).contains(&x) && (0.0..f64::from(self.height)).contains(&y)
    }

    fn validate(self) -> Result<(), CaptureError> {
        if self.width == 0 || self.height == 0 || !self.scale.is_finite() || self.scale <= 0.0 {
            return Err(CaptureError::DisplayChanged);
        }
        if u64::from(self.width) * u64::from(self.height) > MAX_FRAME_PIXELS {
            return Err(CaptureError::TooLarge);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Deserialize)]
pub struct Point {
    x: f64,
    y: f64,
}

#[derive(Deserialize)]
pub struct DragEndpoints {
    start: Point,
    end: Point,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Crop {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

fn normalize(display: Display, drag: DragEndpoints) -> Result<Crop, CaptureError> {
    display.validate()?;
    let axis = |start: f64, end: f64, limit: u32| {
        if [start, end]
            .into_iter()
            .any(|value| !value.is_finite() || value.abs() > 1_000_000.0)
        {
            return Err(CaptureError::InvalidSelection);
        }
        let limit = f64::from(limit);
        let low = (start.min(end) * display.scale).clamp(0.0, limit);
        let high = (start.max(end) * display.scale).clamp(0.0, limit);
        if low >= high {
            return Err(CaptureError::SelectionTooSmall);
        }
        let left = low.floor() as u32;
        let width = high.ceil() as u32 - left;
        if width < MIN_SELECTION_EDGE {
            return Err(CaptureError::SelectionTooSmall);
        }
        Ok((left, width))
    };
    let (x, width) = axis(drag.start.x, drag.end.x, display.width)?;
    let (y, height) = axis(drag.start.y, drag.end.y, display.height)?;
    Ok(Crop {
        x,
        y,
        width,
        height,
    })
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionContext {
    pub session_id: u32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewMeta {
    pub session_id: u32,
    pub width: u32,
    pub height: u32,
}

pub struct Preview {
    pub meta: PreviewMeta,
    pub png: Vec<u8>,
    pub conversation: Vec<Turn>,
    pub history_id: Option<i64>,
    pub restored: bool,
    pub screen_region: crate::desktop::Rect,
}

struct Selection {
    id: u32,
    pub display: Display,
    frame: RgbaImage,
}

pub struct CropJob {
    selection: Selection,
    crop: Crop,
}

impl CropJob {
    pub fn encode(self) -> Result<Preview, CaptureError> {
        let Self { selection, crop } = self;
        let clipped =
            image::imageops::crop_imm(&selection.frame, crop.x, crop.y, crop.width, crop.height)
                .to_image();
        drop(selection.frame);
        let mut png = Vec::new();
        PngEncoder::new(&mut png)
            .write_image(&clipped, crop.width, crop.height, ExtendedColorType::Rgba8)
            .map_err(|_| CaptureError::PreviewFailed)?;
        if png.len() > MAX_PREVIEW_BYTES {
            return Err(CaptureError::TooLarge);
        }
        Ok(Preview {
            meta: PreviewMeta {
                session_id: selection.id,
                width: crop.width,
                height: crop.height,
            },
            png,
            conversation: Vec::new(),
            history_id: None,
            restored: false,
            screen_region: crate::desktop::Rect {
                x: i64::from(selection.display.x) + i64::from(crop.x),
                y: i64::from(selection.display.y) + i64::from(crop.y),
                width: i64::from(crop.width),
                height: i64::from(crop.height),
            },
        })
    }
}

#[derive(Default)]
enum Stage {
    #[default]
    Idle,
    Preparing(u32),
    Selecting(Selection),
    Processing(u32),
    Review(Preview),
}

#[derive(Default)]
pub struct Sessions {
    last_id: u32,
    pub intent: Intent,
    pub source_display: Option<Display>,
    stage: Stage,
    pub error: Option<CaptureError>,
}

impl Sessions {
    pub fn revision(&self) -> u32 {
        self.last_id
    }

    pub fn restore(&mut self, saved: crate::history::Restored) -> Result<(), CaptureError> {
        let id = self.begin().ok_or(CaptureError::Busy)?;
        self.stage = Stage::Review(Preview {
            meta: PreviewMeta {
                session_id: id,
                width: saved.width,
                height: saved.height,
            },
            png: saved.png,
            conversation: saved.turns,
            history_id: Some(saved.id),
            restored: true,
            screen_region: crate::desktop::Rect {
                x: 0,
                y: 0,
                width: i64::from(saved.width),
                height: i64::from(saved.height),
            },
        });
        Ok(())
    }
    pub fn busy(&self) -> bool {
        !matches!(self.stage, Stage::Idle | Stage::Review(_))
    }

    pub fn begin(&mut self) -> Option<u32> {
        if self.busy() {
            return None;
        }
        self.last_id = self.last_id.wrapping_add(1);
        self.intent = Intent::Capture;
        self.source_display = None;
        self.stage = Stage::Preparing(self.last_id);
        self.error = None;
        Some(self.last_id)
    }

    pub fn start_selection(
        &mut self,
        id: u32,
        display: Display,
        frame: RgbaImage,
    ) -> Result<(), CaptureError> {
        if !matches!(self.stage, Stage::Preparing(current) if current == id) {
            return Err(CaptureError::StaleSession);
        }
        display.validate()?;
        if frame.dimensions() != (display.width, display.height) {
            return Err(CaptureError::DisplayChanged);
        }
        self.source_display = Some(display);
        self.stage = Stage::Selecting(Selection { id, display, frame });
        Ok(())
    }

    pub fn selection(&self) -> Option<(SelectionContext, Display)> {
        let Stage::Selecting(selection) = &self.stage else {
            return None;
        };
        let display = selection.display;
        Some((
            SelectionContext {
                session_id: selection.id,
                width: display.width,
                height: display.height,
                scale: display.scale,
            },
            display,
        ))
    }

    pub fn cancel(&mut self, id: u32) -> bool {
        if !matches!(&self.stage, Stage::Selecting(selection) if selection.id == id) {
            return false;
        }
        self.stage = Stage::Idle;
        true
    }

    pub fn process(&mut self, id: u32, endpoints: DragEndpoints) -> Result<CropJob, CaptureError> {
        let Stage::Selecting(selection) = &self.stage else {
            return Err(CaptureError::StaleSession);
        };
        if selection.id != id {
            return Err(CaptureError::StaleSession);
        }
        let crop = normalize(selection.display, endpoints)?;
        let Stage::Selecting(selection) = std::mem::replace(&mut self.stage, Stage::Processing(id))
        else {
            unreachable!()
        };
        Ok(CropJob { selection, crop })
    }

    pub fn finish(&mut self, id: u32, result: Result<Preview, CaptureError>) {
        if matches!(self.stage, Stage::Processing(current) if current == id) {
            match result {
                Ok(preview) => self.stage = Stage::Review(preview),
                Err(error) => self.fail(id, error),
            }
        }
    }

    pub fn fail(&mut self, id: u32, error: CaptureError) {
        if matches!(self.stage, Stage::Preparing(current) | Stage::Processing(current) if current == id)
            || matches!(&self.stage, Stage::Selecting(selection) if selection.id == id)
        {
            self.stage = Stage::Idle;
            self.error = Some(error);
        }
    }

    pub fn preview(&self) -> Option<&Preview> {
        match &self.stage {
            Stage::Review(preview) => Some(preview),
            _ => None,
        }
    }

    pub fn reviewed(&self, session_id: u32) -> Result<&Preview, CaptureError> {
        self.preview()
            .filter(|preview| preview.meta.session_id == session_id)
            .ok_or(CaptureError::StaleSession)
    }

    pub fn reviewed_mut(&mut self, session_id: u32) -> Option<&mut Preview> {
        match &mut self.stage {
            Stage::Review(preview) if preview.meta.session_id == session_id => Some(preview),
            _ => None,
        }
    }

    pub fn discard(&mut self, expected: Option<u32>) {
        if self
            .preview()
            .is_some_and(|preview| expected.is_none_or(|id| id == preview.meta.session_id))
        {
            self.stage = Stage::Idle;
            self.last_id = self.last_id.wrapping_add(1);
        }
        if expected.is_none() {
            self.error = None;
        }
    }
}

pub fn snapshot(display: Display) -> Result<RgbaImage, CaptureError> {
    display.validate()?;
    snapshot_platform(display)
}

#[cfg(windows)]
fn snapshot_platform(display: Display) -> Result<RgbaImage, CaptureError> {
    // Rust calls this after hiding the app windows. Flush on the capture worker.
    unsafe { windows::Win32::Graphics::Dwm::DwmFlush() }.map_err(|_| CaptureError::Unavailable)?;
    let monitor = xcap::Monitor::from_point(display.x, display.y)
        .map_err(|_| CaptureError::DisplayChanged)?;
    if monitor.x().ok() != Some(display.x)
        || monitor.y().ok() != Some(display.y)
        || monitor.width().ok() != Some(display.width)
        || monitor.height().ok() != Some(display.height)
    {
        return Err(CaptureError::DisplayChanged);
    }
    let frame = monitor
        .capture_image()
        .map_err(|_| CaptureError::Unavailable)?;
    if frame.dimensions() != (display.width, display.height) {
        return Err(CaptureError::DisplayChanged);
    }
    Ok(frame)
}

#[cfg(not(windows))]
fn snapshot_platform(_: Display) -> Result<RgbaImage, CaptureError> {
    Err(CaptureError::Unavailable)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DISPLAY: Display = Display {
        x: -100,
        y: -80,
        width: 100,
        height: 80,
        scale: 1.25,
    };

    fn drag(x1: f64, y1: f64, x2: f64, y2: f64) -> DragEndpoints {
        DragEndpoints {
            start: Point { x: x1, y: y1 },
            end: Point { x: x2, y: y2 },
        }
    }

    #[test]
    fn normalizes_all_drag_directions_with_fractional_scaling() {
        let expected = Crop {
            x: 2,
            y: 3,
            width: 12,
            height: 15,
        };
        for endpoints in [
            drag(2.0, 3.0, 11.0, 14.0),
            drag(11.0, 14.0, 2.0, 3.0),
            drag(2.0, 14.0, 11.0, 3.0),
            drag(11.0, 3.0, 2.0, 14.0),
        ] {
            assert_eq!(normalize(DISPLAY, endpoints), Ok(expected));
        }
        assert!(DISPLAY.contains(-100.0, -80.0));
        assert!(DISPLAY.contains(-0.5, -0.5));
        assert!(!DISPLAY.contains(0.0, -0.5));
        assert!(!DISPLAY.contains(-100.5, -80.0));
    }

    #[test]
    fn clips_to_actual_frame_and_rejects_bad_endpoints() {
        assert_eq!(
            normalize(DISPLAY, drag(-5.0, -5.0, 90.0, 90.0)),
            Ok(Crop {
                x: 0,
                y: 0,
                width: 100,
                height: 80
            })
        );
        for endpoints in [
            drag(2.0, 3.0, 2.0, 14.0),
            drag(-50.0, -50.0, -2.0, -2.0),
            drag(0.0, 0.0, 1.0, 15.0),
        ] {
            assert_eq!(
                normalize(DISPLAY, endpoints),
                Err(CaptureError::SelectionTooSmall)
            );
        }
        assert_eq!(
            normalize(DISPLAY, drag(0.0, f64::NAN, 4.0, 20.0)),
            Err(CaptureError::InvalidSelection)
        );
        assert_eq!(
            normalize(DISPLAY, drag(0.0, 0.0, f64::MAX, 20.0)),
            Err(CaptureError::InvalidSelection)
        );
    }

    #[test]
    fn crops_expected_pixels_and_keeps_only_the_preview() {
        let frame = RgbaImage::from_fn(DISPLAY.width, DISPLAY.height, |x, y| {
            image::Rgba([x as u8, y as u8, 24, 255])
        });
        let mut sessions = Sessions::default();
        let id = sessions.begin().unwrap();
        assert!(sessions.begin().is_none());
        sessions.start_selection(id, DISPLAY, frame).unwrap();
        assert!(sessions.process(id, drag(0.0, 0.0, 1.0, 1.0)).is_err());
        assert!(sessions.selection().is_some());
        let job = sessions.process(id, drag(2.0, 3.0, 11.0, 14.0)).unwrap();
        assert!(sessions.begin().is_none());
        assert!(sessions.selection().is_none());
        sessions.finish(id, job.encode());
        let preview = sessions.preview().unwrap();
        let image = image::load_from_memory(&preview.png).unwrap().to_rgba8();
        assert_eq!(image.dimensions(), (12, 15));
        assert_eq!(image.get_pixel(0, 0).0, [2, 3, 24, 255]);
        assert_eq!(image.get_pixel(11, 14).0, [13, 17, 24, 255]);
        sessions.discard(Some(id + 1));
        assert!(sessions.preview().is_some());
        assert_ne!(sessions.begin(), Some(id));
        assert!(sessions.preview().is_none());
    }

    #[test]
    fn restored_conversation_replaces_capture_without_reusing_its_session() {
        let mut sessions = Sessions::default();
        let old = sessions.begin().unwrap();
        sessions
            .start_selection(old, DISPLAY, RgbaImage::new(DISPLAY.width, DISPLAY.height))
            .unwrap();
        let job = sessions.process(old, drag(2.0, 3.0, 11.0, 14.0)).unwrap();
        sessions.finish(old, job.encode());
        let png = sessions.preview().unwrap().png.clone();
        sessions
            .restore(crate::history::Restored {
                id: 17,
                width: 12,
                height: 15,
                png: png.clone(),
                turns: vec![Turn {
                    question: "Synthetic question".into(),
                    answer: "Synthetic answer".into(),
                }],
            })
            .unwrap();
        let preview = sessions.preview().unwrap();
        assert_ne!(preview.meta.session_id, old);
        assert_eq!(preview.history_id, Some(17));
        assert!(preview.restored);
        assert_eq!(preview.png, png);
        assert_eq!(preview.conversation[0].answer, "Synthetic answer");
        assert!(matches!(
            sessions.reviewed(old),
            Err(CaptureError::StaleSession)
        ));
    }

    #[test]
    fn cancellation_and_display_errors_allow_repeat_but_reject_stale_sessions() {
        let frame = || RgbaImage::new(DISPLAY.width, DISPLAY.height);
        let mut sessions = Sessions::default();
        let first = sessions.begin().unwrap();
        assert_eq!(
            sessions.start_selection(first, DISPLAY, RgbaImage::new(1, 1)),
            Err(CaptureError::DisplayChanged)
        );
        sessions.fail(first, CaptureError::DisplayChanged);
        assert_eq!(sessions.error, Some(CaptureError::DisplayChanged));
        let second = sessions.begin().unwrap();
        assert_eq!(sessions.error, None);
        assert_eq!(
            sessions.start_selection(first, DISPLAY, frame()),
            Err(CaptureError::StaleSession)
        );
        sessions.start_selection(second, DISPLAY, frame()).unwrap();
        assert!(!sessions.cancel(first));
        assert!(sessions.cancel(second));
        assert!(sessions.selection().is_none());
        let third = sessions.begin().unwrap();
        assert_ne!(second, third);
        sessions.start_selection(third, DISPLAY, frame()).unwrap();
        assert!(matches!(
            sessions.process(second, drag(1.0, 1.0, 20.0, 20.0)),
            Err(CaptureError::StaleSession)
        ));
    }
}
