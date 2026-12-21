use crate::spatial::Scene;
use crate::{ai::AiError, desktop::Rect, ASSISTANT};
use serde::{Deserialize, Serialize};
use std::{process::Stdio, sync::Mutex, time::Duration};
use tauri::Emitter;
use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewWindow, WebviewWindowBuilder,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::oneshot,
    time::timeout,
};
use tokio_util::sync::CancellationToken;

const LABEL: &str = "translation";
const FAILED: AiError = AiError::OverlayUnavailable;

#[derive(Clone, Debug)]
struct Line {
    paragraph: (u32, u32, u32),
    best_confidence: f32,
    lowest_confidence: f32,
    word_width: u32,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    text: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    background: [u8; 3],
    line_count: usize,
    heading: bool,
    align: &'static str,
    line_height: u32,
    id: usize,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    pub text: String,
}

impl Block {
    pub fn normalized(&self, w: i64, h: i64) -> [u16; 4] {
        let start = |x: u32, size: i64| (i64::from(x) * 1000 / size) as u16;
        let end = |x: u32, size: i64| ((i64::from(x) * 1000 + size - 1) / size) as u16;
        [
            start(self.y, h),
            start(self.x, w),
            end(self.y + self.height, h),
            end(self.x + self.width, w),
        ]
    }
}
// Preserve Tesseract page, block and paragraph IDs until layout grouping is complete.
fn parse_tsv(tsv: &str, width: u32, height: u32) -> Result<Vec<Line>, AiError> {
    let mut blocks: Vec<Line> = Vec::new();
    let mut previous = None;
    let mut bytes = 0;
    for row in tsv.lines().filter(|row| row.starts_with("5\t")) {
        let cells: Vec<_> = row.splitn(12, '\t').collect();
        if cells.len() != 12 {
            return Err(AiError::OcrUnavailable);
        }
        let text = cells[11].trim();
        if text.is_empty() {
            continue;
        }
        let number = |i: usize| cells[i].parse::<u32>().map_err(|_| AiError::OcrUnavailable);
        let line = (number(1)?, number(2)?, number(3)?, number(4)?);
        let (x, y) = (number(6)?, number(7)?);
        let right = x.saturating_add(number(8)?).min(width);
        let bottom = y.saturating_add(number(9)?).min(height);
        if right <= x || bottom <= y {
            continue;
        }
        let confidence = cells[10]
            .parse::<f32>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or(AiError::OcrUnavailable)?;
        // Rounded corners sometimes become isolated punctuation below the last baseline.
        if let Some(last) = blocks.last().filter(|_| previous == Some(line)) {
            if height - bottom <= 2
                && width - right <= 2
                && text.chars().count() == 1
                && !text.chars().any(char::is_numeric)
                && (confidence < 88.0 || text == "|")
                && x > last.x + last.width + last.height
                && y > last.y + last.height / 2
            {
                continue;
            }
            if last.x == 0
                && last.y + last.height == height
                && last.text.chars().count() == 1
                && !last.text.chars().any(char::is_alphanumeric)
                && last.best_confidence < 85.0
                && y + last.height < last.y
                && x > last.width + last.height
            {
                blocks.pop();
                previous = None;
            }
        }
        bytes += text.len() + 1;
        if bytes > 24000 {
            return Err(AiError::OcrLimit);
        }
        if let Some(last) = blocks.last_mut().filter(|_| previous == Some(line)) {
            let r = right.max(last.x + last.width);
            let b = bottom.max(last.y + last.height);
            last.lowest_confidence = last.lowest_confidence.min(confidence);
            last.best_confidence = last.best_confidence.max(confidence);
            last.word_width += right - x;
            last.x = last.x.min(x);
            last.y = last.y.min(y);
            last.width = r - last.x;
            last.height = b - last.y;
            last.text.push(' ');
            last.text.push_str(text);
        } else {
            if blocks.len() >= 120 {
                return Err(AiError::OcrLimit);
            }
            blocks.push(Line {
                paragraph: (line.0, line.1, line.2),
                best_confidence: confidence,
                lowest_confidence: confidence,
                word_width: right - x,
                x,
                y,
                width: right - x,
                height: bottom - y,
                text: text.into(),
            });
        }
        previous = Some(line);
    }
    // Only reject a fragmented margin line when better-recognized text gives context.
    if blocks.iter().any(|line| {
        line.best_confidence >= 60.0
            && line.text.chars().any(char::is_alphabetic)
            && !margin_noise(line, height)
    }) {
        blocks.retain(|line| !margin_noise(line, height));
    }
    if blocks.is_empty() {
        return Err(AiError::NoText);
    }
    Ok(blocks)
}

