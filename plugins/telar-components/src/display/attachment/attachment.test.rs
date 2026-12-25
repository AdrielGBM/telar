use std::cell::Cell;
use std::io;
use std::rc::Rc;
use std::sync::Arc;

use telar::files::{PickedFile, PickedSource, Reply};
use telar::testing::{Scoped, center, press, release, route, scoped};
use telar::{AccessNode, Children, ComponentList, DrawCommand, Role, relayout_if_dirty, signal};

use crate::{
    AttachmentGroupProps, AttachmentProps, AttachmentStatus, attachment, attachment_group,
};

struct Bytes(&'static [u8]);

impl PickedSource for Bytes {
    fn read(&self, reply: Reply<io::Result<Vec<u8>>>) {
        reply(Ok(self.0.to_vec()));
    }
}

fn picked(name: &str, size: u64) -> PickedFile {
    PickedFile::new(name, Some(size), Arc::new(Bytes(&[])))
}

fn mounted(build: impl FnOnce() -> AttachmentProps + 'static) -> Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::backend::set_system_preferences(telar::SystemPreferences::headless());
    telar::set_locale("en".parse().unwrap());
    scoped(move || {
        let item = attachment(build()).unwrap();
        telar::testing::lay_out(item.layout_node(), 360.0, 240.0);
        ComponentList::new(item)
    })
}

fn nodes(tree: &mut Scoped<ComponentList>) -> Vec<AccessNode> {
    relayout_if_dirty();
    telar::inspect::snapshot(&tree.commands())
}

fn says(tree: &mut Scoped<ComponentList>, text: &str) -> bool {
    relayout_if_dirty();
    crate::test_support::find_text(&tree.commands(), text)
}

fn named(nodes: &[AccessNode], role: Role) -> Vec<String> {
    nodes
        .iter()
        .filter(|node| node.role == role)
        .map(|node| node.name.clone())
        .collect()
}

fn click(tree: &mut Scoped<ComponentList>, role: Role, name: &str) {
    let node = nodes(tree)
        .into_iter()
        .find(|node| node.role == role && node.name == name)
        .unwrap_or_else(|| panic!("nothing named {name}"));
    let (x, y) = center(node.rect);
    route(tree, &press(x, y));
    route(tree, &release(x, y));
}

/// Handed a file, an attachment standing alone is a group a reader hears named by the file's name, with its size said under it, and no heading: a file is no part of the page's outline.
#[test]
fn a_file_alone_is_a_group_named_by_its_name_with_its_size_under_it() {
    let mut tree = mounted(|| {
        AttachmentProps::props()
            .file(picked("sales.pdf", 48_200))
            .build()
    });
    let read = nodes(&mut tree);
    assert_eq!(named(&read, Role::NamedGroup), ["sales.pdf"], "{read:?}");
    assert!(
        read.iter()
            .all(|node| !matches!(node.role, Role::Section | Role::Heading(_))),
        "{read:?}"
    );
    assert!(says(&mut tree, "49 KB"));
}

/// What is written by hand takes the place of what the file says.
#[test]
fn a_label_and_a_description_take_the_place_of_the_file_s_own() {
    let mut tree = mounted(|| {
        AttachmentProps::props()
            .file(picked("IMG_2041.jpg", 2_480_000))
            .label("Harbor at dawn")
            .description("Shared by Mira")
            .build()
    });
    let read = nodes(&mut tree);
    assert_eq!(
        named(&read, Role::NamedGroup),
        ["Harbor at dawn"],
        "{read:?}"
    );
    assert!(says(&mut tree, "Shared by Mira"));
    assert!(!says(&mut tree, "2.5 MB"));
}

/// An attachment with neither a file nor a label would have no name, so it is not built.
#[test]
fn an_attachment_with_no_file_and_no_label_is_refused() {
    crate::test_support::fresh_layout_runtime();
    assert!(attachment(AttachmentProps::props().build()).is_err());
}

/// Its remove button is named for the file it removes, and runs `on_remove`.
#[test]
fn the_remove_button_is_named_for_the_file_and_removes_it() {
    let removed = Rc::new(Cell::new(0));
    let counted = Rc::clone(&removed);
    let mut tree = mounted(move || {
        AttachmentProps::props()
            .file(picked("sales.pdf", 48_200))
            .on_remove(move || counted.set(counted.get() + 1))
            .build()
    });
    assert_eq!(named(&nodes(&mut tree), Role::Button), ["Remove sales.pdf"]);
    click(&mut tree, Role::Button, "Remove sales.pdf");
    assert_eq!(removed.get(), 1);
}

/// A failed attachment says why under its name, "Upload failed" unless told, and offers to try again only while it has failed.
#[test]
fn a_failure_says_why_and_offers_a_retry_only_while_it_lasts() {
    let status = signal(AttachmentStatus::Uploading);
    let retried = Rc::new(Cell::new(0));
    let counted = Rc::clone(&retried);
    let mut tree = mounted(move || {
        AttachmentProps::props()
            .file(picked("sales.pdf", 48_200))
            .status(status)
            .on_retry(move || counted.set(counted.get() + 1))
            .on_remove(|| {})
            .build()
    });
    assert!(says(&mut tree, "Uploading…"));
    assert_eq!(named(&nodes(&mut tree), Role::Button), ["Remove sales.pdf"]);
    status.set(AttachmentStatus::Failed);
    assert!(says(&mut tree, "Upload failed"));
    assert_eq!(
        named(&nodes(&mut tree), Role::Button),
        ["Retry sales.pdf", "Remove sales.pdf"]
    );
    click(&mut tree, Role::Button, "Retry sales.pdf");
    assert_eq!(retried.get(), 1);
    status.set(AttachmentStatus::Processing);
    assert!(says(&mut tree, "Processing…"));
    assert_eq!(named(&nodes(&mut tree), Role::Button), ["Remove sales.pdf"]);
    status.set(AttachmentStatus::Done);
    assert!(says(&mut tree, "49 KB"));
}

/// The words of a failure are the caller's where it says why.
#[test]
fn a_failure_says_the_reason_it_is_given() {
    let mut tree = mounted(|| {
        AttachmentProps::props()
            .file(picked("sales.pdf", 48_200))
            .status(AttachmentStatus::Failed)
            .error("Files over 20 MB cannot be sent")
            .build()
    });
    assert!(says(&mut tree, "Files over 20 MB cannot be sent"));
    assert!(!says(&mut tree, "Upload failed"));
}

/// An attachment whose status is bound stands in a status region with no name, so a reader hears it change; one whose status is fixed stands in none.
#[test]
fn a_bound_status_stands_in_a_status_region_and_a_fixed_one_in_none() {
    let mut bound = mounted(|| {
        AttachmentProps::props()
            .file(picked("sales.pdf", 48_200))
            .status(signal(AttachmentStatus::Uploading))
            .build()
    });
    let read = nodes(&mut bound);
    assert_eq!(named(&read, Role::Status), [""], "{read:?}");
    drop(bound);
    let mut fixed = mounted(|| {
        AttachmentProps::props()
            .file(picked("sales.pdf", 48_200))
            .status(AttachmentStatus::Uploading)
            .build()
    });
    let read = nodes(&mut fixed);
    assert!(named(&read, Role::Status).is_empty(), "{read:?}");
}

/// While it uploads, its progress is a bar named for the file at its reading out of 100, and it goes once the upload is done.
#[test]
fn its_progress_is_a_bar_named_for_the_file_while_it_uploads() {
    let status = signal(AttachmentStatus::Uploading);
    let mut tree = mounted(move || {
        AttachmentProps::props()
            .file(picked("sales.pdf", 48_200))
            .status(status)
            .progress(0.4)
            .build()
    });
    let read = nodes(&mut tree);
    let bar = read
        .iter()
        .find(|node| node.role == Role::ProgressBar)
        .unwrap_or_else(|| panic!("no bar in {read:?}"));
    assert_eq!(bar.name, "Uploading sales.pdf");
    assert_eq!(
        match &bar.value {
            Some(telar::Value::Number { reading, .. }) => Some(reading.now().round()),
            _ => None,
        },
        Some(40.0),
        "{bar:?}"
    );
    status.set(AttachmentStatus::Done);
    let read = nodes(&mut tree);
    assert!(
        read.iter().all(|node| node.role != Role::ProgressBar),
        "{read:?}"
    );
}

/// Pressed as a whole, it is one button named by its name and described by what is said under it, its remove button a control of its own.
#[test]
fn pressed_as_a_whole_it_is_a_button_named_by_its_name() {
    let opened = Rc::new(Cell::new(0));
    let counted = Rc::clone(&opened);
    let mut tree = mounted(move || {
        AttachmentProps::props()
            .file(picked("sales.pdf", 48_200))
            .on_press(move |_| counted.set(counted.get() + 1))
            .on_remove(|| {})
            .build()
    });
    let read = nodes(&mut tree);
    assert_eq!(
        named(&read, Role::Button),
        ["sales.pdf", "Remove sales.pdf"],
        "{read:?}"
    );
    let face = read.iter().find(|node| node.name == "sales.pdf").unwrap();
    assert_eq!(face.description.as_deref(), Some("49 KB"));
    assert!(named(&read, Role::NamedGroup).is_empty(), "{read:?}");
    click(&mut tree, Role::Button, "sales.pdf");
    assert_eq!(opened.get(), 1);
}

/// Disabled, its buttons are announced unavailable.
#[test]
fn disabled_its_buttons_are_unavailable() {
    let mut tree = mounted(|| {
        AttachmentProps::props()
            .file(picked("sales.pdf", 48_200))
            .on_remove(|| {})
            .disabled(true)
            .build()
    });
    let read = nodes(&mut tree);
    let remove = read
        .iter()
        .find(|node| node.name == "Remove sales.pdf")
        .unwrap();
    assert!(!remove.enabled, "{remove:?}");
}

/// The words it says are the locale's.
#[test]
fn its_words_follow_the_locale() {
    let mut tree = mounted(|| {
        AttachmentProps::props()
            .file(picked("ventas.pdf", 48_200))
            .status(AttachmentStatus::Failed)
            .on_retry(|| {})
            .on_remove(|| {})
            .build()
    });
    telar::set_locale("es".parse().unwrap());
    assert!(says(&mut tree, "No se pudo subir"));
    assert_eq!(
        named(&nodes(&mut tree), Role::Button),
        ["Reintentar ventas.pdf", "Quitar ventas.pdf"]
    );
}

/// A group is a list named by its label, each attachment an item of it named by its file, in the order they come, and no group of its own.
#[test]
fn a_group_is_a_list_named_by_its_label_with_an_item_for_each_attachment() {
    crate::test_support::fresh_layout_runtime();
    telar::set_locale("en".parse().unwrap());
    let mut tree = scoped(|| {
        let files = Children::new(|| {
            ["brief.pdf", "logo.png", "notes.txt"]
                .into_iter()
                .map(|name| attachment(AttachmentProps::props().file(picked(name, 2_000)).build()))
                .collect()
        });
        let group = attachment_group(
            AttachmentGroupProps::props()
                .label("Attached files")
                .children(files)
                .build(),
        )
        .unwrap();
        telar::testing::lay_out(group.layout_node(), 900.0, 200.0);
        ComponentList::new(group)
    });
    let read = nodes(&mut tree);
    assert_eq!(named(&read, Role::List), ["Attached files"], "{read:?}");
    assert_eq!(
        named(&read, Role::ListItem),
        ["brief.pdf", "logo.png", "notes.txt"],
        "{read:?}"
    );
    assert!(named(&read, Role::NamedGroup).is_empty(), "{read:?}");
}

const FILES: [&str; 5] = [
    "Logo.svg",
    "Poster.png",
    "Brand guidelines.pdf",
    "Version history.csv",
    "Export settings.json",
];

/// How wide a crowded group is laid out, from the left edge of the surface.
const CROWDED_WIDTH: f32 = 320.0;

/// A group holding [`FILES`], too many for its [`CROWDED_WIDTH`] to show at once.
fn crowded_group() -> Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::backend::set_system_preferences(telar::SystemPreferences::headless());
    telar::set_locale("en".parse().unwrap());
    scoped(|| {
        let files = Children::new(|| {
            FILES
                .into_iter()
                .map(|name| attachment(AttachmentProps::props().file(picked(name, 2_000)).build()))
                .collect()
        });
        let group = attachment_group(
            AttachmentGroupProps::props()
                .label("Attached files")
                .children(files)
                .build(),
        )
        .unwrap();
        telar::testing::lay_out(group.layout_node(), CROWDED_WIDTH, 200.0);
        ComponentList::new(group)
    })
}

