use std::sync::Arc;

use telar::ImageData;
use telar::preview::{Play, PlayError, PlayResult, Query};

/// A sunset in bands, worked out rather than loaded, so a preview needs no file.
pub(crate) fn sunset() -> Arc<ImageData> {
    let (width, height) = (96u32, 64u32);
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let t = y as f32 / height as f32;
            let sun = ((x as f32 - 60.0).powi(2) + (y as f32 - 40.0).powi(2)).sqrt() < 12.0;
            let (r, g, b) = if sun {
                (255.0, 214.0, 102.0)
            } else if t < 0.62 {
                (40.0 + 200.0 * t, 60.0 + 80.0 * t, 140.0 - 60.0 * t)
            } else {
                (30.0, 40.0 + 30.0 * (1.0 - t), 70.0)
            };
            pixels.extend([r as u8, g as u8, b as u8, 255]);
        }
    }
    Arc::new(ImageData::new(pixels, width, height).expect("the loop writes every pixel"))
}

/// A head and shoulders on a backdrop, worked out rather than loaded, in one of a few looks picked by `look`, so the avatars of a group differ.
pub(crate) fn portrait(look: usize) -> Arc<ImageData> {
    const LOOKS: [([f32; 3], [f32; 3], [f32; 3]); 3] = [
        (
            [140.0, 180.0, 220.0],
            [224.0, 182.0, 150.0],
            [70.0, 50.0, 40.0],
        ),
        (
            [214.0, 170.0, 120.0],
            [150.0, 104.0, 78.0],
            [30.0, 28.0, 32.0],
        ),
        (
            [150.0, 200.0, 160.0],
            [240.0, 205.0, 180.0],
            [190.0, 120.0, 60.0],
        ),
    ];
    let (backdrop, skin, hair) = LOOKS[look % LOOKS.len()];
    let side = 64u32;
    let mut pixels = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let (x, y) = (x as f32, y as f32);
            let head = ((x - 32.0) / 13.0).powi(2) + ((y - 27.0) / 15.0).powi(2) < 1.0;
            let hair_line = head && y < 20.0;
            let shoulders = ((x - 32.0) / 26.0).powi(2) + ((y - 66.0) / 20.0).powi(2) < 1.0;
            let [r, g, b] = if hair_line {
                hair
            } else if head {
                skin
            } else if shoulders {
                hair.map(|channel| channel * 0.6 + 40.0)
            } else {
                backdrop
            };
            pixels.extend([r as u8, g as u8, b as u8, 255]);
        }
    }
    Arc::new(ImageData::new(pixels, side, side).expect("the loop writes every pixel"))
}

/// That the nodes `query` matches are named `names`, in reading order: the order a reader meets a list in after it was rearranged.
pub(crate) fn expect_names(canvas: &mut Play, query: &Query, names: &[&str]) -> PlayResult {
    let read: Vec<String> = canvas
        .find_all(query)
        .into_iter()
        .map(|node| node.name)
        .collect();
    if read == names {
        Ok(())
    } else {
        Err(PlayError::new(format!(
            "expected {query} to read {names:?}, but it reads {read:?}"
        )))
    }
}

/// The commands of a drawing application, for the previews of what runs one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, telar::Commands)]
#[commands(name = "sample")]
pub(crate) enum Sample {
    #[command(label = "New file", group = "File", keys("Mod+N"))]
    NewFile,
    #[command(label = "Open…", group = "File", keys("Mod+O"))]
    Open,
    #[command(label = "Save", group = "File", keys("Mod+S"))]
    Save,
    #[command(label = "Export…", group = "File", keys("Mod+Shift+E"))]
    Export,
    #[command(label = "Close", group = "File", keys("Mod+W"))]
    Close,
    #[command(label = "Undo", group = "Edit", keys("Mod+Z"), repeats)]
    Undo,
    #[command(label = "Redo", group = "Edit", keys("Mod+Shift+Z"), repeats)]
    Redo,
    #[command(label = "Cut", group = "Edit", keys("Mod+X"))]
    Cut,
    #[command(label = "Copy", group = "Edit", keys("Mod+C"))]
    Copy,
    #[command(label = "Paste", group = "Edit", keys("Mod+V"))]
    Paste,
    #[command(label = "Duplicate", group = "Edit", keys("Mod+D"))]
    Duplicate,
    #[command(label = "Delete", group = "Edit", keys("Delete"))]
    Delete,
    #[command(label = "Group selection", group = "Layer", keys("Mod+G"))]
    Group,
    #[command(label = "Ungroup", group = "Layer", keys("Mod+Shift+G"))]
    Ungroup,
    #[command(label = "Rename layer", group = "Layer", keys("F2"))]
    Rename,
    #[command(label = "Search layers", group = "Layer", keys("Mod+K"))]
    Search,
    #[command(label = "Zoom in", group = "View", keys("Mod+="), repeats)]
    ZoomIn,
    #[command(label = "Zoom out", group = "View", keys("Mod+-"), repeats)]
    ZoomOut,
    #[command(label = "Rulers", group = "View", keys("Mod+R"))]
    Rulers,
}

/// Every [`Sample`] command, bound where a preview shows one and doing nothing.
pub(crate) fn sample_commands() -> telar::CommandTable {
    telar::commands(telar::CommandScope::Within, |_: Sample| {}).into()
}