fn margin_noise(line: &Line, height: u32) -> bool {
    if line.text.chars().any(char::is_numeric) {
        return false;
    }
    let near_edge =
        line.y <= line.height.max(height / 12) || height - line.y - line.height <= height / 12;
    let words: Vec<_> = line.text.split_whitespace().collect();
    // Even high-confidence marks can be noise when the row spans mostly empty space.
    let scattered = line.y == 0
        && line.word_width * 4 < line.width
        && line.lowest_confidence < 50.0
        && words.len() >= 4
        && words.iter().all(|w| w.chars().count() <= 2)
        && words.iter().any(|w| w.chars().any(char::is_alphabetic));
    if scattered {
        return true;
    }
    let fragments = line.best_confidence < 35.0
        && words.len() >= 4
        && words.iter().all(|w| w.chars().count() <= 2)
        && words
            .iter()
            .filter(|w| w.chars().count() == 1 && w.chars().all(char::is_alphabetic))
            .count()
            >= 2
        && words
            .iter()
            .any(|w| w.chars().all(|c| !c.is_alphanumeric()));
    near_edge && fragments && (line.word_width * 2 < line.width || line.y < line.height)
}

// A bounded median sample resists dark glyphs on light pages and vice versa.
fn background(image: &image::RgbImage, line: &Line) -> [u8; 3] {
    let mut channels: [Vec<u8>; 3] = Default::default();
    let top = line.y.saturating_sub(1);
    let bottom = (line.y + line.height + 1).min(image.height());
    let left = line.x;
    let right = line.x + line.width;
    for y in (top..bottom).step_by((bottom - top).div_ceil(16) as usize) {
        for x in (left..right).step_by((right - left).div_ceil(48) as usize) {
            for (values, channel) in channels.iter_mut().zip(image.get_pixel(x, y).0) {
                values.push(channel);
            }
        }
    }
    channels.map(|mut values| {
        let middle = values.len() / 2;
        *values.select_nth_unstable(middle).1
    })
}

fn related(group: &[Line], b: &Line) -> bool {
    let a = group.last().unwrap();
    if a.paragraph.0 != b.paragraph.0
        || a.paragraph.1 != b.paragraph.1
        || b.y <= a.y + a.height / 2
        || a.x >= b.x + b.width
        || b.x >= a.x + a.width
        || b.text.starts_with(['•', '▪', '–'])
    {
        return false;
    }
    let height = a.height.max(b.height);
    if a.paragraph == b.paragraph
        && b.y <= a.y + a.height + height
        && a.height.abs_diff(b.height) * 4 <= height
    {
        return true;
    }

    // An edge glyph can inflate the final box. Require an established rhythm
    // and a shared anchor before relaxing height or OCR paragraph boundaries.
    if group.len() < 2 {
        return false;
    }
    let pitch = (a.y - group[0].y) / (group.len() - 1) as u32;
    let typical = group.iter().map(|line| line.height).sum::<u32>() / group.len() as u32;
    let aligned = a.x.abs_diff(b.x) <= typical
        || (a.x + a.width).abs_diff(b.x + b.width) <= typical
        || (2 * a.x + a.width).abs_diff(2 * b.x + b.width) <= 2 * typical;
    let continues = !a.text.ends_with(['.', '!', '?'])
        || b.text.starts_with(char::is_lowercase)
        || (b.width <= a.width && b.text.ends_with(['.', '!', '?']));
    aligned
        && continues
        && (b.y - a.y).abs_diff(pitch) <= (pitch / 5).max(2)
        && b.height * 3 >= typical * 2
        && b.height * 2 <= typical * 3
}

// Compare original line anchors before reducing the lines to paragraph rectangles.
fn alignment(lines: &[Line], index: usize, crop_width: u32) -> &'static str {
    let line = &lines[index];
    let center = 2 * line.x + line.width;
    let tolerance = (line.height / 2).max(3);
    let mut scores = [0u32; 3];
    for other in lines {
        if line.y.abs_diff(other.y) > line.height * 6
            || line.width.abs_diff(other.width) < tolerance
        {
            continue;
        }
        let distances = [
            line.x.abs_diff(other.x),
            center.abs_diff(2 * other.x + other.width) / 2,
            (line.x + line.width).abs_diff(other.x + other.width),
        ];
        let weight = if line.paragraph == other.paragraph {
            3
        } else {
            1
        };
        if let Some((anchor, distance)) = distances.iter().enumerate().min_by_key(|(_, d)| **d) {
            if *distance <= tolerance {
                scores[anchor] += weight;
            }
        }
    }
    if scores[1] > scores[0].max(scores[2]) {
        return "center";
    }
    if scores[2] > scores[0].max(scores[1]) {
        return "right";
    }
    if scores[0] == 0 {
        if center.abs_diff(crop_width) <= 2 * tolerance {
            return "center";
        }
        if crop_width - line.x - line.width <= tolerance && line.x > 2 * tolerance {
            return "right";
        }
    }
    "left"
}