fn rect_of(tree: &mut Scoped<ComponentList>, role: Role, name: &str) -> telar::Rect {
    nodes(tree)
        .into_iter()
        .find(|node| node.role == role && node.name == name)
        .unwrap_or_else(|| panic!("no {role:?} named {name}"))
        .rect
}

fn in_view(tree: &mut Scoped<ComponentList>, file: &str) -> bool {
    let file = rect_of(tree, Role::ListItem, file);
    file.x >= 0.0 && file.x + file.width <= CROWDED_WIDTH
}

#[test]
fn a_vertical_wheel_slides_a_group_on_toward_its_end() {
    let mut tree = crowded_group();
    assert!(!in_view(&mut tree, "Export settings.json"), "precondition");
    let (x, y) = center(rect_of(&mut tree, Role::ListItem, "Logo.svg"));
    route(
        &mut tree,
        &telar::Event::Scrolled {
            delta: telar::ScrollDelta::Pixels {
                x: 0.0,
                y: -10_000.0,
            },
            x,
            y,
            delivery: telar::Delivery::Direct,
        },
    );
    telar::testing::settle_motion();
    assert!(in_view(&mut tree, "Export settings.json"));
    assert!(!in_view(&mut tree, "Logo.svg"));
}

#[test]
fn a_mouse_drags_a_group_along() {
    let mut tree = crowded_group();
    assert!(in_view(&mut tree, "Logo.svg"), "precondition");
    let (x, y) = center(rect_of(&mut tree, Role::ListItem, "Logo.svg"));
    route(&mut tree, &press(x, y));
    for step in 1..=10 {
        telar::testing::advance_time(std::time::Duration::from_millis(16));
        route(
            &mut tree,
            &telar::testing::moved(x - f64::from(step) * 20.0, y),
        );
    }
    route(&mut tree, &release(x - 200.0, y));
    telar::testing::settle_motion();
    assert!(!in_view(&mut tree, "Logo.svg"));
}

