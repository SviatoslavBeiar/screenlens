use crate::desktop::{adjacent_position, Rect};
use serde::Serialize;

#[derive(Clone, Copy, Serialize)]
pub struct Scene {
    pub monitor: Rect,
    pub crop: Rect,
    pub panel: Rect,
    pub active: usize,
    #[serde(skip)]
    work: Rect,
    #[serde(skip)]
    scale: f64,
    #[serde(skip)]
    expanded: i64,
}

fn overlap(a: Rect, b: Rect) -> i64 {
    ((a.x + a.width).min(b.x + b.width) - a.x.max(b.x)).max(0)
        * ((a.y + a.height).min(b.y + b.height) - a.y.max(b.y)).max(0)
}

impl Scene {
    pub fn new(monitor: Rect, work: Rect, crop: Rect, scale: f64) -> Self {
        let px = |n: f64| (n * scale).round() as i64;
        let place = |w, h| {
            let width = px(w).min(work.width);
            let height = px(h).min(work.height);
            let (x, y) = adjacent_position(work, crop, width, height, px(12.));
            Rect {
                x: x.into(),
                y: y.into(),
                width,
                height,
            }
        };
        let mut panel = place(336., 320.);
        if overlap(panel, crop) > 0 {
            panel = place(288., 176.);
            if overlap(panel, crop) > 0 {
                // A corner minimizes obstruction for a selection filling the work area.
                panel = [work.x, work.x + work.width - panel.width]
                    .into_iter()
                    .flat_map(|x| {
                        [work.y, work.y + work.height - panel.height].map(|y| Rect {
                            x,
                            y,
                            ..panel
                        })
                    })
                    .min_by_key(|r| overlap(*r, crop))
                    .unwrap();
            }
        }
        Self {
            monitor,
            work,
            crop,
            scale,
            expanded: panel.height,
            panel,
            active: 0,
        }
    }

    pub fn from_monitor(m: &tauri::Monitor, crop: Rect) -> Self {
        let work = m.work_area();
        let rect = |p: &tauri::PhysicalPosition<i32>, s: &tauri::PhysicalSize<u32>| Rect {
            x: p.x.into(),
            y: p.y.into(),
            width: s.width.into(),
            height: s.height.into(),
        };
        Self::new(
            rect(m.position(), m.size()),
            rect(&work.position, &work.size),
            crop,
            m.scale_factor(),
        )
    }

    // Only the panel moves. Pointer offsets are CSS pixels relative to the header.
    pub fn update(&mut self, active: usize, collapsed: bool, drag: Option<([f64; 2], [f64; 2])>) {
        self.active = active;
        self.panel.height = if collapsed {
            self.expanded.min((44. * self.scale).round() as i64)
        } else {
            self.expanded
        };
        if let Some(([x, y], [dx, dy])) = drag {
            self.panel.x = (x - dx * self.scale).round() as i64;
            self.panel.y = (y - dy * self.scale).round() as i64;
        }
        self.panel.x = self.panel.x.clamp(
            self.work.x,
            self.work.x + self.work.width - self.panel.width,
        );
        self.panel.y = self.panel.y.clamp(
            self.work.y,
            self.work.y + self.work.height - self.panel.height,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(x: i64, y: i64, width: i64, height: i64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }
    #[test]
    fn places_outside_on_every_side() {
        let work = rect(0, 0, 1200, 900);
        for (crop, x, y) in [
            (rect(0, 0, 600, 900), 612, 0),
            (rect(600, 0, 600, 900), 252, 0),
            (rect(0, 0, 1200, 400), 0, 412),
            (rect(0, 500, 1200, 400), 0, 168),
        ] {
            let p = Scene::new(work, work, crop, 1.).panel;
            assert_eq!((p.x, p.y), (x, y));
            assert_eq!(overlap(p, crop), 0);
        }
    }
    #[test]
    fn compact_panel_respects_taskbar_negative_origins_and_scaled_drag() {
        let monitor = rect(-1200, -900, 1200, 900);
        let work = rect(-1150, -900, 1150, 840);
        let mut s = Scene::new(monitor, work, work, 1.5);
        assert_eq!((s.panel.width, s.panel.height), (432, 264));
        s.update(1, true, Some(([-500., -100.], [20., 12.])));
        assert_eq!((s.panel.x, s.panel.y, s.panel.height), (-530, -126, 66));
        s.update(1, false, None);
        assert_eq!(s.panel.y, -324);
        s.update(0, false, Some(([-3000., -2000.], [8., 8.])));
        assert_eq!((s.panel.x, s.panel.y), (-1150, -900));
        assert_eq!(s.crop, work);
        let tiny = rect(-200, 0, 200, 140);
        assert_eq!(Scene::new(tiny, tiny, tiny, 1.).panel, tiny);
    }
}