fn paragraphs(lines: &[Line], image: &image::RgbImage) -> Vec<Block> {
    if lines.is_empty() {
        return Vec::new();
    }
    let mut blocks = Vec::new();
    let alignments: Vec<_> = (0..lines.len())
        .map(|i| alignment(lines, i, image.width()))
        .collect();
    let mut colors: Vec<_> = lines.iter().map(|line| background(image, line)).collect();
    for i in 1..lines.len() {
        if lines[i].y.abs_diff(lines[i - 1].y) <= lines[i].height * 5
            && colors[i]
                .iter()
                .zip(colors[i - 1])
                .all(|(a, b)| a.abs_diff(b) <= 8)
        {
            colors[i] = colors[i - 1];
        }
    }
    let mut sizes: Vec<_> = lines.iter().map(|l| l.height).collect();
    sizes.sort_unstable();
    let body_size = sizes[(sizes.len() - 1) / 2];
    let mut start = 0;
    while start < lines.len() {
        let mut end = start + 1;
        let mut bytes = lines[start].text.len();
        while end < lines.len()
            && related(&lines[start..end], &lines[end])
            && colors[start]
                .iter()
                .zip(colors[end])
                .all(|(a, b)| a.abs_diff(b) <= 24)
            && bytes + 1 + lines[end].text.len() <= 4096
        {
            bytes += 1 + lines[end].text.len();
            end += 1;
        }
        let group = &lines[start..end];
        let first = &group[0];
        let x = group.iter().map(|l| l.x).min().unwrap();
        let right = group.iter().map(|l| l.x + l.width).max().unwrap();
        let bottom = group.iter().map(|l| l.y + l.height).max().unwrap();
        let mut heights: Vec<_> = group.iter().map(|l| l.height).collect();
        heights.sort_unstable();
        let line_height = heights[heights.len() / 2];
        // One ambiguous short line should not break a contextual paragraph.
        let anchors = &alignments[start..end];
        let align = ["left", "right", "center"]
            .into_iter()
            .max_by_key(|anchor| anchors.iter().filter(|a| *a == anchor).count())
            .unwrap();
        blocks.push(Block {
            id: blocks.len(),
            x,
            y: first.y,
            width: right - x,
            height: bottom - first.y,
            line_height,
            background: colors[start],
            line_count: group.len(),
            heading: line_height * 4 >= body_size * 5 && group.len() <= 3,
            align,
            text: group
                .iter()
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>()
                .join(" "),
        });
        start = end;
    }
    blocks
}

fn languages(data: &std::path::Path) -> Result<String, AiError> {
    let installed = ["ukr", "pol", "deu", "eng"]
        .into_iter()
        .filter(|lang| data.join(format!("{lang}.traineddata")).is_file())
        .collect::<Vec<_>>();
    if installed.is_empty() {
        return Err(AiError::OcrUnavailable);
    }
    Ok(installed.join("+"))
}

fn bundled_ocr(exe: &std::path::Path) -> Result<std::path::PathBuf, AiError> {
    use sha2::{Digest, Sha256};
    let dir = exe.parent().ok_or(AiError::OcrUnavailable)?.join("ocr");
    for line in include_str!("../../scripts/ocr.sha256").lines() {
        let mut fields = line.split_whitespace();
        let hash = fields.next().ok_or(AiError::OcrUnavailable)?;
        let size = fields
            .next()
            .and_then(|n| n.parse::<u64>().ok())
            .ok_or(AiError::OcrUnavailable)?;
        let name = fields.next().ok_or(AiError::OcrUnavailable)?;
        if name.starts_with("doc/") {
            continue;
        }
        let path = dir.join(name);
        if path.metadata().map(|m| m.len()).ok() != Some(size) {
            return Err(AiError::OcrUnavailable);
        }
        let bytes = std::fs::read(path).map_err(|_| AiError::OcrUnavailable)?;
        let digest = Sha256::digest(bytes);
        if hash.len() != 64
            || !hash.is_ascii()
            || digest.iter().enumerate().any(|(i, byte)| {
                u8::from_str_radix(&hash[i * 2..i * 2 + 2], 16).ok() != Some(*byte)
            })
        {
            return Err(AiError::OcrUnavailable);
        }
    }
    Ok(dir)
}

async fn recognize(png: &[u8]) -> Result<String, AiError> {
    let dir = if cfg!(debug_assertions) {
        let root = std::env::var_os("ProgramFiles").ok_or(AiError::OcrUnavailable)?;
        std::path::PathBuf::from(root).join("Tesseract-OCR")
    } else {
        let exe = std::env::current_exe().map_err(|_| AiError::OcrUnavailable)?;
        tauri::async_runtime::spawn_blocking(move || bundled_ocr(&exe))
            .await
            .map_err(|_| AiError::OcrUnavailable)??
    };
    recognize_in(&dir, png).await
}