/// Under the `pictures` feature, a picture handed as a file is drawn from what it holds once it is read.
#[cfg(feature = "pictures")]
#[test]
fn a_picture_handed_as_a_file_is_drawn_from_what_it_holds() {
    const PIXEL: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f,
        0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x64,
        0xf8, 0xcf, 0x50, 0x0f, 0x00, 0x03, 0x86, 0x01, 0x80, 0x5a, 0x34, 0x7d, 0x6b, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];
    let images = |tree: &mut Scoped<ComponentList>| {
        relayout_if_dirty();
        tree.commands()
            .iter()
            .filter(|command| matches!(command, DrawCommand::Image { .. }))
            .count()
    };
    let mut tree = mounted(|| {
        AttachmentProps::props()
            .file(PickedFile::new(
                "pixel.png",
                Some(70),
                Arc::new(Bytes(PIXEL)),
            ))
            .build()
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while images(&mut tree) == 0 && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(5));
        telar::backend::drain_tasks();
    }
    assert_eq!(images(&mut tree), 1);
}

/// A file that holds no picture it can read keeps the mark for a picture, and draws none.
#[test]
fn a_picture_that_cannot_be_read_draws_no_thumbnail() {
    let tree = mounted(|| {
        AttachmentProps::props()
            .file(picked("broken.png", 70))
            .build()
    });
    telar::backend::drain_tasks();
    relayout_if_dirty();
    assert!(
        !tree
            .commands()
            .iter()
            .any(|command| matches!(command, DrawCommand::Image { .. }))
    );
}