async fn recognize_in(dir: &std::path::Path, png: &[u8]) -> Result<String, AiError> {
    let languages = languages(&dir.join("tessdata"))?;
    let mut command = tokio::process::Command::new(dir.join("tesseract.exe"));
    #[cfg(windows)]
    command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    let mut child = command
        .current_dir(dir)
        .env_remove("TESSDATA_PREFIX")
        .args([
            "stdin",
            "stdout",
            "--tessdata-dir",
            "tessdata",
            "-l",
            &languages,
            "--psm",
            "6",
            "tsv",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| AiError::OcrUnavailable)?;
    let mut input = child.stdin.take().ok_or(AiError::OcrUnavailable)?;
    let mut output = child
        .stdout
        .take()
        .ok_or(AiError::OcrUnavailable)?
        .take(1024 * 1024);
    let mut tsv = String::new();
    input
        .write_all(png)
        .await
        .map_err(|_| AiError::OcrUnavailable)?;
    drop(input);
    output
        .read_to_string(&mut tsv)
        .await
        .map_err(|_| AiError::OcrUnavailable)?;
    if output.limit() == 0 {
        return Err(AiError::OcrLimit);
    }
    if !child.wait().await.is_ok_and(|status| status.success()) {
        return Err(AiError::OcrUnavailable);
    }
    Ok(tsv)
}

pub async fn detect(
    png: Vec<u8>,
    region: Rect,
    cancel: &CancellationToken,
) -> Result<Vec<Block>, AiError> {
    tokio::select! {
        biased;
        ()=cancel.cancelled()=>Err(AiError::Cancelled),
        result=timeout(Duration::from_secs(30),recognize(&png))=>{
            let tsv=result.map_err(|_|AiError::OcrTimeout)??;
            let lines=parse_tsv(&tsv,region.width as u32,region.height as u32)?;
            tauri::async_runtime::spawn_blocking(move ||{
                let image=image::load_from_memory_with_format(&png,image::ImageFormat::Png)
                    .map_err(|_|AiError::InvalidImage)?.into_rgb8();
                if image.dimensions()!=(region.width as u32,region.height as u32){return Err(AiError::InvalidImage);}
                Ok(paragraphs(&lines,&image))
            }).await.map_err(|_|AiError::InvalidImage)?
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Translation {
    id: usize,
    text: String,
}

pub fn translated(mut blocks: Vec<Block>, json: &str) -> Result<Vec<Block>, AiError> {
    let rows: Vec<Translation> =
        serde_json::from_str(json).map_err(|_| AiError::InvalidTranslation)?;
    if rows.is_empty() {
        return Err(AiError::InvalidLanguage);
    }
    if rows.len() != blocks.len() {
        return Err(AiError::InvalidTranslation);
    }
    let mut seen = vec![false; blocks.len()];
    for row in rows {
        if row.id >= blocks.len()
            || seen[row.id]
            || row.text.trim().is_empty()
            || row.text.len() > 24_000
            || row.text.contains('\0')
        {
            return Err(AiError::InvalidTranslation);
        }
        seen[row.id] = true;
        blocks[row.id].text = row.text;
    }
    Ok(blocks)
}

#[derive(Clone, Serialize)]
pub struct Layout {
    width: i64,
    height: i64,
    blocks: Vec<Block>,
    smart: Option<crate::smart::Analysis>,
}
struct Pending {
    scene: Option<Scene>,
    waiting: Vec<&'static str>,
    action: Option<CancellationToken>,
    layout: Layout,
    ready: Option<oneshot::Sender<()>>,
}
#[derive(Default)]
pub struct Overlay(Mutex<Option<Pending>>);

impl Overlay {
    fn clear(&self) {
        if let Some(token) = self.0.lock().unwrap().take().and_then(|p| p.action) {
            token.cancel();
        }
    }

    fn prepare(&self, layout: Layout, scene: Option<Scene>) -> oneshot::Receiver<()> {
        let (sender, ready) = oneshot::channel();
        *self.0.lock().unwrap() = Some(Pending {
            scene,
            waiting: if scene.is_some() {
                vec!["marks", "smart"]
            } else {
                vec![LABEL]
            },
            action: None,
            layout,
            ready: Some(sender),
        });
        ready
    }

    fn rendered(&self, label: &str) -> Result<(), AiError> {
        let mut pending = self.0.lock().unwrap();
        let p = pending.as_mut().ok_or(FAILED)?;
        p.waiting.retain(|name| *name != label);
        if !p.waiting.is_empty() {
            return Ok(());
        }
        if let Some(sender) = p.ready.take() {
            sender.send(()).map_err(|_| FAILED)?;
        }
        Ok(())
    }
}

pub fn dismiss(app: &AppHandle) -> Result<(), AiError> {
    app.state::<Overlay>().clear();
    let mut result = Ok(());
    for label in [LABEL, "smart", "marks"] {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.hide();
            if window.destroy().is_err() {
                result = Err(FAILED);
            }
        }
    }
    result
}

#[tauri::command]
pub fn translation_layout(window: WebviewWindow) -> Result<Layout, AiError> {
    if !matches!(window.label(), LABEL | "smart") {
        return Err(AiError::WrongWindow);
    }
    window
        .state::<Overlay>()
        .0
        .lock()
        .unwrap()
        .as_ref()
        .filter(|p| p.layout.smart.is_some() == (window.label() == "smart"))
        .map(|p| p.layout.clone())
        .ok_or(FAILED)
}

#[tauri::command]
pub fn translation_ready(window: WebviewWindow) -> Result<(), AiError> {
    if !matches!(window.label(), LABEL | "smart" | "marks") {
        return Err(AiError::WrongWindow);
    }
    window.state::<Overlay>().rendered(window.label())
}

#[tauri::command]
pub fn close_translation(window: WebviewWindow) -> Result<(), AiError> {
    if !matches!(window.label(), LABEL | "smart" | "marks") {
        return Err(AiError::WrongWindow);
    }
    dismiss(window.app_handle())
}

#[tauri::command]
pub async fn smart_action(
    window: WebviewWindow,
    id: u16,
    action: crate::smart::Action,
    approved: bool,
) -> Result<String, AiError> {
    if window.label() != "smart" {
        return Err(AiError::WrongWindow);
    }
    let state = window.state::<Overlay>();
    let cancel = CancellationToken::new();
    let body = {
        let mut guard = state.0.lock().unwrap();
        let p = guard.as_mut().ok_or(FAILED)?;
        if p.action.is_some() {
            return Err(AiError::Busy);
        }
        let body =
            crate::smart::followup(p.layout.smart.as_ref().ok_or(FAILED)?, id, action, approved)?;
        p.action = Some(cancel.clone());
        body
    };
    let result =
        crate::gemini_settings::overlay_request(window.app_handle(), body, None, &cancel).await;
    let mut guard = state.0.lock().unwrap();
    if cancel.is_cancelled() {
        return Err(AiError::Cancelled);
    }
    guard.as_mut().ok_or(FAILED)?.action = None;
    result
}
#[tauri::command]
pub fn cancel_smart_action(window: WebviewWindow) -> Result<(), AiError> {
    if window.label() != "smart" {
        return Err(AiError::WrongWindow);
    }
    if let Some(token) = window
        .state::<Overlay>()
        .0
        .lock()
        .unwrap()
        .as_mut()
        .and_then(|p| p.action.take())
    {
        token.cancel()
    }
    Ok(())
}

#[derive(Serialize)]
pub struct Marks {
    scene: Scene,
    targets: Vec<(Option<[u16; 4]>, crate::smart::Severity)>,
}

#[tauri::command]
pub fn marks_layout(window: WebviewWindow) -> Result<Marks, AiError> {
    if window.label() != "marks" {
        return Err(AiError::WrongWindow);
    }
    let state = window.state::<Overlay>();
    let guard = state.0.lock().unwrap();
    let p = guard.as_ref().ok_or(FAILED)?;
    let targets = p
        .layout
        .smart
        .as_ref()
        .ok_or(FAILED)?
        .annotations
        .iter()
        .map(|a| (a.bounds, a.severity))
        .collect();
    Ok(Marks {
        scene: p.scene.ok_or(FAILED)?,
        targets,
    })
}

#[tauri::command]
pub fn update_panel(
    window: WebviewWindow,
    active: usize,
    collapsed: bool,
    offset: Option<[f64; 2]>,
) -> Result<(), AiError> {
    if window.label() != "smart" {
        return Err(AiError::WrongWindow);
    }
    let drag = if let Some(delta) = offset {
        if !delta.into_iter().all(|n| (0.0..=512.0).contains(&n)) {
            return Err(FAILED);
        }
        let pos = window.cursor_position().map_err(|_| FAILED)?;
        Some(([pos.x, pos.y], delta))
    } else {
        None
    };
    let (old, scene) = {
        let state = window.state::<Overlay>();
        let mut guard = state.0.lock().unwrap();
        let p = guard.as_mut().ok_or(FAILED)?;
        if active
            >= p.layout
                .smart
                .as_ref()
                .ok_or(FAILED)?
                .annotations
                .len()
                .max(1)
        {
            return Err(FAILED);
        }
        let scene = p.scene.as_mut().ok_or(FAILED)?;
        let old = scene.panel;
        scene.update(active, collapsed, drag);
        (old, *scene)
    };
    let panel = scene.panel;
    if old.height != panel.height {
        window
            .set_size(PhysicalSize::new(panel.width as u32, panel.height as u32))
            .map_err(|_| FAILED)?;
    }
    if old.x != panel.x || old.y != panel.y {
        window
            .set_position(PhysicalPosition::new(panel.x as i32, panel.y as i32))
            .map_err(|_| FAILED)?;
    }
    window
        .app_handle()
        .emit_to(
            tauri::EventTarget::webview_window("marks"),
            "panel-change",
            scene,
        )
        .map_err(|_| FAILED)
}

fn create_window(app: &AppHandle, label: &str, rect: Rect) -> Result<WebviewWindow, AiError> {
    let mut config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == label)
        .ok_or(FAILED)?
        .clone();
    if label != LABEL {
        config.content_protected = crate::desktop::stored_privacy(app);
    }
    let window = WebviewWindowBuilder::from_config(app, &config)
        .and_then(|b| b.build())
        .map_err(|_| FAILED)?;
    if label == "marks" {
        window.set_ignore_cursor_events(true).map_err(|_| FAILED)?;
    }
    window
        .set_position(PhysicalPosition::new(rect.x as i32, rect.y as i32))
        .and_then(|_| window.set_size(PhysicalSize::new(rect.width as u32, rect.height as u32)))
        .and_then(|_| window.set_zoom(1.))
        .map_err(|_| FAILED)?;
    Ok(window)
}

fn matches_rect(window: &WebviewWindow, r: Rect) -> bool {
    window.inner_position().ok() == Some(PhysicalPosition::new(r.x as i32, r.y as i32))
        && window.inner_size().ok() == Some(PhysicalSize::new(r.width as u32, r.height as u32))
}

pub async fn present(
    app: &AppHandle,
    region: Rect,
    blocks: Vec<Block>,
    smart: Option<crate::smart::Analysis>,
    cancel: &CancellationToken,
) -> Result<(), AiError> {
    if cancel.is_cancelled() {
        return Err(AiError::Cancelled);
    }
    let label = if smart.is_some() { "smart" } else { LABEL };
    let layout = Layout {
        smart,
        width: region.width,
        height: region.height,
        blocks,
    };
    let scene = if label == "smart" {
        let monitor = app
            .monitor_from_point(region.x as f64, region.y as f64)
            .map_err(|_| FAILED)?
            .ok_or(FAILED)?;
        Some(Scene::from_monitor(&monitor, region))
    } else {
        None
    };
    let ready = app.state::<Overlay>().prepare(layout, scene);
    let marks = scene
        .map(|s| create_window(app, "marks", s.monitor))
        .transpose()?;
    let panel = scene.map_or(region, |s| s.panel);
    let window = create_window(app, label, panel)?;
    tokio::select! {
        biased;
        ()=cancel.cancelled()=>return Err(AiError::Cancelled),
        result=timeout(Duration::from_secs(15),ready)=>result.map_err(|_|FAILED)?.map_err(|_|FAILED)?,
    }
    if cancel.is_cancelled() || app.state::<Overlay>().0.lock().unwrap().is_none() {
        return Err(AiError::Cancelled);
    }
    if !matches_rect(&window, panel) {
        return Err(FAILED);
    }
    let assistant = app.get_webview_window(ASSISTANT).ok_or(FAILED)?;
    if let (Some(marks), Some(scene)) = (marks, scene) {
        if !matches_rect(&marks, scene.monitor) {
            return Err(FAILED);
        }
        marks.show().map_err(|_| FAILED)?;
    }
    assistant.hide().map_err(|_| FAILED)?;
    if window.show().and_then(|_| window.set_focus()).is_err() {
        let _ = assistant.show();
        return Err(FAILED);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn overlay_waits_for_render_and_drops_dismissed_layouts() {
        let state = Overlay::default();
        let layout = Layout {
            width: 120,
            height: 60,
            blocks: vec![],
            smart: None,
        };
        assert!(state.rendered(LABEL).is_err());
        let first = state.prepare(layout.clone(), None);
        let token = CancellationToken::new();
        state.0.lock().unwrap().as_mut().unwrap().action = Some(token.clone());
        state.clear();
        assert!(token.is_cancelled());
        assert!(first.await.is_err());
        assert!(state.rendered(LABEL).is_err());
        let next = state.prepare(layout.clone(), None);
        state.rendered(LABEL).unwrap();
        next.await.unwrap();
        state.clear();
        assert!(state.0.lock().unwrap().is_none());
        let rect = Rect {
            x: 0,
            y: 0,
            width: 900,
            height: 600,
        };
        let scene = Some(Scene::new(rect, rect, rect, 1.));
        let mut both = state.prepare(layout.clone(), scene);
        state.rendered("smart").unwrap();
        state.rendered("smart").unwrap();
        assert!(both.try_recv().is_err());
        state.rendered("marks").unwrap();
        both.await.unwrap();
        let aborted = state.prepare(layout, scene);
        state.rendered("marks").unwrap();
        state.clear();
        assert!(aborted.await.is_err());
        assert!(state.rendered("smart").is_err());
    }

    #[tokio::test]
    #[ignore = "requires staged portable distribution"]
    async fn portable_ocr() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../target/ScreenLens Portable");
        let dir = bundled_ocr(&root.join("screenlens.exe")).unwrap();
        let tsv = recognize_in(&dir, include_bytes!("../../src/assets/gemini-sample.png"))
            .await
            .unwrap();
        assert!(tsv.contains("Synthetic"));
    }

    #[test]
    fn incomplete_bundle_fails_closed() {
        let root = tempfile::tempdir().unwrap();
        let exe = root.path().join("screenlens.exe");
        assert_eq!(bundled_ocr(&exe), Err(AiError::OcrUnavailable));
        std::fs::create_dir(root.path().join("ocr")).unwrap();
        std::fs::write(root.path().join("ocr/libarchive-13.dll"), b"broken").unwrap();
        assert_eq!(bundled_ocr(&exe), Err(AiError::OcrUnavailable));
    }

    #[tokio::test]
    #[ignore = "requires local Windows Tesseract installation"]
    async fn synthetic_ocr_via_pipes() {
        let tsv = recognize(include_bytes!("../../src/assets/gemini-sample.png"))
            .await
            .unwrap();
        let blocks = parse_tsv(&tsv, 560, 300).unwrap();
        assert!(blocks
            .iter()
            .any(|b| b.text.contains("Synthetic") && b.width > 0 && b.height > 0));
    }

    #[tokio::test]
    async fn cancelled_ocr_never_starts_a_child() {
        let token = CancellationToken::new();
        token.cancel();
        let region = Rect {
            x: -100,
            y: 80,
            width: 100,
            height: 30,
        };
        assert_eq!(
            detect(Vec::new(), region, &token).await.unwrap_err(),
            AiError::Cancelled
        );
    }

    const TSV:&str="5\t1\t1\t1\t1\t1\t2\t4\t10\t8\t90\tHello\n5\t1\t1\t1\t1\t2\t15\t3\t20\t9\t91\tworld\n5\t1\t1\t1\t2\t1\t0\t18\t20\t10\t91\tNext";
    #[test]
    fn rejects_fragmented_margin_noise_but_preserves_short_content() {
        let row = |x, width, confidence, text: &str| {
            format!("5\t1\t1\t1\t1\t1\t{x}\t0\t{width}\t9\t{confidence}\t{text}\n")
        };
        let body = "5\t1\t1\t1\t2\t1\t80\t28\t160\t22\t93\tHeading";
        for confidence in [12, 89] {
            let input = row(0, 17, confidence, "E")
                + &row(171, 10, confidence, "e")
                + &row(224, 26, confidence, "-")
                + &row(438, 24, 30, "ia")
                + body;
            let lines = parse_tsv(&input, 462, 715).unwrap();
            assert_eq!(lines.len(), 1);
            assert_eq!(lines[0].text, "Heading");
        }
        for short in ["I", "Go", "42", "!", "§", "Я", "A B 1 -", "Да"] {
            let lines = parse_tsv(&(row(10, 25, 8, short) + body), 462, 715).unwrap();
            assert_eq!(lines[0].text, short);
        }
    }

    #[test]
    fn corner_marks_are_excluded_without_dropping_numbers() {
        let row="5\t1\t1\t1\t1\t1\t0\t707\t12\t8\t73\t/\n5\t1\t1\t1\t1\t2\t48\t681\t352\t26\t96\tText\n5\t1\t1\t1\t1\t3\t442\t696\t20\t19\t84\t";
        let line = &parse_tsv(&format!("{row}x"), 462, 715).unwrap()[0];
        assert_eq!((line.x, line.width, line.height), (48, 352, 26));
        assert_eq!(
            parse_tsv(&format!("{row}2"), 462, 715).unwrap()[0].text,
            "Text 2"
        );
    }

    #[test]
    fn centered_heading_and_body_keep_separate_typography_and_bounds() {
        let mut lines = parse_tsv(TSV, 30, 25).unwrap();
        let mut title = lines[0].clone();
        title.x = 100;
        title.y = 16;
        title.width = 215;
        title.height = 56;
        lines[0].x = 7;
        lines[0].y = 86;
        lines[0].width = 437;
        lines[0].height = 27;
        lines[1].x = 33;
        lines[1].y = 119;
        lines[1].width = 384;
        lines[1].height = 25;
        lines.insert(0, title);
        let image = image::RgbImage::from_fn(462, 160, |_, y| {
            if y < 80 {
                image::Rgb([197, 184, 172])
            } else {
                image::Rgb([193, 183, 170])
            }
        });
        let blocks = paragraphs(&lines, &image);
        assert_eq!(blocks.len(), 2);
        assert!(blocks[0].heading && !blocks[1].heading);
        assert_eq!(blocks[0].align, "center");
        assert_eq!(blocks[1].align, "center");
        assert_eq!(blocks[1].line_count, 2);
        assert_eq!((blocks[1].x, blocks[1].width), (7, 437));
        assert_eq!(blocks[0].background, blocks[1].background);
    }

    #[test]
    fn closing_sentence_keeps_the_body_bounds_despite_a_taller_ocr_box() {
        let image = image::RgbImage::new(472, 715);
        let seed = parse_tsv(TSV, 30, 25).unwrap().remove(0);
        let mut lines: Vec<_> = [
            (30, 585, 406, 27),
            (19, 618, 428, 22),
            (11, 650, 435, 23),
            (0, 684, 408, 31),
        ]
        .into_iter()
        .map(|(x, y, width, height)| Line {
            x,
            y,
            width,
            height,
            text: "Sentence.".into(),
            ..seed.clone()
        })
        .collect();
        lines[3].paragraph.2 += 1;
        lines[3].text = "Closing sentence.".into();
        let blocks = paragraphs(&lines, &image);
        assert_eq!(blocks.len(), 1);
        assert_eq!((blocks[0].line_count, blocks[0].height), (4, 130));
        assert!(blocks[0].text.ends_with("Sentence. Closing sentence."));
        lines[3].text = "New heading".into();
        assert_eq!(paragraphs(&lines, &image).len(), 2);
        lines[3].text = "Closing sentence.".into();
        lines[3].y = 697;
        lines[3].height = 18;
        assert_eq!(paragraphs(&lines, &image).len(), 2);
    }

    #[test]
    fn lines_keep_stable_ids_and_clipped_bounds() {
        let b = parse_tsv(TSV, 30, 25).unwrap();
        assert_eq!(b.len(), 2);
        assert_eq!((b[0].x, b[0].y, b[0].width, b[0].height), (2, 3, 28, 9));
        assert_eq!(b[0].text, "Hello world");
        assert_eq!(b[1].height, 7);
        assert_eq!(parse_tsv("", 20, 20).unwrap_err(), AiError::NoText);
        assert!(parse_tsv("5\tbad", 20, 20).is_err());
    }
    #[test]
    fn sample_ignores_glyphs_and_separates_distinct_backgrounds() {
        let lines = parse_tsv(TSV, 30, 25).unwrap();
        let paper = image::Rgb([239, 231, 217]);
        let ink = image::Rgb([20, 28, 30]);
        let mut image = image::RgbImage::from_pixel(30, 25, paper);
        for x in (2..30).step_by(4) {
            for y in 4..12 {
                image.put_pixel(x, y, ink);
            }
        }
        let blocks = paragraphs(&lines, &image);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].text, "Hello world Next");
        let raw = r#"{"category":"general","summary":"summary","annotations":[{"id":1,"kind":"note","severity":"info","title":"Title","explanation":"Details","actions":[],"uncertain":false,"block":0}]}"#;
        let data = crate::smart::Analysis::parse(raw, &blocks, 30, 25).unwrap();
        assert_eq!(
            serde_json::to_value(data).unwrap()["annotations"][0]["bounds"],
            serde_json::json!([120, 0, 1000, 1000])
        );
        assert_eq!(blocks[0].background, paper.0);
        assert_eq!((blocks[0].height, blocks[0].line_height), (22, 9));
        for y in 16..25 {
            for x in 0..30 {
                image.put_pixel(x, y, ink);
            }
        }
        let blocks = paragraphs(&lines, &image);
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[1].background, ink.0);
        assert_eq!(blocks[1].id, 1);
    }

    #[test]
    fn alignment_and_spacing_respect_paragraph_boundaries() {
        let image = image::RgbImage::new(200, 100);
        let mut lines = parse_tsv(TSV, 30, 25).unwrap();
        lines[0].x = 0;
        lines[0].width = 100;
        lines[1].width = 40;
        for (x, expected) in [(0, "left"), (30, "center"), (60, "right")] {
            lines[1].x = x;
            let blocks = paragraphs(&lines, &image);
            assert_eq!(blocks.len(), 1);
            assert_eq!(blocks[0].align, expected);
        }
        lines[1].x = 110;
        assert_eq!(paragraphs(&lines, &image).len(), 2);
        lines[1].x = 0;
        lines[1].y = 60;
        assert_eq!(paragraphs(&lines, &image).len(), 2);
        lines[1].y = 18;
        lines[1].paragraph = (1, 2, 1);
        assert_eq!(paragraphs(&lines, &image).len(), 2);
    }

    #[test]
    fn only_installed_supported_models_are_used() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(languages(dir.path()), Err(AiError::OcrUnavailable));
        for model in ["eng", "osd", "pol", "ukr", "deu"] {
            std::fs::write(dir.path().join(format!("{model}.traineddata")), []).unwrap();
            if model == "eng" {
                assert_eq!(languages(dir.path()).unwrap(), "eng");
            }
        }
        assert_eq!(languages(dir.path()).unwrap(), "ukr+pol+deu+eng");
    }

    #[test]
    fn translations_require_exact_ids() {
        let mut lines = parse_tsv(TSV, 30, 25).unwrap();
        lines[1].paragraph = (1, 1, 2);
        let b = paragraphs(&lines, &image::RgbImage::new(30, 25));
        for bad in [
            "bad",
            "[]",
            r#"[{"id":0,"text":"a"}]"#,
            r#"[{"id":0,"text":"a"},{"id":0,"text":"b"}]"#,
            r#"[{"id":0,"text":"a"},{"id":2,"text":"b"}]"#,
            r#"[{"id":0,"text":"a"},{"id":1,"text":" "}]"#,
        ] {
            assert!(translated(b.clone(), bad).is_err());
        }
        assert_eq!(
            translated(b, r#"[{"id":1,"text":"Далі"},{"id":0,"text":"Привіт"}]"#).unwrap()[0].text,
            "Привіт"
        );
    }
}