#[cfg(feature = "pictures")]
struct Held(Vec<u8>);

#[cfg(feature = "pictures")]
impl PickedSource for Held {
    fn read(&self, reply: Reply<io::Result<Vec<u8>>>) {
        reply(Ok(self.0.clone()));
    }
}

#[cfg(feature = "pictures")]
fn photo(width: u32, height: u32) -> PickedFile {
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgb8(image::RgbImage::new(width, height))
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
    PickedFile::new("photo.png", Some(bytes.len() as u64), Arc::new(Held(bytes)))
}

/// The box the thumbnail is drawn into and the pixels it holds, once a read lands that `wanted` accepts.
#[cfg(feature = "pictures")]
fn thumbnail_once(
    tree: &mut Scoped<ComponentList>,
    wanted: impl Fn((u32, u32)) -> bool,
) -> (telar::Rect, (u32, u32)) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        relayout_if_dirty();
        let drawn = tree.commands().iter().find_map(|command| match command {
            DrawCommand::Image { data, rect, .. } => Some((*rect, (data.width(), data.height()))),
            _ => None,
        });
        if let Some(drawn) = drawn.filter(|(_, pixels)| wanted(*pixels)) {
            return drawn;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no thumbnail drawn: {drawn:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
        telar::backend::drain_tasks();
    }
}

/// Holds the fewest pixels that still cover `rect` at `factor`, in the picture's own proportions.
#[cfg(feature = "pictures")]
fn covers_and_no_more(rect: telar::Rect, factor: f32, (width, height): (u32, u32)) {
    let needed = (
        (rect.width * factor).ceil() as u32,
        (rect.height * factor).ceil() as u32,
    );
    assert!(
        width >= needed.0 && height >= needed.1,
        "{width}×{height} covers {needed:?}"
    );
    assert!(
        width == needed.0 || height == needed.1,
        "{width}×{height} is no larger than {needed:?} needs"
    );
}

#[cfg(feature = "pictures")]
#[test]
fn a_picture_handed_as_a_file_holds_only_the_pixels_it_is_drawn_at() {
    let mut tree = mounted(|| {
        telar::backend::set_surface_scale_factor(2.0);
        AttachmentProps::props().file(photo(1600, 1200)).build()
    });
    let (rect, pixels) = thumbnail_once(&mut tree, |_| true);
    covers_and_no_more(rect, 2.0, pixels);
    assert!(
        (pixels.0 * 3).abs_diff(pixels.1 * 4) < 3,
        "the picture keeps its proportions to the pixel: {pixels:?}"
    );
}

#[cfg(feature = "pictures")]
#[test]
fn a_thumbnail_is_read_again_only_for_a_denser_display() {
    let mut tree = mounted(|| AttachmentProps::props().file(photo(1600, 1200)).build());
    let (rect, at_one) = thumbnail_once(&mut tree, |_| true);
    covers_and_no_more(rect, 1.0, at_one);

    telar::backend::set_surface_scale_factor(2.0);
    let (rect, at_two) = thumbnail_once(&mut tree, |pixels| pixels != at_one);
    covers_and_no_more(rect, 2.0, at_two);

    telar::backend::set_surface_scale_factor(1.0);
    telar::backend::drain_tasks();
    let (_, kept) = thumbnail_once(&mut tree, |_| true);
    assert_eq!(
        kept, at_two,
        "back on a 1× display, the sharper picture stays"
    );
}

#[cfg(feature = "pictures")]
#[test]
fn a_tile_reads_its_picture_for_the_band_across_its_top() {
    let mut tree = mounted(|| {
        AttachmentProps::props()
            .file(photo(1600, 1200))
            .orientation(telar::Axis::Vertical)
            .build()
    });
    let (rect, pixels) = thumbnail_once(&mut tree, |_| true);
    assert!(rect.width > rect.height, "a band: {rect:?}");
    covers_and_no_more(rect, 1.0, pixels);
}

#[cfg(feature = "pictures")]
#[test]
fn an_attachment_that_goes_ends_the_read_of_its_picture() {
    struct Unanswered(std::sync::Mutex<Option<Reply<io::Result<Vec<u8>>>>>);
    impl PickedSource for Unanswered {
        fn read(&self, reply: Reply<io::Result<Vec<u8>>>) {
            *self.0.lock().unwrap() = Some(reply);
        }
    }
    let file = PickedFile::new("slow.png", Some(70), Arc::new(Unanswered(None.into())));
    let mut tree = mounted(move || AttachmentProps::props().file(file).build());
    relayout_if_dirty();
    tree.commands();
    assert_eq!(telar::running_tasks().len(), 1);
    drop(tree);
    assert!(telar::running_tasks().is_empty());
}
