//! Authoritative registry of built-in RSX tags and layout attribute keys.
//!
//! These tables are the single source of truth shared between the transpiler's codegen (`view.rs`, `style.rs`) and downstream tooling such as `telar-analyzer` (completions, hover, go-to-definition). Keep them in sync with the `match` arms in [`crate::view`] (`emit_element`) and [`crate::style`] (`layout_prop_call`).

/// Sentinel constructor for the `children` placeholder, which builds no widget of its own: `children props.header` builds the `Children` prop it names where it stands and splices them into the enclosing container.
pub const TAG_PLACEHOLDER: &str = "<placeholder>";

/// Built-in RSX tags paired with the Rust type they build, spelled as that type's canonical constructor.
///
/// Mirrors the tag dispatch in `ViewGen::emit_element`, and `every_tag_the_table_names_builds_the_type_it_promises` holds the two together. Tags that share a type (e.g. `col`/`row`/`grid` -> `Container`) are listed once per spelling so lookups by tag name resolve every alias. Every tag here builds something; `children` and `view`, which place what is written elsewhere, carry `TAG_PLACEHOLDER`.
///
/// The *type* is what a tag promises; the constructor is one spelling of it. Codegen reaches for a sibling where the line calls for one — `text`, `input` and `path` emit `::declaring` when a value is reactive or a style is inherited, which for `text` is essentially always — so this column is what hover shows and what a reader should read as "which widget is this", not a literal prediction of the emitted call.
pub fn builtin_tags() -> &'static [(&'static str, &'static str)] {
    &[
        ("text", "Text::new"),
        ("span", "TextRun::new"),
        ("col", "Container::new"),
        ("row", "Container::new"),
        ("grid", "Container::new"),
        ("box", "StyledContainer::new"),
        ("image", "Image::new"),
        ("input", "Input::new"),
        ("svg", "Svg::new"),
        ("path", "Path::new"),
        ("canvas", "Canvas::new"),
        ("scroll", "LayoutScrollArea::new"),
        ("overlay", "Overlay::new"),
        ("layer", "FixedLayer::new"),
        ("lazy", "Lazy::new"),
        ("mask", "Mask::new"),
        ("outlet", "Movable::outlet"),
        ("children", TAG_PLACEHOLDER),
        ("view", TAG_PLACEHOLDER),
    ]
}

/// What a built-in tag is for, as hover, its docs page and `cargo telar docs` say it; `None` for a tag that is not built in.
pub fn builtin_tag_doc(tag: &str) -> Option<&'static str> {
    Some(match tag {
        "text" => {
            "A paragraph. Quoted, `text \"Layer {$name}\"`, it draws what it says and follows what it reads in `{…}`; `text t!(\"nav.work\")` draws a translation. Written in pieces, its children are the runs of one paragraph: a `span` for each one set apart, and a box or a component standing in the line among them. It wraps to the width it is given, and takes what it does not say of its type, its size, weight and color, from the boxes around it."
        }
        "span" => {
            "A run of a `text` with a style of its own: `text` with `span \"Hold \"`, `span \"Shift\" font_weight:bold` under it is one paragraph, wrapped and read as one. It takes the text properties, a ground to be drawn on, a link and a reading above it, and nothing of a box, since it is laid out as part of its paragraph."
        }
        "col" => {
            "A box that lays out what it holds from top to bottom. `gap` sets what it holds apart, `align` places it across and `justify` along, and one that has `grow` takes the room left. It may be painted and answer the pointer and the keyboard as a `box` does."
        }
        "row" => {
            "A box that lays out what it holds along the line, from the side the writing direction starts at. `gap` sets what it holds apart, `align` places it across and `justify` along, one that has `grow` takes the room left, and `wrap` lets it go on in another line. It may be painted and answer the pointer and the keyboard as a `box` does."
        }
        "grid" => {
            "A box that places what it holds in columns, one after another and in as many rows as they need. `cols` says the columns: how many, their sizes, or as many as fit at a least width. What it holds may take several with `col_span` and `row_span`."
        }
        "box" => {
            "The plain box: an area with a fill, a frame, corners and a shadow, around what it holds from top to bottom. With `on_press`, `role` or `to` it becomes a control or a link, which the keyboard and a reader reach too, and the state styles paint it hovered, pressed, focused and disabled."
        }
        "image" => {
            "A picture made of pixels: a file baked into the application by its quoted path, or one the application decoded or loads as it runs. `alt` says in words what it shows, and `fit` how it is scaled into its box."
        }
        "input" => {
            "The bare field a person types in: the text, its caret and its selection, bound to a signal with `value`, with no frame, no label and no message. A `box` around it draws the frame. The fields of the component library are built on it and bring those with them."
        }
        "svg" => {
            "A vector drawing from an `.svg`, sharp at any size: a file baked into the application by its quoted path, or a value such as an icon. `color` draws the whole of it in one ink."
        }
        "path" => {
            "A shape drawn from path data, `path d:\"M4 12 L20 12\" stroke:$theme.ink`: filled, outlined or both, scaled into its box by `view_box`."
        }
        "canvas" => {
            "An area a closure draws: `paint` is handed the box's own rect and answers what to draw in it, again as the state it reads changes. For a chart, a waveform or a diagram, where no box or path says what is meant; name it with `a11y_label`, since a reader sees nothing of what it draws."
        }
        "scroll" => {
            "A view over content larger than itself, moved by the wheel, a finger, the bars and the keys. It holds one child, a `col` or a `row` as a rule, and needs a size smaller than its content: a `height`, or `grow:1 min_height:0` in a `col`. It may follow the end of what it holds, come to rest at each thing in it, and reopen where it was left."
        }
        "lazy" => {
            "Holds what is not built until the first time its `when` reads true, and from then on only hides and shows it, with its state. For a panel that costs to build and may never be opened. An `if` builds what it holds again each time."
        }
        "mask" => {
            "Shows one thing through the shape of another. It holds two children: first the shape, which is never drawn itself, then what is seen through it, as a gradient through a word."
        }
        "overlay" => {
            "A modal overlay: its content is laid out against the whole surface and drawn over everything, and it takes every press over it and holds Tab inside itself while it is up. `align`/`justify`/`pad` place the content."
        }
        "layer" => {
            "A layer fixed to the surface over the page, out of its flow and its scroll: a bar that stays at the top while the page scrolls under it. Laid out against the whole surface like an `overlay`, so `align`/`justify`/`pad` and its children's sizes place its boxes. Not modal: it takes the pointer only over its own boxes, and its focusables keep their place in the Tab order. Drawn over every box of the page, sticky ones included, and under every overlay."
        }
        "children" => {
            "Places a `Children` prop where it stands: `children props.children` the call site's bare children, `children props.header` the ones it wrote with `slot:\"header\"`, each declared in `Props` as `#[props(default)] pub header: Children`. A `Template` prop is placed with the value it is built from, `children props.row with:node`. Each placement builds them there, so they see the `theme:` and contexts in force around it, and `in:ctx` provides one more. An indented body under it is placed instead where the call handed nothing for that prop."
        }
        "outlet" => {
            "Shows a `Movable`, a subtree built once, where it stands: `outlet panel`, its box laid out by the attributes written on it. The movable is made in `[logic]` of what the call nested, `let panel = Movable::of(props.children)?;`, or named by a slot handed one, `with:panel`. The newest outlet on screen has the subtree, moved there with its state, its scroll and its focus, and the one before it takes it back when that goes."
        }
        "view" => {
            "Places a named view, the subtree of a `[view \"name\"]` section, where it stands: `view name`, with the values its header takes, `view name with:(\"H\", hue)`. Each placement builds its own, as if it were written there."
        }
        _ => return None,
    })
}

/// Whether what a box draws past its edges shows.
const CLIP_ATTRS: &[AttrSpec] = &[
    AttrSpec::free("clip").doc(
        "Cuts a node's output to its laid-out rect: bare, along the corner the box paints, followed as a theme, its `radius:` or a caller's amendment of its paint change it, and square on a node that paints nothing; or a `Clip` shape naming axis, radius and inset, one that names no radius cutting along the painted corner too. A written shape is followed as it reads, and may yield a `Clip`, an `Option<Clip>` or a `bool`, so `clip:$cut` stops and starts cutting without a rebuild.",
    ),
];

/// Whether a box is laid out and shown at all.
const SHOWN_ATTRS: &[AttrSpec] = &[
    AttrSpec::boolean("shown").doc(
        "Whether the node is in flow, re-resolved from what it reads — unlike `display:none`, which could not undo itself. With `presence:` on the same box, hiding it plays its exit first and showing it plays its entrance.",
    ),
];

/// How large a box is, and at the least.
const SIZE_ATTRS: &[AttrSpec] = &[
    AttrSpec::num("width").doc(
        "The width: pixels, a percentage of the parent's, a fraction of the surface (`50sw`), or `content`, the width of what the box holds with nothing wrapped. A `content` width is not stretched by a column that stretches what it holds, and with `aspect` set it is what the ratio makes of a set `height`.",
    ),
    AttrSpec::num("height").doc(
        "The height: pixels, a percentage of the parent's, a fraction of the surface (`50sh`), or `content`, the height of what the box holds. A `content` height is not stretched by a row that stretches what it holds, and with `aspect` set it is what the ratio makes of a set `width`.",
    ),
    AttrSpec::num("min_width").doc(
        "The least the width may be: pixels, a percentage of the parent's width or a fraction of the surface. `content` is a size, not a bound: write it on `width`.",
    ),
    AttrSpec::num("min_height").doc(
        "The least the height may be: pixels, a percentage of the parent's height or a fraction of the surface. `content` is a size, not a bound: write it on `height`.",
    ),
];

/// How large a box is at the most.
const LIMIT_ATTRS: &[AttrSpec] = &[
    AttrSpec::num("max_width").doc(
        "The most the width may be: pixels, a percentage of the parent's width or a fraction of the surface. `content` is a size, not a bound: write it on `width`.",
    ),
    AttrSpec::num("max_height").doc(
        "The most the height may be: pixels, a percentage of the parent's height or a fraction of the surface. `content` is a size, not a bound: write it on `height`.",
    ),
];

/// The side of a box worked out from the other.
const ASPECT_ATTRS: &[AttrSpec] = &[
    AttrSpec::num("aspect").doc(
        "The ratio of the width to the height the box keeps, a number: where only one side is set, the other is worked out through it, so `width:100% aspect:2` is a box half as tall as it is wide, and a `content` side is what the ratio makes of the other.",
    ),
];

/// Where a box stands among those beside it, and what it takes of the room they share.
const PLACEMENT_ATTRS: &[AttrSpec] = &[
    AttrSpec::num("basis").doc(
        "The size a flex item starts from along its parent's axis before it grows or shrinks: a length as `width` takes one, or `content`, the size of what it holds with nothing wrapped.",
    ),
    AttrSpec::num("grow").doc("How much of the room left over along its parent's axis the box takes, against the `grow` of those beside it: `grow:1` on one of them alone takes it all, and on each of them shares it evenly."),
    AttrSpec::num("shrink").doc("How much the box gives up when there is too little room along its parent's axis, against the `shrink` of those beside it: `shrink:0` keeps its size whatever the others do."),
    AttrSpec::keywords_or_expression("align_self", ALIGN_VALUES).doc(
        "Where the box stands across the way its parent lays it out, over the parent's `align:`: `start`, `center`, `end` or `stretch`; or an expression yielding an `AlignItems`, or an `Option` of one whose `None` leaves it to the parent, re-read when what it reads changes.",
    ),
    AttrSpec::num("margin_top").doc("The room kept outside the box past its top edge."),
    AttrSpec::num("margin_bottom").doc("The room kept outside the box past its bottom edge."),
    AttrSpec::num("margin_start").doc("The room kept outside the box past its start edge, the left reading left to right."),
    AttrSpec::num("margin_end").doc("The room kept outside the box past its end edge, the right reading left to right."),
    AttrSpec::num("inset_start").doc("How far an `absolute` box stands from the start edge of the box holding it, or a `sticky` one keeps from that edge of the view: the left one reading left to right."),
    AttrSpec::num("inset_end").doc("How far an `absolute` box stands from the end edge of the box holding it, or a `sticky` one keeps from that edge of the view: the right one reading left to right."),
    AttrSpec::num("inset_top").doc("How far an `absolute` box stands from the top edge of the box holding it, or a `sticky` one keeps from that edge of the view."),
    AttrSpec::num("inset_bottom").doc("How far an `absolute` box stands from the bottom edge of the box holding it, or a `sticky` one keeps from that edge of the view."),
    AttrSpec::keywords_or_expression("absolute", ABSOLUTE_VALUES).doc(
        "Takes the box out of the flow, pinned by the insets it names; `absolute:fill` is the four of them at zero, and `absolute:(…)` takes it out only while what it reads is true.",
    ),
    AttrSpec::boolean("sticky").doc(
        "Stays in the flow but sticks to the edges its insets name while the nearest scroll viewport scrolls, never leaving its parent. `sticky inset_top:0` pins a header; `sticky:$pinned` follows state, and switched off the box is an ordinary one in the flow whose insets wait for it to stick again.",
    ),
];

/// The room a box keeps between its edges and what it holds.
const PADDING_ATTRS: &[AttrSpec] = &[
    AttrSpec::num("pad").doc(
        "The room the box keeps between each of its edges and what it holds. A `scroll`'s scrolls with its content, so the room before it scrolls away and the room after it is there once the view reaches the end, on every edge.",
    ),
    AttrSpec::num("pad_x").doc("Padding on the start and the end edges alone, over `pad`."),
    AttrSpec::num("pad_y").doc("Padding on the top and the bottom edges alone, over `pad`."),
    AttrSpec::num("pad_start").doc("Padding on the edge the writing direction starts from alone, the left reading left to right."),
    AttrSpec::num("pad_end").doc("Padding on the edge the writing direction runs toward alone, the right reading left to right."),
    AttrSpec::num("pad_top").doc(
        "Padding on the top edge alone. A key naming fewer edges wins over one naming more, whatever their order: `pad:8 pad_top:0` and `pad_top:0 pad:8` are the same box.",
    ),
    AttrSpec::num("pad_bottom").doc(
        "Padding on the bottom edge alone. A key naming fewer edges wins over one naming more, whatever their order.",
    ),
];

/// Where a box places what it holds, along and across the way it lays it out.
const ALIGNMENT_ATTRS: &[AttrSpec] = &[
    AttrSpec::keywords_or_expression("align", ALIGN_VALUES).doc(
        "Where the box places what it holds across the way it lays it out: `start`, `center`, `end` or `stretch`; or an expression yielding an `AlignItems`, re-read when what it reads changes.",
    ),
    AttrSpec::keywords_or_expression("justify", JUSTIFY_VALUES).doc(
        "Where the box places what it holds along the way it lays it out, and how it spreads the room left; or an expression yielding a `JustifyContent`, re-read when what it reads changes.",
    ),
];

/// Which way a box lays out what it holds.
const AXIS_ATTRS: &[AttrSpec] = &[
    AttrSpec::keywords_or_expression("axis", AXIS_VALUES).doc(
        "Which way the box lays out what it holds, over what its tag says: `row`, following the writing direction, `row_reverse`, reversed in both, or `col`; or an expression yielding an `Axis`, re-read when what it reads changes, so `axis:(props.orientation)` lays a component's children the way its caller chose.",
    ),
];

/// How large a box is and where its sides are, along the way it lays out what it holds and across it.
const ORIENTED_ATTRS: &[AttrSpec] = &[
    AttrSpec::num("main_size").doc(
        "How long the box is along its own `axis:`: the width of a `row`, the height of a `col`, so `axis:(props.orientation) main_size:200 cross_size:4` is one line of markup for a track lying either way. It and the other sides named by an axis stand over the same side named outright, and take the lengths `width` does.",
    ),
    AttrSpec::num("cross_size").doc(
        "How thick the box is across its own `axis:`: the height of a `row`, the width of a `col`.",
    ),
    AttrSpec::num("min_main_size").doc("The least `main_size` may be."),
    AttrSpec::num("min_cross_size").doc("The least `cross_size` may be."),
    AttrSpec::num("max_main_size").doc("The most `main_size` may be."),
    AttrSpec::num("max_cross_size").doc("The most `cross_size` may be."),
    AttrSpec::num("inset_main_start").doc(
        "Inset from the edge the box's own `axis:` starts from: `inset_start` on a `row`, which follows the writing direction, and `inset_top` on a `col`.",
    ),
    AttrSpec::num("inset_main_end").doc(
        "Inset from the edge the box's own `axis:` runs toward: `inset_end` on a `row`, `inset_bottom` on a `col`.",
    ),
    AttrSpec::num("inset_cross_start").doc(
        "Inset from the first edge across the box's own `axis:`: `inset_top` on a `row`, `inset_start` on a `col`.",
    ),
    AttrSpec::num("inset_cross_end").doc(
        "Inset from the second edge across the box's own `axis:`: `inset_bottom` on a `row`, `inset_end` on a `col`.",
    ),
    AttrSpec::num("pad_main").doc(
        "Padding at both ends of the box's own `axis:`: `pad_x` on a `row`, `pad_y` on a `col`.",
    ),
    AttrSpec::num("pad_cross").doc(
        "Padding on both sides of the box's own `axis:`: `pad_y` on a `row`, `pad_x` on a `col`.",
    ),
    AttrSpec::num("pad_main_start").doc(
        "Padding before what the box lays out along its own `axis:`: `pad_start` on a `row`, `pad_top` on a `col`, over `pad_main` whatever their order.",
    ),
    AttrSpec::num("pad_main_end").doc(
        "Padding after what the box lays out along its own `axis:`: `pad_end` on a `row`, `pad_bottom` on a `col`, over `pad_main` whatever their order.",
    ),
];

/// The room a box keeps between the boxes it holds.
const GAP_ATTRS: &[AttrSpec] = &[
    AttrSpec::num("gap").doc("The room between the boxes it holds, across and down, with none before the first or after the last."),
    AttrSpec::num("gap_x").doc("The room between the boxes it holds across alone, over `gap`: between the columns of a `grid`."),
    AttrSpec::num("gap_y").doc("The room between the boxes it holds down alone, over `gap`: between the lines of a `row` that wraps."),
];

/// Whether a line of boxes that runs out of room goes on in another.
const WRAP_ATTRS: &[AttrSpec] = &[AttrSpec::boolean("wrap").doc(
    "Lets a line of boxes that runs out of room go on in another: bare, or only while `wrap:(…)` reads true.",
)];

/// One thing the layout attributes say, and so what a tag must have for them to mean anything on it: each tag declares the parts it has ([`layout_parts`]), and takes the attributes of those and of no other.
///
/// Mirrors the recognized `match` arms in `style::layout_prop_call` that map to `LayoutStyle` builder calls, excluding the grid keys (`cols` on a `grid`, `col_span` and `row_span` on a box a grid can hold) and `contents`, which only those tags carry. Each key has one name; a name it once had is refused with the one to write ([`former_key`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LayoutPart {
    Clip,
    Shown,
    Size,
    Limit,
    Aspect,
    Placement,
    Padding,
    Alignment,
    Axis,
    Oriented,
    Gap,
    Wrap,
}

impl LayoutPart {
    const ALL: [Self; 12] = [
        Self::Clip,
        Self::Shown,
        Self::Size,
        Self::Limit,
        Self::Aspect,
        Self::Placement,
        Self::Padding,
        Self::Alignment,
        Self::Axis,
        Self::Oriented,
        Self::Gap,
        Self::Wrap,
    ];

    const fn attrs(self) -> &'static [AttrSpec] {
        match self {
            Self::Clip => CLIP_ATTRS,
            Self::Shown => SHOWN_ATTRS,
            Self::Size => SIZE_ATTRS,
            Self::Limit => LIMIT_ATTRS,
            Self::Aspect => ASPECT_ATTRS,
            Self::Placement => PLACEMENT_ATTRS,
            Self::Padding => PADDING_ATTRS,
            Self::Alignment => ALIGNMENT_ATTRS,
            Self::Axis => AXIS_ATTRS,
            Self::Oriented => ORIENTED_ATTRS,
            Self::Gap => GAP_ATTRS,
            Self::Wrap => WRAP_ATTRS,
        }
    }
}

/// What of a layout `tag` has, which decides the layout attributes it takes: a paragraph or a drawing is a box of its own with nothing inside to keep from its edges or to place, an `image` keeps its picture from its edges, a `scroll` or a `mask` holds one content it places nothing of, and an `overlay` is as large as the surface, with nothing beside it. Nothing for a tag that is not laid out by itself.
fn layout_parts(tag: &str) -> &'static [LayoutPart] {
    use LayoutPart::{
        Alignment, Aspect, Axis, Clip, Gap, Limit, Oriented, Padding, Placement, Shown, Size, Wrap,
    };
    match tag {
        "box" | "row" | "col" => &[
            Clip, Shown, Size, Limit, Aspect, Placement, Padding, Alignment, Axis, Oriented, Gap,
            Wrap,
        ],
        "lazy" => &[
            Clip, Size, Limit, Aspect, Placement, Padding, Alignment, Axis, Oriented, Gap, Wrap,
        ],
        "grid" => &[
            Clip, Shown, Size, Limit, Aspect, Placement, Padding, Alignment, Gap,
        ],
        "mask" => &[Clip, Shown, Size, Limit, Aspect, Placement, Padding],
        "outlet" => &[
            Clip, Shown, Size, Limit, Aspect, Placement, Padding, Alignment, Axis, Oriented,
        ],
        "scroll" => &[Shown, Size, Limit, Aspect, Placement, Padding],
        "overlay" | "layer" => &[Shown, Limit, Padding, Alignment, Axis, Gap, Wrap],
        "text" | "path" | "canvas" | "svg" => &[Clip, Shown, Size, Limit, Aspect, Placement],
        "image" => &[Shown, Size, Limit, Aspect, Placement, Padding],
        "input" => &[Shown, Size, Limit, Aspect, Placement],
        _ => &[],
    }
}

/// The part of a layout a box has with `contents`, which gives up its own: whether what it holds is laid out at all.
const CONTENTS_PARTS: &[LayoutPart] = &[LayoutPart::Shown];

/// Why a box written with `contents` has nothing `key` could say anything of, and where to write it instead; `None` where it takes it.
pub(crate) fn idle_with_contents_error(key: &str) -> Option<String> {
    let says_of_a_box = key == "anchored"
        || GRID_ITEM_ATTRS.iter().any(|spec| spec.key == key)
        || layout_attrs().any(|spec| spec.key == key);
    let kept = CONTENTS_PARTS
        .iter()
        .any(|part| part.attrs().iter().any(|spec| spec.key == key));
    (says_of_a_box && !kept).then(|| {
        format!(
            "`{key}` says nothing on a box with `contents`, which takes no part in layout: write it on the box around it, which lays out what it holds"
        )
    })
}

fn layout_attrs() -> impl Iterator<Item = AttrSpec> {
    LayoutPart::ALL
        .into_iter()
        .flat_map(|part| part.attrs().iter().copied())
}

/// Whether `key` is a layout attribute: one that says how large a box is, where it stands or how it places what it holds, wherever a tag takes it.
pub fn is_layout_attr(key: &str) -> bool {
    layout_attrs().any(|spec| spec.key == key)
        || !matches!(
            crate::style::layout_prop_call(key, "1", crate::theme_access::ThemeAccess::Handle),
            crate::style::PropCall::Other
        )
}

/// Why `tag`, laid out as a box of its own, has nothing the layout attribute `key` could say anything of, and where to write it instead; `None` where `key` is no layout attribute, or `tag` takes it or is not laid out by itself.
pub(crate) fn idle_layout_attr_error(tag: &str, key: &str) -> Option<String> {
    let parts = layout_parts(tag);
    let part = LayoutPart::ALL
        .into_iter()
        .find(|part| part.attrs().iter().any(|spec| spec.key == key))?;
    if parts.is_empty() || parts.contains(&part) {
        return None;
    }
    let why = match part {
        LayoutPart::Clip if tag == "overlay" || tag == "layer" => format!(
            "`{key}` cuts what a box draws past its edges, and `{tag}` is as large as the surface: write it on the box inside"
        ),
        LayoutPart::Clip => format!(
            "`{key}` cuts what a box draws past its edges, and `{tag}` draws nothing past them"
        ),
        LayoutPart::Shown => {
            format!("`{key}:` does nothing on `{tag}`, whose `when:` says whether it shows")
        }
        LayoutPart::Size | LayoutPart::Limit | LayoutPart::Aspect => format!(
            "`{key}:` sizes a box, and `{tag}` is as large as the surface: write it on the box inside"
        ),
        LayoutPart::Placement => format!(
            "`{key}:` places a box among those beside it, and `{tag}` stands against the whole surface with none: place what it holds with `align`, `justify` and `pad`, or write it on the box inside"
        ),
        LayoutPart::Padding => format!(
            "`{key}:` keeps room around what a box holds, and `{tag}` holds nothing: write it on a `box` around it, or a `margin` on it to keep what is beside it away"
        ),
        LayoutPart::Oriented if tag == "overlay" || tag == "layer" => format!(
            "`{key}:` sizes or places a box by its own axis, and `{tag}` is as large as the surface: write it on the box inside"
        ),
        LayoutPart::Oriented => format!(
            "`{key}:` is read by the `axis:` a box lays out what it holds along, and `{tag}` has none: name the side itself, as `width:` or `inset_top:` do, or write it on a `row` or a `col`"
        ),
        LayoutPart::Axis | LayoutPart::Wrap if tag == "grid" => format!(
            "`{key}:` lays boxes out in a line, and a `grid` places what it holds in its `cols:`: write it on a `row` or a `col`"
        ),
        _ if tag == "outlet" => format!(
            "`{key}:` says how the boxes a box holds stand beside each other, and an `outlet` shows one subtree with nothing beside it: write it on the box around it, or on the one inside the subtree"
        ),
        _ if matches!(tag, "scroll" | "mask") => format!(
            "`{key}:` says how a box places the boxes it holds, and `{tag}` holds one content and places nothing in it: write it on the `col` or the `row` inside it"
        ),
        _ => format!(
            "`{key}:` says how a box places the boxes it holds, and `{tag}` holds none: write it on the box around it"
        ),
    };
    Some(why)
}

/// `silent:` — keeps what changes inside a box from being announced.
pub const SILENT_ATTR: &str = "silent";

/// What any built-in tag may say about itself: to assistive technology (see [`A11Y_VALUES`]), and as a place on the page a link reaches.
const ACCESSIBILITY_ATTRS: &[AttrSpec] = &[
    AttrSpec::free(A11Y_LABEL_ATTR).doc(
        "The name assistive technology reads for the box: a quoted string (interpolating `{…}` as text does), `t!(…)`, or an expression reading `$state`. On a box with no role of its own it replaces what the box draws, so a counter showing \"3\" named \"3 unread comments\" is read as its name alone, while a control inside keeps its own name and stays reachable; a box with a role of its own (a dialog, a list) holds what it draws under the name. A drawing (`svg`, `path`, `canvas`) is one picture under it, the words a `canvas` paints included, and needs one, or `a11y:hidden` where it only decorates: the accessibility check reports one with neither as an unnamed picture. An `image` is named by its `alt:` instead. `label` is always a component's visible text, never this.",
    ),
    AttrSpec::free(LANG_ATTR).doc(
        "The language of the box and everything under it, as a BCP 47 tag (`\"ja\"`, `\"es-CL\"`); the nearest one wins. It decides how the text is shaped, broken and cased, and what language a reader speaks it in.",
    ),
    AttrSpec::keywords_or_expression("a11y", A11Y_VALUES).doc(
        "`a11y:hidden` takes the box and everything under it out of what assistive technology is told; it is still drawn and still answers the pointer. `a11y:decorative` does for as long as the box goes by no name, for artwork that only decorates unless whoever places it names it. An expression yielding an `Option<A11y>` is followed as it reads, `None` telling a reader of the box: `a11y:((!$editing).then_some(A11y::Hidden))` on words a field takes the place of.",
    ),
    AttrSpec::flag("color_content").doc(
        "Says the colors of the box and of everything under it are what it shows, as a swatch or the area a color is picked on: a document keeps them when the reader's browser puts its own palette in place of the page's.",
    ),
    AttrSpec::boolean(SILENT_ATTR).doc(
        "While it reads true, changes inside the box are not announced, though it is in a `log` or another live region: `silent:$writing` on an answer still being written, which a reader would otherwise hear piece by piece. What it holds is still read where it stands, and a live region inside it still speaks. `aria-live=\"off\"` in a document.",
    ),
    AttrSpec::free("role_description").doc(
        "What a reader calls the kind of box it is, in place of the word its role carries, for a box whose role says too little of it: `role:section role_description:\"carousel\"`, a region heard as a carousel, or a group heard as one of its slides. A quoted string, `t!(…)`, or an expression reading `$state`, so the word follows the locale; it names no box, which its `a11y_label:` still does. `aria-roledescription` in a document.",
    ),
    AttrSpec::free("page_anchor").doc(
        "Names the box as a place on the page that `to:page_anchor(\"name\")` reaches: a quoted string, `t!(…)`, or an expression reading `$state`. Following it reveals the box at the top of its scroll and adds a history entry; a document gives the element that `id`, so `#name` in the address opens there. `use_page_anchor_at(line)` reads which place is under a line across the page's view, for marking the `current:` link.",
    ),
    AttrSpec::free("theme").doc(
        "Provides a theme to the box and everything under it, any number of children: a theme value, or a `ScopedTheme` to switch it later. A value worked out rather than named is followed as it reads, re-running only the readers under it.",
    ),
    AttrSpec::written("track_view_progress").doc(
        "Writes how far the box is through its passage through the view of the scroll it sits in into a signal of `f32`, `0.0..=1.0`, named bare: `track_view_progress:p`. The range is `view_range:`, `cover` by default.",
    ),
    AttrSpec::keywords("view_range", VIEW_RANGE_VALUES).doc(
        "Which stretch of the passage `track_view_progress:` runs over: `cover` (entering to leaving), `contain` (wholly in view, or filling it), `entry` or `exit`.",
    ),
];

/// `dir:` — the direction a box and everything under it is laid out and read in, paired with the `Direction` variant it names, or `auto`, the texts under it each reading in their own.
pub const DIR_VALUES: &[(&str, &str)] = &[("ltr", "Ltr"), ("rtl", "Rtl"), ("auto", AUTO_DIR)];

/// What `dir:auto` stands for among [`DIR_VALUES`]: no `Direction`, the texts under the box each reading in the direction of their own first strong letter.
pub const AUTO_DIR: &str = "Auto";

/// `dir:` on a `box`, `row`, `col` or `grid`.
const DIR: AttrSpec = AttrSpec::keywords_or_expression("dir", DIR_VALUES).doc(
    "The direction the box and everything under it is laid out and read in, in place of the surface's: `ltr` or `rtl`, or an expression yielding a `Direction` (or an `Option<Direction>`, `None` saying none of its own), re-read when what it reads changes, as a date laid out the way its locale writes one in numbers is. Code, a number or a phone field keeps `dir:ltr` inside a right-to-left page: its rows run left to right, `start` and `end` name its left and right, the arrow keys walk it that way and a reader is told it reads left to right, while everything around it keeps the surface's direction. `auto` instead reads each `text` under the box in the direction its own first strong letter is written in, and one with no such letter in the direction around it, as a document's `dir=\"auto\"` reads a field, while the box's rows, edges and keys keep the direction around it: fixed text beside a field, `https://`, stays left to right on a right-to-left page. The nearest one wins.",
);

/// Whether the text of a `text`, `box`, `row`, `col`, `grid` or `scroll` and of everything inside it is one block a person selects and copies.
pub const SELECTABLE_ATTR: &str = "selectable";

const SELECTABLE: AttrSpec = AttrSpec::boolean(SELECTABLE_ATTR).doc(
    "Makes the text of the box and of everything inside it one block a person selects and copies: dragged across with the mouse from one paragraph to the next, a word taken by a double-click and a paragraph by a triple-click, a word by a finger held on it, stretched with Shift and the caret keys once something is selected, all of the block taken with the primary modifier and A and copied with the primary modifier and C, drawn behind in the theme's `selection`. A document uses its own selection there. Text outside every block is not selected, a block inside another is part of it, and the text of a control inside one stays the control's. A stroke that selects some of it, or lets go of what was selected in it, presses and drags no box around it, and a mouse drags none by it; a click that selects nothing is still the box's. `selectable:false` leaves the text of a box out of the block around it, as the numbers beside the lines of code are: a selection passes over it, no copy takes it and the pointer shows no text cursor there. The nearest box that says either wins, and `selectable:(…)` is re-read as what it reads changes.",
);

/// What a box copies in place of what it shows.
pub const COPIES_ATTR: &str = "copies";

const COPIES: AttrSpec = AttrSpec::free(COPIES_ATTR).doc(
    "What the box copies in place of what it shows, where the block it is in is `selectable`: a quoted string (interpolating `{…}` as text does), `t!(…)`, or an expression reading `$state`. A mention copies the name it stands for, a picture its words. A selection takes the box whole or not at all, and a control that says it is copied, where one that does not is passed over.",
);

/// What the words of a box are in the formatted version of a copy.
pub const COPIED_AS_ATTR: &str = "copied_as";

const COPIED_AS: AttrSpec = AttrSpec::free(COPIED_AS_ATTR).doc(
    "What the words of the box are in the formatted version of a copy, where the block it is in is `selectable` and the box's `role` does not say it: an expression yielding a `CopiedAs` (or an `Option<CopiedAs>`, `None` saying nothing), `CopiedAs::Code` for lines of code, `CopiedAs::Quote`, `CopiedAs::NumberedList { first: 1 }` for a `role:list` whose items are numbered, or `CopiedAs::Link(…)` for a box that goes nowhere by itself and stands for words that do. A heading, a list, a table and their parts say it by their roles, and words that are strong, emphasized, struck through, set as code or linked say it by their style. The plain text of the copy is the same whatever it says.",
);

/// Whether a box among the words of a `text` stays on the line of the word before it.
pub const KEPT_WITH_WORD_ATTR: &str = "kept_with_word";

const KEPT_WITH_WORD: AttrSpec = AttrSpec::boolean(KEPT_WITH_WORD_ATTR).doc(
    "Keeps the box, set among the words of a `text`, on the line of the word it touches before it, bare or only while `kept_with_word:(…)` reads true: the number of a footnote, a citation, the mark after a link. Where it does not fit, the word moves to the next line with it. A space between the two still parts them, and a box that is not among words is laid out as before.",
);

/// `autofocus` on a box, an `input` or a component call.
const AUTOFOCUS: AttrSpec = AttrSpec::free(telar_project::call_keys::AUTOFOCUS).doc(
    "Lands the keyboard here when a layer around it hands the keyboard in as it opens, a `dialog`, a `drawer` or a `popover`, over where the layer would start it: on the box itself where it `takes_focus`, otherwise on the first control inside, or where what it marks starts the keyboard itself, as a `date_picker` does on its day. Bare it always does; `autofocus:(…)` only while what it reads is true as the keyboard is handed in. A box so marked inside another wins over it, and the first in reading order among the rest: a dialog's least destructive answer, the field a form is begun from. On a page nothing hands the keyboard in, so it stays where it is. `autofocus:fallback` marks the same place at a lower rank: where the keyboard starts when no box inside the layer is marked with the plain `autofocus`, its first control taken over the ones before it, the first such box in reading order that holds one winning. Where such boxes hold none, the keyboard goes to the first box inside the region marked `takes_focus`, and where no box is so marked to the region's first control; to the other of the two where the first is not there.",
);

/// `prefetch:` beside the `to:` of a box or a `span`.
const PREFETCH: AttrSpec = AttrSpec::free("prefetch").doc(
    "Whether what the page of the link will read is asked for before the link is followed, as the mouse rests on it, as it takes the keyboard and as a finger presses it: `prefetch:false` for a page that costs more than the head start is worth, or an expression, read each time a person comes to the link. A link does unless this reads false, where the route stack says with `Navigator::prefetching` what its pages read. Needs the `to:` that makes it a link.",
);

/// `presence:` on a `box`, `row`, `col` or `grid`.
const PRESENCE: AttrSpec = AttrSpec::keywords_or_expression("presence", PRESENCE_VALUES).doc(
    "How the box arrives and leaves as the `if`, `match` or `for` branch it is built in is shown and taken out, and as a `shown:` on the same box shows and hides it: `fade`, or an expression yielding a `Transition`, `presence:(Transition::slide(ScaffoldPlace::Bottom, 8.0, tween(Duration::from_millis(150), Easing::EaseOut)))`, or an `Option` of one, whose `None` declares none. Taken out or hidden, the box stays drawn, and in flow, until it has played its exit, taking no pointer, passed by Tab and told to no reader, and an `overlay` in it gives the keyboard back and lets go of the page at once; shown again before that, it turns back. A box drawn with the view itself starts settled, and reduced motion plays both halves at once.",
).built_with(BUILD_ANOTHER);

/// `snap_x:` and `snap_y:` on a `scroll` — which part of each item comes to rest at that part of the view, paired with the `Align` variant it names.
pub const SNAP_VALUES: &[(&str, &str)] =
    &[("start", "Start"), ("center", "Center"), ("end", "End")];

/// `open_at:` on a `scroll` — where its view opens, paired with the `OpenAt` it names; anything else is an expression naming an anchor.
pub const OPEN_AT_VALUES: &[(&str, &str)] = &[
    ("start", "::telar::OpenAt::Start"),
    ("end", "::telar::OpenAt::End"),
];

/// `view_range:` — the stretch of a box's passage through the view, paired with the `ViewRange` variant it names.
pub const VIEW_RANGE_VALUES: &[(&str, &str)] = &[
    ("cover", "Cover"),
    ("contain", "Contain"),
    ("entry", "Entry"),
    ("exit", "Exit"),
];

/// `a11y:` — how assistive technology treats the box, paired with the variant of `A11y` it is.
pub const A11Y_VALUES: &[(&str, &str)] = &[
    ("hidden", "A11y::Hidden"),
    ("decorative", "A11y::Decorative"),
];

/// The key naming what assistive technology reads, on a built-in tag and a component call alike.
pub const A11Y_LABEL_ATTR: &str = telar_project::call_keys::A11Y_LABEL;

/// The key naming the language a box is written in, on a built-in tag and a component call alike: it decides how the text is shaped and broken, not only what a reader is told, so a component may not declare a prop of that name.
pub const LANG_ATTR: &str = telar_project::call_keys::LANG;

/// The key a `row`, `col`, `grid` or `box` names the value it is painted from with, written out as the paint attributes it stands for (`view::look`).
pub const LOOK_ATTR: &str = "look";

/// How a component call once said its language, refused with the spelling that replaced it: see [`former_lang_error`].
pub(crate) const FORMER_LANG_ATTR: &str = telar_project::call_keys::FORMER_LANG;

/// Why `a11y_lang:` on `tag` names nothing.
pub(crate) fn former_lang_error(tag: &str) -> String {
    format!(
        "`{FORMER_LANG_ATTR}:` on `{tag}` is spelled `{LANG_ATTR}:`, as on every tag: the language decides how the text is shaped and broken, not only what a reader is told"
    )
}

/// Keys once written under another name, each paired with the one name it has now; the placement keys' are [`telar_project::call_keys::former_placement_key`]'s.
const FORMER_KEYS: &[(&str, &str)] = &[
    ("padding", "pad"),
    ("padding_x", "pad_x"),
    ("padding_y", "pad_y"),
    ("padding_start", "pad_start"),
    ("padding_end", "pad_end"),
    ("padding_top", "pad_top"),
    ("padding_bottom", "pad_bottom"),
    ("span", "col_span"),
    ("lines", "max_lines"),
    ("loading", "skeleton"),
    ("anchor", "page_anchor"),
    ("stroke", "stroke_width"),
    ("stroke_top", "stroke_width_top"),
    ("stroke_right", "stroke_width_right"),
    ("stroke_bottom", "stroke_width_bottom"),
    ("stroke_left", "stroke_width_left"),
    ("stroke_x", "stroke_width_x"),
    ("stroke_y", "stroke_width_y"),
    ("stroke_start", "stroke_width_start"),
    ("stroke_end", "stroke_width_end"),
    ("hit_outset_left", "hit_outset_start"),
    ("hit_outset_right", "hit_outset_end"),
    ("arrival_margin_left", "arrival_margin_start"),
    ("arrival_margin_right", "arrival_margin_end"),
    ("focus_id", "track_focus_id"),
    ("node_id", "track_node_id"),
    ("engaged", "track_engaged"),
    ("revealed", "track_revealed"),
    ("view_progress", "track_view_progress"),
    ("snap_count", "track_snap_count"),
    ("in_view", "track_page_anchors"),
    ("on_alt_press", "on_non_primary_press"),
    ("stepped", "on_step"),
    ("assigned", "on_assign"),
    ("scrubbed", "on_scrub"),
    ("undrawn", "content_hidden"),
];

/// The key to write where `key` is a name one once had, or `None` when it never was.
pub(crate) fn former_key(key: &str) -> Option<&'static str> {
    FORMER_KEYS
        .iter()
        .find(|(former, _)| *former == key)
        .map(|(_, now)| *now)
        .or_else(|| telar_project::call_keys::former_placement_key(key))
}

/// Built-in tags once written under another name, each paired with the one name it has now.
const FORMER_TAGS: &[(&str, &str)] = &[("img", "image")];

/// What a view still writing the built-in tag `tag` under a name it once had is told, or `None` when it never was one.
pub(crate) fn former_builtin_tag(tag: &str) -> Option<telar_project::FormerTag> {
    FORMER_TAGS
        .iter()
        .find(|(former, _)| *former == tag)
        .map(|(_, now)| telar_project::FormerTag::Written(now.to_string()))
}

/// Why `former:` names nothing, where `now:` is what it is called.
pub(crate) fn former_key_error(former: &str, now: &str) -> String {
    format!("`{former}:` is spelled `{now}:`: a key has one name")
}

/// The key a child of a component call names the `Children` or `Template` prop it is handed through with.
pub const SLOT_ATTR: &str = telar_project::call_keys::SLOT;

/// The key a child of a component call says with whether it is handed to the component at all.
pub const HANDED_ATTR: &str = telar_project::call_keys::HANDED;

/// The key a child of a component call names the value it is built from with, where the prop it is handed through is a `Template`; on a `children` placeholder, the value the template it places is built with.
pub const WITH_ATTR: &str = telar_project::call_keys::WITH;

/// The keys a `box`, `row`, `col` or `grid` paints a state of its own with. On a component call they name nothing: a component's states are its own.
pub const STATE_STYLE_KEYS: &[&str] = telar_project::call_keys::STATE_STYLE_KEYS;

/// A `<part>_style:` key on a component call: the key is the callee's, so no table lists it, and this answers for every one.
const PART_STYLE: AttrSpec = AttrSpec::free("<part>_style").doc(
    "Hands classes to the part of the component this names, through its `<part>_style` prop: `header_style:@flat`, or `header_style:(@flat @dense)` for several, the later winning. Only `fill`, `stroke`, `stroke_width` and `radius` reach a part, amending the paint the component worked out for it in every state.",
);

/// Whether `key` on a component call names a part's surface, `<part>_style`, rather than a state a box paints.
pub(crate) fn is_part_style_key(key: &str) -> bool {
    !STATE_STYLE_KEYS.contains(&key)
        && key
            .strip_suffix("_style")
            .is_some_and(|part| !part.is_empty())
}

/// `slot:` on any child of a component call, whatever its own tag: the call routes it, so neither the child nor the callee lists it.
const SLOT: AttrSpec = AttrSpec::free(SLOT_ATTR).doc(
    "Hands this child to the component through the `Children` or `Template` prop it names, `slot:\"header\"` through `header`, where a child without one goes through `children`. The callee places it with `children props.header`.",
);

/// `handed:` on any child of a component call, whatever its own tag: the call settles it, so neither the child nor the callee lists it.
const HANDED: AttrSpec = AttrSpec::free(HANDED_ATTR).doc(
    "Whether this child is handed to the component at all, settled once as the call is built, so it reads no `$state`: a slot none of whose children is handed counts as one the call left out, and the component draws what it draws without it, where an `if` around the child hands a slot that may build nothing. `button slot:\"trailing\" label:\"Clear\" handed:clearable`.",
);

/// `with:` on any child of a component call, whatever its own tag: the call builds the child from the value it names, so neither the child nor the callee lists it.
const WITH: AttrSpec = AttrSpec::free(WITH_ATTR).doc(
    "Names the value this child is built from, where the prop it is handed through is a `Template`: the component builds the child once for each value it hands the template, `row slot:\"row\" with:node` building each row from its `node`, which the child and everything in it read by that name. A pattern binds its parts, `with:(Shelf { title, .. })`. Every child handed through the same prop names the same binding.",
);

/// What a component call may say about the item the component returns, beside its props, spelled as on a built-in tag.
const COMPONENT_INSTANCE_ATTRS: &[AttrSpec] = &[
    AttrSpec::free(A11Y_LABEL_ATTR).doc(
        "The name assistive technology reads for the item the component returns, over whatever it is named by: a quoted string (interpolating `{…}` as text does), `t!(…)`, or an expression reading `$state`. On an item with no role of its own it replaces what the item draws, so `tag label:\"3\" a11y_label:\"3 unread comments\"` is read as its name alone, while a control inside keeps its own name and stays reachable; an item with a role of its own (a dialog, a list) holds what it draws under the name. `label` stays the component's own prop.",
    ),
    AttrSpec::free(LANG_ATTR).doc(
        "The language of the item the component returns and everything under it, as a BCP 47 tag (`\"ja\"`, `\"es-CL\"`); the nearest one wins. It decides how the text is shaped, broken and cased, and what language a reader speaks it in, so it is never a component's own prop.",
    ),
    AttrSpec::keywords_or_expression(telar_project::call_keys::A11Y, A11Y_VALUES).doc(
        "`a11y:hidden` takes the item the component returns, and everything under it, out of what assistive technology is told, `a11y:decorative` does while it goes by no name, or an expression yielding an `Option<A11y>` says which, followed as it reads.",
    ),
    AttrSpec::keywords_or_expression(telar_project::call_keys::ROLE, COMPONENT_ROLE_VALUES).doc(
        "What the item the component returns is, where the component left it a plain box or a region: a landmark (`navigation`, `main`, `complementary`…), an `article`, a heading (`h1`–`h6`), a live region (`status`, `log`), an item of the list the call sits in (`listitem`), or `group`, by name or as an expression yielding one of them. A role a person operates, or one that promises what is inside the item, stays the component's to say; over a control the component made, this says nothing.",
    ),
    AUTOFOCUS,
    AttrSpec::written(telar_project::call_keys::TRACK_NODE_ID).doc(
        "Writes the node of the item the component returns into a signal of `Option<NodeId>`, named bare (`track_node_id:trigger`), each time the call builds it, and withdraws it with the item: what an `overlay` is `owned_by:` or set beside.",
    ),
];

/// Every key a component call may write beside the component's own props: what it says of the item the component returns and where it places it, then the keys that hand a child or a class through a prop.
pub fn component_call_attrs() -> Vec<AttrSpec> {
    let mut attrs = component_instance_attrs();
    attrs.extend([SLOT, WITH, PART_STYLE]);
    attrs
}

/// The roles a component call may say about the item the component returns: the spellings of [`ROLE_VALUES`] whose role `Role::is_annotatable` accepts, those that describe a box from outside and ask nothing of what it holds.
pub const COMPONENT_ROLE_VALUES: &[(&str, &str)] = &[
    ("group", "Group"),
    ("banner", "Banner"),
    ("navigation", "Navigation"),
    ("main", "Main"),
    ("complementary", "Complementary"),
    ("contentinfo", "ContentInfo"),
    ("article", "Article"),
    ("section", "Section"),
    ("form", "Form"),
    ("search", "Search"),
    ("h1", "Heading(::telar::HeadingLevel::One)"),
    ("h2", "Heading(::telar::HeadingLevel::Two)"),
    ("h3", "Heading(::telar::HeadingLevel::Three)"),
    ("h4", "Heading(::telar::HeadingLevel::Four)"),
    ("h5", "Heading(::telar::HeadingLevel::Five)"),
    ("h6", "Heading(::telar::HeadingLevel::Six)"),
    ("listitem", "ListItem"),
    ("status", "Status"),
    ("log", "Log"),
];

/// The roles a `text` may say about itself by name: a heading of each level, since a paragraph can only describe itself.
pub const TEXT_ROLE_VALUES: &[(&str, &str)] = &[
    ("h1", "Heading(::telar::HeadingLevel::One)"),
    ("h2", "Heading(::telar::HeadingLevel::Two)"),
    ("h3", "Heading(::telar::HeadingLevel::Three)"),
    ("h4", "Heading(::telar::HeadingLevel::Four)"),
    ("h5", "Heading(::telar::HeadingLevel::Five)"),
    ("h6", "Heading(::telar::HeadingLevel::Six)"),
];

/// The role an `input` may take in place of the one its lines give it.
pub const INPUT_ROLE_VALUES: &[(&str, &str)] = &[
    ("spinbutton", "SpinButton"),
    ("combobox", "EditableComboBox"),
];

/// Why a component call cannot say `role:{value}`, for a role the vocabulary knows that is not one of [`COMPONENT_ROLE_VALUES`]. `None` for a role a call may say, and for a word no role answers to, which the ordinary value check names.
pub fn refused_component_role(value: &str) -> Option<String> {
    let value = value.trim();
    if keyword(COMPONENT_ROLE_VALUES, value).is_some() || role_variant(value).is_none() {
        return None;
    }
    let operated = semantics_core::Role::parse(value).is_some_and(|role| role.is_control());
    let why = match operated {
        true => {
            "a role a person operates decides how the keyboard reaches the item and what pressing it does"
        }
        false => {
            "it promises what the boxes inside the item are, or changes how the item is reached or drawn"
        }
    };
    Some(format!(
        "`role:{value}` is the component's to say, not the call's: {why}, which only the component knows. A call may say a landmark, `article`, `h1`–`h6`, `status`, `log`, `listitem` or `group`"
    ))
}

/// The keys every component call takes: what it says of the item the component returns, and where it places it, as a `box` is placed.
pub fn component_instance_attrs() -> Vec<AttrSpec> {
    let placing =
        layout_attrs().filter(|spec| telar_project::call_keys::PLACEMENT_KEYS.contains(&spec.key));
    COMPONENT_INSTANCE_ATTRS
        .iter()
        .copied()
        .chain(placing)
        .collect()
}

pub fn is_component_instance_attr(key: &str) -> bool {
    COMPONENT_INSTANCE_ATTRS.iter().any(|spec| spec.key == key)
        || telar_project::call_keys::PLACEMENT_KEYS.contains(&key)
}

/// The keys of the layout table that [`value_kind`], completion and the unknown-attribute check all read, for a test to hold the emitter to that one vocabulary.
#[cfg(test)]
fn layout_attr_keys() -> Vec<&'static str> {
    layout_attrs().map(|spec| spec.key).collect()
}

/// Whether `tag` is a built-in tag (vs. a component referencing another `.rsx`).
pub fn is_builtin_tag(tag: &str) -> bool {
    builtin_tags().iter().any(|(name, _)| *name == tag)
}

/// Attribute keys whose value is a color (a hex/keyword literal or a `[style]`/theme reference). The single source of truth for color-aware tooling (swatches, hover, go-to-definition, completion).
pub fn color_attr_keys() -> &'static [&'static str] {
    &["color", "fill", "stroke", "outline", "shadow_color"]
}

/// Named color keywords `color_expr` resolves (see `view/interp.rs`), alongside hex literals and `[style]`/ theme/`$signal` references. The single source of truth so completion, hover and swatch tooling agree.
pub fn color_keywords() -> &'static [&'static str] {
    &["transparent"]
}

/// The RGBA the one keyword color resolves to, matching the `Color::TRANSPARENT` constant `color_expr` emits (see `view/interp.rs`). `None` for anything outside [`color_keywords`].
///
/// It is kept because it says something no literal can: `#00000000` reads as opaque black at a glance. `white` and `black` went with the rest of a palette the language never had — there was no `red` — and in a themed toolkit a literal `white` is the mistake the theme exists to prevent: the value wanted is `surface` or `ink`. An application with a palette of its own declares it on its theme type.
pub fn keyword_color_rgba(name: &str) -> Option<[u8; 4]> {
    match name {
        "transparent" => Some([0, 0, 0, 0]),
        _ => None,
    }
}

/// The full paint + behavior attribute set every styled container (`box`, `col`, `row`, `grid`) accepts. Kept in one place so the four tags stay consistent — the codegen already treats them identically (`rect_style_pieces` resolves fill/stroke/shadow/gradient/opacity for all of them, and `on_press` is wired on both `Container` and `StyledContainer`).
///
/// No generic value-callback key (`on_change` et al.) is in this list: a container has no "value" to change, so a container-level callback here would be meaningless (the codegen has nothing to call it on `Container`/`StyledContainer`). Instead each value-bearing widget (built as a component) declares its own callback as a `Props` field, named for what happened: `on_toggle` for a bool (checkbox/toggle), `on_change` for a value the person changed (select, radio_group, slider, text_input…), `on_range_change` for a range, `on_activate` for a committed row (list/menu), `on_submit` for a commit (text_input, fires on Enter). `emit_component_call` boxes any closure-valued attr generically by field name (see `component_props_arg` in `view/component.rs`), so each of these works today with no transpiler change needed here.
const CONTAINER_PAINT: &[AttrSpec] = &[
    AttrSpec::written("track_rect").doc("Mirrors where the box was laid out into a signal of `Rect`, named bare (`track_rect:held`), written only when it changes: what another box is placed or painted from."),
    AttrSpec::written("track_text").doc(
        "Mirrors what the box knows of its text into a signal of `BoxText`, written bare (`track_text:held`), as `$text` reads it: the size and line heights of the text it holds and the ink it sits in. For what `[logic]` works out from the box's text, as `track_rect:` is for its rect.",
    ),
    AttrSpec::color("fill").doc("What the inside of the box is painted with: a color, a gradient (`linear(…)`, `radial(…)`) or an expression yielding one, followed as it reads."),
    AttrSpec::color("stroke").doc("The color of the box's frame, `stroke_width` wide, drawn along its edges."),
    AttrSpec::edges("stroke_width").doc("How wide the frame drawn in `stroke` is, in pixels: one number for every edge, or the CSS shorthand (`stroke_width:\"0 0 1 0\"`)."),
    AttrSpec::edges("radius").doc(
        "Rounds the corners, in pixels or `full`: as round as the box allows, a pill on a wide box and a circle on a square one, whatever size it is laid out at. Corners too big for their box shrink together until they meet, as CSS draws them.",
    ),
    AttrSpec::num("shadow_x").doc("How far the shadow stands across from the box, in pixels: 0 where it is not written. Any of the `shadow_*` attributes gives the box a shadow, the others at what they are unwritten."),
    AttrSpec::edges("stroke_width_top").doc(
        "One number per edge. `stroke_width` and `radius` also take the CSS shorthand (`radius:\"8 8 0 0\"`); these name a single edge, and `start`/`end`, the only form that follows the writing direction.",
    ),
    AttrSpec::edges("stroke_width_right").doc("How wide the frame is on the right edge alone, over `stroke_width`."),
    AttrSpec::edges("stroke_width_bottom").doc("How wide the frame is on the bottom edge alone, over `stroke_width`."),
    AttrSpec::edges("stroke_width_left").doc("How wide the frame is on the left edge alone, over `stroke_width`."),
    AttrSpec::edges("stroke_width_x").doc("How wide the frame is on both edges across alone, over `stroke_width`."),
    AttrSpec::edges("stroke_width_y").doc("How wide the frame is on the top and the bottom edges alone, over `stroke_width`."),
    AttrSpec::edges("stroke_width_start").doc("How wide the frame is on the edge the writing direction starts from alone, over `stroke_width`."),
    AttrSpec::edges("stroke_width_end").doc("How wide the frame is on the edge the writing direction runs toward alone, over `stroke_width`."),
    AttrSpec::edges("radius_top").doc("Rounds both corners of the top edge alone, over `radius`."),
    AttrSpec::edges("radius_bottom").doc("Rounds both corners of the bottom edge alone, over `radius`."),
    AttrSpec::edges("radius_left").doc("Rounds both corners of the left edge alone, over `radius`."),
    AttrSpec::edges("radius_right").doc("Rounds both corners of the right edge alone, over `radius`."),
    AttrSpec::edges("radius_top_left").doc("Rounds the top left corner alone, over `radius`."),
    AttrSpec::edges("radius_top_right").doc("Rounds the top right corner alone, over `radius`."),
    AttrSpec::edges("radius_bottom_right").doc("Rounds the bottom right corner alone, over `radius`."),
    AttrSpec::edges("radius_bottom_left").doc("Rounds the bottom left corner alone, over `radius`."),
    AttrSpec::edges("radius_start").doc("Rounds both corners of the edge the writing direction starts from alone, over `radius`."),
    AttrSpec::edges("radius_end").doc("Rounds both corners of the edge the writing direction runs toward alone, over `radius`."),
    AttrSpec::num("shadow_y").doc("How far the shadow stands below the box, in pixels: 4 where another `shadow_*` is written without it."),
    AttrSpec::num("shadow_blur").doc("How far the shadow's edge spreads into nothing, in pixels: 8 where another `shadow_*` is written without it."),
    AttrSpec::color("shadow_color").doc("The color of the shadow, its alpha saying how dark it falls."),
    AttrSpec::free("opacity").doc("How much of the box and of what it holds shows, from 0 to 1, followed as it reads. At 0 the pointer, Tab and a reader pass it by, unless it is `reachable_when_faded`."),
    AttrSpec::flag("reachable_when_faded").doc(
        "Keeps the box and what it holds hit by the pointer, reached by Tab and told to a reader while its `opacity:` is 0, which otherwise takes them out of all three: a control drawn only while the box around it is revealed, as a code block's copy button is, written `opacity:(if $shown { 1.0 } else { 0.0 }) reachable_when_faded` under a box that says `track_revealed:shown`. Needs `opacity:` on the same box.",
    ),
    AttrSpec::keywords("blend", BLEND_VALUES).doc(
        "Composites the box and everything inside it onto what is beneath it through a blend mode, as CSS `mix-blend-mode` does: `multiply`/`screen` for a texture over a wallpaper, `normal` (the default) to cover it plainly. Ignored in TUI, which has no notion of a backdrop to blend against.",
    ),
    AttrSpec::free("backdrop_blur").doc(
        "Blurs what the surface drew beneath the box, a radius in pixels as `shadow_blur` is (CSS `backdrop-filter: blur(10px)` is `backdrop_blur:20`), so a translucent `fill` reads as frosted glass. A `$`-reading value is followed, and `transition(backdrop_blur 300ms)` animates it. A document blurs the page behind the box; TUI ignores it and shows the fill alone.",
    ),
    AttrSpec::free("surface").doc(
        "Marks the box as the principal surface of the control it is part of, the one a caller means when they point at the control, and hands its paint to the caller: an amendment such as `props.style`, or `props.header_style` for a part, run over the finished style of the base paint and of every `hover_style`/`active_style`/`disabled_style` after the box's own, so a caller's `@class` restyles it in every state. Written bare, it marks the box and amends nothing, as text drawn like a control is. A box that `joins:` the controls it holds squares and overlaps them by these surfaces. The focus ring is drawn over the amended state, not amended itself.",
    ),
    AttrSpec::free(LOOK_ATTR).doc(
        "Paints the box from one value implementing `telar::Look`, in the ink of the text around the box, followed as that ink or anything the look reads changes: its `fill`, its `stroke` from the look's frame at the `stroke_width` the box declares, the `color` of what it holds from the look's ink, and, on a box that answers the pointer (a press, a destination, a control's role, a state style of its own), the fill of its `hover_style` and `active_style`. `look:(look)` is those attributes written out, so an attribute the box writes itself replaces that part of the look, a state style it writes takes the look's fill unless it names one, and the look wins over the box's classes.",
    ),
    AttrSpec::handler("on_press").doc(
        "Runs on a press of the box, handed a `Press` that tells which press of a run it is and whether it opens the box's `to:` link once it has run, and how. `press.count` is `Some(PressCount::TWO)` for the second press of a double press, so a second press can do something in place of what the first did, and `None` where a key, a reader or the app pressed the box, which `press.by` tells apart, and a mouse from a finger (`PressedBy::Touch`). `press.opens` is `Some(Opening::InPlace)` for a link opened in place of what is shown, `Some(Opening::Beside)` for one opened beside it (Ctrl, Cmd or Shift on the press, or the middle button), and `None` where the box is no link. A handler that moves what a link moves in the view it leaves, such as the page a pagination shows, moves it only where the link opens in place, since a view left behind keeps as it was. A handler the press does not matter to takes it as `_`: `on_press:(move |_| …)`.",
    ),
    AttrSpec::handler("on_press_within").doc(
        "Runs as any button, finger or pen goes down in the box, ahead of whatever in it answers the press, and takes nothing from it: what has to know its content was pressed without being what is pressed, as a hint that goes once its control is used.",
    ),
    AttrSpec::handler("on_press_away").doc(
        "Runs on a press of the box that nothing it holds takes, by the primary button or the secondary one: what a scrim puts away what stands on it with. The box takes the press from what is beneath and is no control for it, so no key presses it and a reader hears nothing. When it runs is `press_away:`'s to say. An `overlay` hears a press away from what it holds itself, through its `on_dismiss:`; this is for a scrim the overlay holds.",
    ),
    AttrSpec::keywords_or_expression("press_away", PRESS_AWAY_VALUES).doc(
        "When `on_press_away:` runs: `dismisses_on_release`, unless said, once a press both begun and let go on the box is over; `dismisses_on_press` as the button goes down; and `holds` never, the box then taking no press for it. Or an expression yielding a `PressAway`, decided when the box is built.",
    ).built_with(BUILD_ANOTHER),
    AttrSpec::handler("on_non_primary_press").doc(
        "Separate from `on_press`, or every pressable box would swallow right- and middle-clicks too.",
    ),
    AttrSpec::handler("on_long_press").doc(
        "A finger or a pen held still on the box for the theme's `motion_long_press`, timed on the clock; lifting it then taps nothing. A mouse held still is a press like any other.",
    ),
    AttrSpec::handler("on_context_menu").doc(
        "A closure `|x, y|` told where the pointer asked for a menu about the box, in the surface's coordinates: a secondary click, or a long press by a finger or a pen. What a menu about what the box holds answers, rather than `on_non_primary_press`, so a finger can ask for it too.",
    ),
    AttrSpec::handler("on_hover").doc("Told `true` as the mouse enters the box and `false` as it leaves, a closure taking a `bool`; a finger never hovers. `hover_style:` paints the state without one."),
    AttrSpec::written("track_engaged").doc(
        "Writes whether someone is at the box into a signal of `bool`, named bare (`track_engaged:held`): while the mouse is over it, while focus is shown inside it, as after Tab, and after a finger pressed in it, until a mouse moves or both a later press and focus are elsewhere. What keeps a notice's clock from running out while it is being read.",
    ),
    AttrSpec::written("track_revealed").doc(
        "Writes whether the box is revealed into a signal of `bool`, named bare (`track_revealed:shown`): while it is `track_engaged:`, and always where the pointer cannot hover. What a control drawn only while wanted reads, `opacity:(if $shown { 1.0 } else { 0.0 }) reachable_when_faded`, so it is found by Tab and a reader while faded and drawn wherever hovering could never bring it into view.",
    ),
    AttrSpec::handler("on_pointer_move").doc("Told where the pointer is on every move over the box, in the box's own coordinates: a closure `|x, y|`. By a finger as much as by a mouse."),
    AttrSpec::free("commands").doc(
        "The commands the box binds, whose keys run them: a table made with `commands(CommandScope::Surface, move |edit: Edit| …)` or `commands_from`, named bare (`commands:table`), an array of `CommandTable`s, or an `Option` of a table, decided when the box is built. The scope says whether the keys run them wherever focus is or only while it is inside the box. The focused control hears a key first, then the tables on the way up from it, the innermost first, then the others in document order, each only while its box can be reached: not while it is hidden, disabled, inert or behind a modal. The keys are kept from a page the app is drawn in, and none runs while a field takes the press as text. For a control, `on_key:` hears keys only while the box holds focus.",
    ).built_with(NAME_THE_HANDLE),
    AttrSpec::free("consumes_keys").doc(
        "Keys and chords this box keeps while it holds focus, in place of what its role keeps, and the only ones its `on_key:` is offered, separated by commas or spaces: names such as `arrows`, `up`, `space`, `tab`, `home`, `escape`, `delete`, `characters` (every printable character), a letter (`k`), a digit (`digit1`), a function key (`f5`) or punctuation by its word (`slash`, `equals`, `plus`), or a chord of one such as `alt+up` or `ctrl+shift+home`, kept only with exactly those modifiers held; or a `$`-reading expression that yields a `ConsumedKeys`, or an `Option` of one whose `None` keeps what the role keeps. A key is kept alone or with Shift held, and with Ctrl, Alt or Meta held only as a chord named. A document target hands every other key back to the page, so Tab, scrolling and the page's own shortcuts keep working. Beside a role that only describes the box it makes the box a Tab stop with the theme's focus ring, as an item of a list its arrows move is, unless the box `takes_focus`.",
    ),
    AttrSpec::handler("on_key").doc(
        "Hears the keys pressed while the box holds focus, for a control, before any table of `commands:`: the box hears keys only while it holds focus, so two splitters on one screen do not both answer the arrows, and only the keys it keeps, those of its role or what `consumes_keys:` names. A closure taking a `&Key` and answering whether it took it, or an `Option` of one. Needs a box that takes focus, such as a role a person operates.",
    ),
    AttrSpec::handler("on_double_press").doc(
        "Runs on the second primary press of a run on the box, after `on_press:`: a splitter folding its pane away on a double-click. The keyboard never runs it. Where the second press does something in place of what the first did, read `press.count` in `on_press:` instead.",
    ),
    AttrSpec::handler("on_press_start").doc(
        "Runs once as a stroke of the primary or the secondary button begins on the box, as the button goes down: what a press away from an overlay closes it with, since a hand that presses away and moves on never lets go over it. It is the box's drag, so `on_drag:` is not written beside it.",
    ),
    AttrSpec::handler("on_drag").doc("Told where the pointer is, in the box's own coordinates, on a press in it and on every move until it is let go: a closure `|x, y|`."),
    AttrSpec::handler("on_drag_end").doc("Told where the pointer was as a drag ended, in the box's own coordinates: a closure `|x, y|`. A canceled drag runs `on_drag_cancel:` instead."),
    AttrSpec::handler("on_arrived").doc(
        "Runs each time the box has finished arriving through its `presence:`, which it needs on the same box: once its entrance has played, or as it is built where nothing plays, under reduced motion or for a box drawn with the view itself. A box taken out before it gets there has not arrived. A closure, or an `Option` of a handler a component may not have been handed: what tells an overlay's caller it has finished opening.",
    ),
    AttrSpec::handler("on_drag_cancel").doc(
        "Runs in place of `on_drag_end:` when Escape, another button mid-stroke or the window losing focus cancels a drag, once its `drag_transaction:`, if it has one, has put back what the drag changed. Setting it is what lets a drag with no transaction be canceled: put back here what the drag moved.",
    ),
    AttrSpec::keywords_or_expression("drag_axis", DRAG_AXIS_VALUES).doc(
        "Holds the drag to one axis, the other coordinate reported as it stood when the press landed: `horizontal` or `vertical`, or an expression yielding a `DragAxis`, read as each stroke goes. A slider or a splitter takes one number and throws the other away.",
    ),
    AttrSpec::free("drag_within").doc(
        "Keeps the point a drag reports inside these bounds, in the box's own coordinates, read at each report: an expression yielding a `Rect`, so a hand that overshoots a slider goes on setting its end.",
    ),
    AttrSpec::free("drag_item").doc(
        "Makes the box an item the pointer picks a payload up from, which the session carries over the areas it may be dropped on: an expression yielding `(session, DragItem::new(…))`, or a `CarriedItem` where what is carried cannot be named, or an `Option` of either, `None` being a box that is not carried. The session sets the box's drag and its threshold, so neither is written beside it.",
    ).built_with(NAME_THE_HANDLE),
    AttrSpec::free("drag_transaction").doc(
        "Runs each drag as this `Transaction`: begun as the drag starts, previewed into by `on_drag:`, committed on release after `on_drag_end:`, and reverted by Escape, another button mid-stroke or the window losing focus, which then runs `on_drag_cancel:`. In a transaction already open elsewhere, a canceled drag puts back only what it changed.",
    ).built_with(NAME_THE_HANDLE),
    AttrSpec::handler("on_step").doc(
        "How the control's value moves one step up or down when a reader asks it to, answering whether it moved: a closure taking a `Step`, the same code its arrow keys run, so the two cannot disagree on what a step is. Needs a role a person operates that carries a value, such as `role:slider` or `role:splitter`.",
    ),
    AttrSpec::handler("on_scroll").doc("Told how far the wheel turned over the box, in pixels: a closure `|dx, dy|`, for a number or a zoom the wheel adjusts. A `scroll` inside the box takes the wheel first."),
    AttrSpec::handler("on_focus").doc("Makes the box a Tab stop and tells it `true` as it takes the keyboard and `false` as it loses it: a closure taking a `bool`."),
    AttrSpec::keywords_or_expression("cursor", CURSOR_VALUES).doc("The shape the mouse takes over the box: one of these names, or an expression yielding a `Cursor`, re-read when what it reads changes."),
    AttrSpec::free("drag_button")
        .doc("Which other buttons may start this box's drag; the primary one always can.")
        .built_with("name the buttons, as in `drag_button(secondary auxiliary)`"),
    AttrSpec::num("drag_threshold")
        .doc("How far a press must travel before it is a drag rather than a click, read as each stroke goes."),
    AttrSpec::keywords_or_expression("role", ROLE_VALUES).doc(
        "What the box is, beyond a box: a region, a list, a heading. A role a person operates (`button`, `switch`, `checkbox`, `radio`, `tab`, `slider`…) also makes the box a control: a Tab stop with the theme's focus ring, pressed by Enter and Space the way `on_press` is by a tap. A role worked out when the box is built is written as an expression yielding a `Role` or an `Option` of one (`role:(Role::Heading(level))`, `role:(props.filter.then_some(Role::Button))`): a role a person operates makes the box a control as its name would, any other describes it, and `None` leaves the box with no role and no control. What the box declares to answer the pointer (handlers other than `on_press`, state styles, `cursor:`, `hit_outset:`) and `toggled:`, `busy:`, `command:`, `controls:` and `track_focus_id:` apply only while it is a control; what it paints and lays out, `on_press:`, `on_key:`, `on_focus:`, `track_engaged:`, `track_revealed:`, `consumes_keys:`, `valued:`, `inert:`, `disabled:`, `keyboard_cursor:` and `input_opaque` apply either way. `reached_by:` presents the box while it is a control; a target handed bare (`to:props.to`) makes it a link when it is handed one, whatever the role worked out, and the role otherwise; a `to:` destination the box always reads and `input_transparent` cannot be combined with it.",
    ).built_with(BUILD_ANOTHER),
    AttrSpec::free("toggled").doc(
        "The on/off state of a control, re-read when what it reads changes: `toggled:$on`, a `bool` or a `Toggled` (`Off`, `On`, `Mixed`). A handle written bare, `toggled:selected`, is a signal, a `Binding` or a reading the box follows, or an `Option` of one a component may not have been handed: `None` leaves the box with no on/off state, decided when it is built. Checked on `role:switch`/`checkbox`/`radio`, pressed on `role:button` (a toggle button), selected on `role:tab`, expanded on `role:disclosure`.",
    ),
    AttrSpec::free("busy").doc(
        "Says a control is at work on what it was last asked while it reads true, re-read when what it reads changes: `busy:$saving` on a `role:button` showing a spinner. A reader hears it busy (`aria-busy` in a document), and it still holds focus; what it ignores meanwhile is its handler's to decide.",
    ),
    AttrSpec::free("expanded").doc(
        "Whether a control shows what it opens, or the rows under it, re-read when what it reads changes: `expanded:$open` on a menu's trigger or a tree's branch. A handle written bare, `expanded:props.open`, may be an `Option` of a signal or a reading, `None` being a leaf, which a reader hears nothing to open of. `aria-expanded` in a document.",
    ),
    AttrSpec::free("checked").doc(
        "Whether a control is ticked apart from its own on/off state, re-read when what it reads changes: a `bool` or a `Toggled`, on a tree's row that is selected and, at once, checked. A checkbox says its own with `toggled:`. A handle written bare may be an `Option` of one, `None` being a row with no check.",
    ),
    AttrSpec::keywords_or_expression("has_popup", HAS_POPUP_VALUES).doc(
        "What the control opens, so a reader names it before the control is pressed: `menu`, `listbox` or `dialog`, or an expression yielding a `HasPopup` or an `Option` of one. Whether it is open now is `expanded:`'s to say.",
    ).built_with(BUILD_ANOTHER),
    AttrSpec::flag("multiselectable").doc(
        "Says the control, a list box, a grid or a tree, lets more than one of its items be chosen at once, each saying so with `toggled:`.",
    ),
    AttrSpec::free("readonly").doc(
        "Says what the control holds can be read, selected and copied but not changed while it reads true, re-read when what it reads changes. `aria-readonly` in a document.",
    ),
    AttrSpec::handler("on_assign").doc(
        "How the control takes a value a reader hands it whole, answering whether it took it: a closure taking a `&Value`, beside the `on_step:` that moves it one step.",
    ),
    AttrSpec::free("active_descendant").doc(
        "The item a cursor rests on while the keyboard stays on this box, a list's row or a tree's, which a reader announces as it moves, re-read when what it reads changes: an expression yielding an `Option<FocusId>`. Needs a `role:`, and makes the box a control whatever that role is: a `role:listbox` or a `role:grid` without it only describes what it holds, whose items may be stops of their own.",
    ),
    AttrSpec::free("sorted").doc(
        "Which way the rows of a grid or a table are sorted by the column this header heads, re-read when what it reads changes: an expression yielding an `Option<SortDirection>`, `None` while they are sorted by another column or not at all.",
    ),
    AttrSpec::free("command").doc(
        "The command the control runs, bound with `commands:` on some box: `command:Edit::Save`, or an `Option` of an `AnyCommand`, whose `None` runs none, decided when the box is built. A press runs it, unless the box has an `on_press:`, which says what a press does instead; the box is disabled while the command cannot run and while nothing binds it, in addition to its own `disabled:`; and a reader is told the keys that run it in the form its platform takes (`aria-keyshortcuts` in a document). Looked up around the control and from what held the keyboard before it, so a toolbar's Copy acts on the field being typed into. The label is the box's to draw. Needs a role a person operates, such as `role:button`.",
    ).built_with(BUILD_ANOTHER),
    AttrSpec::free("controls").doc(
        "The box whose content the control decides, re-read when what it reads changes: an expression yielding an `Option<FocusId>`, `None` while it decides none. The panel a `role:tab` shows, named by the `track_focus_id:` that box publishes (`aria-controls` in a document). Needs a role a person operates, such as `role:tab`.",
    ),
    AttrSpec::free("frames_focus_of").doc(
        "Draws the focus ring round the box while the control inside it that this reads shows focus, for a box that frames a control without being one: a field's border around the line typed into, named by the `track_focus_id:` that control publishes (`frames_focus_of:(line.get())`). Re-read as the box is drawn, so the control may be built after the box; `None` frames none. The box joins no tab order and takes no keys.",
    ),
    AttrSpec::free("presses").doc(
        "Passes a tap on the box that no control inside it handles to the control this reads, as a label passes one to the control it names: a field's frame passing a tap on its padding to the line typed into (`presses:(line.get())`). The control is activated, or focused when activating it does nothing, as a field is. Read on the tap, so the control may be built after the box; `None` passes nothing. Not with `on_press:`.",
    ),
    AttrSpec::free("focuses").doc(
        "Passes a tap on the box that no control inside it handles to the control this reads by focusing it, opening nothing, as a caption takes the keyboard to the control it names (`focuses:(first())`): a select is focused and stays shut. The control shows its ring, since the tap landed somewhere else. The box is found only where it is laid out, taking no point from the grown area of a control beside it. Read on the tap, so the control may be built after the box; `None` passes nothing. Not with `on_press:` or `presses:`.",
    ),
    AttrSpec::free("keyboard_cursor").doc(
        "The ring drawn round the box while it reads `Some`, re-read when what it reads changes: an expression yielding an `Option<FocusRing>`, for the item a list, a tree or a toolbar moves its cursor over while focus stays with the owner. Drawn as a focused control's ring is; while the box itself shows focus, its focus ring is drawn instead.",
    ),
    AttrSpec::free("reached_by").doc(
        "Makes the box a control something else drives rather than a Tab stop of its own, when it holds what reaches it: a closure, a `ReachedBy` or an `Option<ReachedBy>`, decided when the box is built. A closure, or `ReachedBy::Owner`, makes it an item its owner presents: announced with its `role:`, and running the closure when a reader moves to it, which an owner uses to move its cursor there, while focus stays with the owner. `ReachedBy::Control` makes it a part of the control it is built inside, as a text input's clear button: announced with its `role:` and pressed where it is, the keyboard staying with that control. `None` leaves the box what its role makes it, a control or a described box. `toggled:`, `busy:`, `disabled:` and `command:` apply either way. With `to:`, the item is a link: announced as one, and followed when its owner activates it, which an owner must do as `toolbar` does: Enter through `focus::perform(id, Activate)`, Space only where `focus::consumes`. Needs `role:`: one worked out when the box is built presents the box only when it is a role a person operates, and leaves any other box as it describes it.",
    ).built_with(NAME_THE_HANDLE),
    AttrSpec::written("track_focus_id").doc(
        "Writes the id the box holds focus by into a signal of `Option<FocusId>`, named bare (`track_focus_id:held`), each time the box is built, and withdraws it with the box: what a presented part, a tooltip or an owner's cursor names the box by. Needs a box that takes focus: a role a person operates, `reached_by:`, `to:`, `on_focus:` or `focus_style`.",
    ),
    AttrSpec::written("track_node_id").doc(
        "Writes the box's node into a signal of `Option<NodeId>`, named bare (`track_node_id:note`), each time the box is built, and withdraws it with the box: what a field names as the box whose words describe it (`described_by:`).",
    ),
    AttrSpec::free("valued").doc(
        "The value the box carries for a reader, re-read when what it reads changes: an expression yielding an `Option` of a `NumericValue` or a `Value`, `None` while there is nothing to say. `valued:(NumericValue::new(0.0..=100.0, $done).ok())` on a `role:progressbar` says how far the bar has filled. Any box may carry one, a control or not.",
    ),
    AttrSpec::keywords_or_expression("oriented", ORIENTED_VALUES).doc(
        "The axis the box runs along, which a reader is told: `horizontal` or `vertical`, or an expression yielding an `Axis`, re-read when what it reads changes. A separator says which way it divides, a splitter which way it is dragged.",
    ),
    AttrSpec::free("positioned").doc(
        "Where the box sits in its hierarchy and among its siblings, for a reader that cannot count them, re-read when what it reads changes: an expression yielding a `SetPosition`. A row of a `virtual` loop, whose neighbors may not be built, says its place among all the rows. A reader is told only the numbers the box's `role:` takes.",
    ),
    AttrSpec::free("described").doc(
        "What a reader says after the box's name, role and state, as help rather than identity, re-read when what it reads changes: an expression yielding an `Option<String>`, `None` while there is nothing to say. The hint under a control, the message saying why what it holds is wrong: `aria-description` in a document, AccessKit's description on the desktop, said after the state in a terminal. Any box may carry one, a control or a group of controls.",
    ),
    AttrSpec::free("described_by").doc(
        "The box whose words a reader hears after the box's own `described:`, wherever it is drawn, re-read when what it reads changes: an expression yielding an `Option<NodeId>`, the `track_node_id:` of the box holding them, such as a note beside a caption. `None` while nothing else describes it. Any box may name one, a control or a group of controls, as `described:` says.",
    ),
    AttrSpec::free("announces").doc(
        "Makes the box a live region that says what it reads, re-read when what it reads changes: an expression yielding an `Announcement`, whose words are the box's name. A reader is told them each time they are said (`Announcement::say`), the same words said again included, which text inside a `role:status` cannot do: words it already holds are no change. Needs a live role, `role:status`, `role:log` or `role:alert`, and holds nothing else.",
    ),
    AttrSpec::free("invalid").doc(
        "Says what the box holds fails its checks while it reads true, re-read when what it reads changes: `invalid:($error.is_some())`. A reader hears it invalid (`aria-invalid` in a document). Any box may say it, a control or a group of controls; give the reason with `described:`.",
    ),
    AttrSpec::free("required").doc(
        "Says a control must be filled in before what it belongs to is submitted while it reads true, re-read when what it reads changes. A reader hears it required (`aria-required` in a document). Needs a role a person operates, such as `role:checkbox`: a group one of whose controls must be chosen says so in its `described:`.",
    ),
    AttrSpec::free("to").doc(
        "Makes the box a link: a typed route, `page_anchor(\"name\")` on this page, `in_locale(\"en\")` for this place in another language, or `external(\"https://…\")` outside the app, re-read when what it reads changes. Focusable, followed on a tap or Enter, and a real `<a href>` in a document. A handle written bare, `to:target` or `to:props.to`, is a `LinkTarget` or an `Option` of one a component may not have been handed, decided when the box is built, in redundant parentheses or not; any other expression is read as it changes. `None` leaves the box what its `role:` makes it, so `role:button to:props.to` is a button unless handed a target, and a link over its role when it is; a plain `LinkTarget` handle always makes a link. With `reached_by:`, the link is an item its owner presents.",
    ),
    PREFETCH,
    AttrSpec::free("current").doc(
        "Marks the box as the current one of its set while it reads true, re-read when what it reads changes: `current:($here.as_deref() == Some(\"web\"))`, with `$here` a memo over `use_page_anchor_at(48.0)`. On a link, the current page for a route, the current location for a `page_anchor(…)`; on a control or a row (`role:row`, `role:listitem`), plainly the current one of its set: `aria-current` in a document, AccessKit's `aria_current` on the desktop, \", current\" in a terminal's reading. Refused on a box that is neither, which is the current one of nothing; a role worked out when the box is built is not checked, and says nothing current where it is no such role.",
    ),
    AttrSpec::flag("input_opaque")
        .doc("Claims the pointer over the box without a handler, so nothing beneath takes the press."),
    AttrSpec::flag("input_transparent")
        .doc("Lets the pointer through the box, cutting it out of an `input_opaque` ancestor's claim."),
    AUTOFOCUS,
    AttrSpec::handler("on_leave").doc(
        "Makes the box one entered from the control around it that keeps the keyboard, as a grid's cell holding a field is entered from the grid: the controls inside are no Tab stops until the keyboard is handed in, and the handler hands it back to that control, as Escape does.",
    ),
    AttrSpec::flag("takes_focus").doc(
        "Lets a box that is no control hold the keyboard when it is given it, without ever being a Tab stop: a dialog holding nothing to start on, which takes the keyboard itself as it opens, so its first Escape closes it. Needs a `role:` a person does not operate, such as `role:dialog`, which a reader hears as holding focus while it does, with what it holds read inside it, or a role worked out when the box is built, such as `role:(kind.role())`. It draws no focus ring; Tab from it goes on to the first stop inside it, and a press on it that nothing inside takes gives it the keyboard.",
    ),
    AttrSpec::free("inert").doc(
        "Takes the subtree out of input while it reads true, as a document's `inert` does: no pointer, keys, focus or input region, and nothing of it told to a reader. It is still drawn: a slide of a carousel scrolled out of view.",
    ),
    AttrSpec::edges("hit_outset").doc(
        "Grows the area the pointer finds the box in past its edges by this many pixels, without moving or drawing anything, re-read on every event and following what it reads: one number for every edge, or the CSS shorthand (`hit_outset:\"0 4\"`). `hit_outset_x` and its siblings name one edge or one axis, and an edge none names is not grown. For a grab area deliberately larger than the box, such as a splitter reaching over the panes beside it: every box a person operates is already found across at least 24 px each way without it, and an outset adds to that edge by edge. A grown area gives way to the laid-out rect of every box a person operates and of every `input_opaque` one; it takes a point only where no such rect holds it, the box drawn nearest the point winning, and a viewport around the box clips it. What the pointer reaches is the rect a reader and a target-size check are told.",
    ),
    AttrSpec::edges("hit_outset_top").doc("Grows the area the pointer finds the box in past the top edge alone, over `hit_outset`."),
    AttrSpec::edges("hit_outset_end").doc("Grows the area the pointer finds the box in past the end edge alone, over `hit_outset`."),
    AttrSpec::edges("hit_outset_bottom").doc("Grows the area the pointer finds the box in past the bottom edge alone, over `hit_outset`."),
    AttrSpec::edges("hit_outset_start").doc("Grows the area the pointer finds the box in past the start edge alone, over `hit_outset`."),
    AttrSpec::edges("hit_outset_x").doc("Grows the area the pointer finds the box in past both edges across alone, over `hit_outset`."),
    AttrSpec::edges("hit_outset_y").doc("Grows the area the pointer finds the box in past the top and the bottom edges alone, over `hit_outset`."),
    AttrSpec::free("roving").doc(
        "Makes the control an item of a roving group, decided when the box is built: an expression yielding an `Option<(RovingGroup, MemberId)>`, the group and the member the item claimed in it (`RovingGroup::claim`), `None` for a control standing alone. The group is one Tab stop and its arrows move focus from item to item, as a set of radios is walked.",
    ).built_with(NAME_THE_HANDLE),
    AttrSpec::free("walks").doc(
        "Makes the control walk an `ItemCursor` over the items it holds while it keeps the keyboard, decided when the box is built: the cursor, which the items join as members (`children … member_of:cursor`). The box is one Tab stop; the arrows of the cursor's axis, Home and End move the cursor, Enter presses the item under it and Space one that keeps it, and a reader is pointed at that item. Needs the `role:` a reader hears it by, such as `toolbar` or `group`, and makes the box a control whatever that role is.",
    ).built_with(NAME_THE_HANDLE),
    AttrSpec::free("joins").doc(
        "Lays the controls the box holds edge to edge as one shape, decided when the box is built: a `Joined` naming the way they run, which what the box holds may join as members (`children … member_of:joined`), as a `separator` among them does to run across them. The box's own layout runs them that way with no gap, which it refuses. Each control is joined by its principal surface, the box it marks with `surface:`: both corners are square on each side that meets a neighbor, the frames there overlap by the narrower one's width, and the one hovered, holding focus, under a cursor or turned on is drawn over its neighbors. In a horizontal box the start side follows the writing direction; a joined box held by another takes the outer one's joined sides too.",
    ).built_with(NAME_THE_HANDLE),
    AttrSpec::free("ringed_by_frame").doc(
        "Leaves the control without a focus ring of its own while it reads true, for a control set in a frame that draws its ring with `frames_focus_of:`, re-read as the box is drawn: a radio inside a card that rings the whole card. It still takes focus; the frame shows it, so there is one ring and not two.",
    ),
    AttrSpec::flag("holds_stroke")
        .doc("A control inside something draggable, claiming the stroke that starts on it."),
    AttrSpec::flag("moves_window").doc(
        "Makes the box the band the window is moved by, as a title bar is: a stroke from it that travels a few pixels moves the window, and a shorter one is a press, so `on_double_press:window::toggle_maximize` can still maximize it. A control inside keeps its press, and a stroke started on one that `holds_stroke`. Inert on a surface with no window to move.",
    ).built_with(BUILD_ANOTHER),
    AttrSpec::free("hover_style").doc("What the box is painted as while the mouse is over it, over its own paint: classes and paint attributes, `hover_style(fill:$theme.hover)`."),
    AttrSpec::free("active_style").doc("What the box is painted as while it is pressed, over `hover_style`."),
    AttrSpec::free("disabled").doc(
        "Read by the framework to close the pointer, the hover tracking and the cursor together.",
    ),
    AttrSpec::free("disabled_style").doc("What the box is painted as while `disabled:` reads true, over every other state."),
    AttrSpec::boolean("skeleton").doc(
        "Draws the box as a placeholder standing where content is still coming: bare, `true`/`false`, or a `$`-reading expression, so `skeleton:$busy` gives the box its own paint back once its content is here. Filled with the theme's `loading_fill` in place of its own fill in every state and of a caller's amendment's, which still shape its corners and frame, and moving as the theme's `loading_motion` says (a pulse by default, a shimmer, or still) once each `loading_period`; held still while the person asked for less motion. What the box holds stays laid out, so the placeholder takes its size, but is not drawn, takes no pointer or focus, and is told to no reader with the box: the region that is loading says so once, as a `status`.",
    ),
    AttrSpec::free("focus_style").doc(
        "Composed over whichever state won rather than replacing it, so it survives a hover.",
    ),
    AttrSpec::free("transition").doc(
        "Animates a property on change: `transition(prop dur [easing|spring(k,c)])`, comma-separated for several. Easing is linear|ease_in|ease_out|ease_in_out|cubic_bezier(a,b,c,d)|steps(n[, position]); see docs/animations.md.",
    ),
];

/// `blend:` on a styled container: the `BlendMode` variant each spelling is.
pub const BLEND_VALUES: &[(&str, &str)] = &[
    ("normal", "BlendMode::Normal"),
    ("multiply", "BlendMode::Multiply"),
    ("screen", "BlendMode::Screen"),
    ("overlay", "BlendMode::Overlay"),
    ("darken", "BlendMode::Darken"),
    ("lighten", "BlendMode::Lighten"),
    ("color_dodge", "BlendMode::ColorDodge"),
    ("color_burn", "BlendMode::ColorBurn"),
    ("hard_light", "BlendMode::HardLight"),
    ("soft_light", "BlendMode::SoftLight"),
    ("difference", "BlendMode::Difference"),
    ("exclusion", "BlendMode::Exclusion"),
    ("hue", "BlendMode::Hue"),
    ("saturation", "BlendMode::Saturation"),
    ("color", "BlendMode::Color"),
    ("luminosity", "BlendMode::Luminosity"),
    ("plus", "BlendMode::Plus"),
];

/// `align:` on a container: where children sit across the axis they are not laid along.
pub const ALIGN_VALUES: &[(&str, &str)] = &[
    ("center", "AlignItems::CENTER"),
    ("start", "AlignItems::START"),
    ("end", "AlignItems::END"),
    ("stretch", "AlignItems::STRETCH"),
];

/// `justify:` on a container: how the free space along the layout axis is distributed.
pub const JUSTIFY_VALUES: &[(&str, &str)] = &[
    ("center", "JustifyContent::CENTER"),
    ("start", "JustifyContent::START"),
    ("end", "JustifyContent::END"),
    ("between", "JustifyContent::SPACE_BETWEEN"),
    ("around", "JustifyContent::SPACE_AROUND"),
    ("evenly", "JustifyContent::SPACE_EVENLY"),
];

/// `axis:` — which way a container lays its children out. `row_reverse` is reversed in both writing directions, unlike `row`, which follows the active one.
///
/// Named for the axis rather than the direction because `direction` is the *writing* direction everywhere else, and this attribute had taken the word for the wrong property. The axis is already implied by the `col`/`row`/`grid` tag; this exists only to override it.
pub const AXIS_VALUES: &[(&str, &str)] = &[
    ("col", "flex_column"),
    ("row", "flex_row"),
    ("row_reverse", "flex_row_reverse"),
];

/// `oriented:` — the axis a box runs along, as a reader is told it.
pub const DRAG_AXIS_VALUES: &[(&str, &str)] = &[
    ("horizontal", "::telar::DragAxis::Horizontal"),
    ("vertical", "::telar::DragAxis::Vertical"),
];

pub const ORIENTED_VALUES: &[(&str, &str)] = &[
    ("horizontal", "::telar::Axis::Horizontal"),
    ("vertical", "::telar::Axis::Vertical"),
];

/// `has_popup:` — what a control opens.
pub const HAS_POPUP_VALUES: &[(&str, &str)] = &[
    ("menu", "::telar::HasPopup::Menu"),
    ("listbox", "::telar::HasPopup::ListBox"),
    ("dialog", "::telar::HasPopup::Dialog"),
];

/// `modality:` on an `overlay` — what it does to the page around it while it is up.
pub const MODALITY_VALUES: &[(&str, &str)] = &[
    ("modal", "::telar::Modality::Modal"),
    ("modeless", "::telar::Modality::Modeless"),
];

/// `press_away:` on an `overlay`, or on a box with `on_press_away:` — what a press away from what it holds does.
pub const PRESS_AWAY_VALUES: &[(&str, &str)] = &[
    ("dismisses_on_press", "::telar::PressAway::DismissesOnPress"),
    (
        "dismisses_on_release",
        "::telar::PressAway::DismissesOnRelease",
    ),
    ("holds", "::telar::PressAway::Holds"),
];

/// `presence:` on a box — how it comes and goes as the branch it is built in is shown and taken out.
pub const PRESENCE_VALUES: &[(&str, &str)] = &[("fade", "::telar::Transition::default()")];

/// `absolute` — out of flow, pinned by the insets the author names; `absolute:fill` is the all-four-at-zero shorthand. The empty spelling is the bare flag.
pub const ABSOLUTE_VALUES: &[(&str, &str)] = &[("", "absolute"), ("fill", "absolute_fill")];

/// A key that is the assertion itself: writing it turns the thing on and leaving it out leaves it off.
///
/// `:true` and `:false` were exact synonyms of a shorter spelling and of no spelling at all, so a value here is a mistake now rather than a third way of saying one of two things.
pub const FLAG_VALUES: &[(&str, &str)] = &[("", "true")];

/// `fit:` on `image`/`svg` (CSS `object-fit`): how the picture is scaled into the box it was given.
pub const FIT_VALUES: &[(&str, &str)] = &[
    ("contain", "ObjectFit::Contain"),
    ("fill", "ObjectFit::Fill"),
    ("cover", "ObjectFit::Cover"),
    ("contain_integer", "ObjectFit::ContainInteger"),
    ("tile", "ObjectFit::Tile { scale: 1.0 }"),
];

/// `fill_rule:` on a `path`: which overlapping regions count as inside.
pub const FILL_RULE_VALUES: &[(&str, &str)] = &[
    ("nonzero", "FillRule::Winding"),
    ("even_odd", "FillRule::EvenOdd"),
];

/// `stroke_cap:` on a `path`: how each open end of the stroke is drawn, one spelling per `LineCap` variant.
pub const STROKE_CAP_VALUES: &[(&str, &str)] = &[
    ("butt", "LineCap::Butt"),
    ("round", "LineCap::Round"),
    ("square", "LineCap::Square"),
];

/// `cursor:` — the pointer's shape over a box, one spelling per `Cursor` variant.
///
/// A closed set **or** an expression, because a cursor is as often picked as it is written: `cursor:col_resize` on one strip and `cursor:(along(axis))` on the strip that could run either way.
///
/// Followed: an expression that reads state gives the box the cursor it yields now.
pub const CURSOR_VALUES: &[(&str, &str)] = &[
    ("default", "Cursor::Default"),
    ("pointer", "Cursor::Pointer"),
    ("crosshair", "Cursor::Crosshair"),
    ("grab", "Cursor::Grab"),
    ("grabbing", "Cursor::Grabbing"),
    ("col_resize", "Cursor::ColResize"),
    ("row_resize", "Cursor::RowResize"),
    ("ew_resize", "Cursor::EwResize"),
    ("ns_resize", "Cursor::NsResize"),
    ("nwse_resize", "Cursor::NwseResize"),
    ("nesw_resize", "Cursor::NeswResize"),
    ("move", "Cursor::Move"),
    ("text", "Cursor::Text"),
    ("not_allowed", "Cursor::NotAllowed"),
    ("wait", "Cursor::Wait"),
];

/// `raster:` — how samples meet the pixel grid, for a glyph and for a picture alike.
pub const RASTER_VALUES: &[(&str, &str)] =
    &[("smooth", "Raster::Smooth"), ("pixel", "Raster::Pixel")];

/// `font_weight:` — the OpenType weight axis, named.
///
/// One spelling per step, where there were sixteen for nine values: `semibold`, `semi-bold` and `demibold` were one weight, and a synonym is cost with nothing bought. `heavy` for 900 rather than CSS's `black`, because `font_weight` is writable on a container now and `col font_weight:black color:black` would be two meanings of one word on one line.
pub const FONT_WEIGHT_VALUES: &[(&str, &str)] = &[
    ("thin", "100"),
    ("extralight", "200"),
    ("light", "300"),
    ("normal", "400"),
    ("medium", "500"),
    ("semibold", "600"),
    ("bold", "700"),
    ("extrabold", "800"),
    ("heavy", "900"),
];

/// `font_family:` — a CSS-style generic, one spelling per bare `FontFamily` variant.
///
/// A closed set **or** an expression, the same ladder [`CURSOR_VALUES`] takes: a name here is the variant it names (`font_family:monospace`), and anything else — a quoted face, a `$theme` read, a hand-built `FontFamily::stack(…)` — is the author's own value. Quoting one of these names (`font_family:"monospace"`) means the same thing as writing it bare: the DSL's names are Telar's own vocabulary, not CSS text, so there is only one way to ask for the generic.
pub const FONT_FAMILY_VALUES: &[(&str, &str)] = &[
    ("sans_serif", "FontFamily::SansSerif"),
    ("serif", "FontFamily::Serif"),
    ("monospace", "FontFamily::Monospace"),
    ("system_ui", "FontFamily::SystemUi"),
    ("cursive", "FontFamily::Cursive"),
    ("fantasy", "FontFamily::Fantasy"),
];

/// `font_style:` — the slant of the face.
///
/// Three-valued where the markup had a bare `italic` flag, because the shaper has modeled oblique all along and nothing could ask for it.
pub const FONT_STYLE_VALUES: &[(&str, &str)] = &[
    ("normal", "FontStyle::Normal"),
    ("italic", "FontStyle::Italic"),
    ("oblique", "FontStyle::Oblique"),
];

/// The easings a `transition(…)` clause names, beside `cubic_bezier(…)` and `steps(…)`, which take numbers.
pub const EASING_VALUES: &[(&str, &str)] = &[
    ("linear", "motion::Easing::Linear"),
    ("ease_in", "motion::Easing::EaseIn"),
    ("ease_out", "motion::Easing::EaseOut"),
    ("ease_in_out", "motion::Easing::EaseInOut"),
];

/// Where the plateaus of a `steps(n, position)` easing jump.
pub const STEP_POSITION_VALUES: &[(&str, &str)] = &[
    ("jump_start", "motion::StepPosition::JumpStart"),
    ("jump_end", "motion::StepPosition::JumpEnd"),
    ("jump_none", "motion::StepPosition::JumpNone"),
    ("jump_both", "motion::StepPosition::JumpBoth"),
];

/// `decoration_style:` — how the underline and the strike-through are drawn.
pub const DECORATION_STYLE_VALUES: &[(&str, &str)] = &[
    ("solid", "::telar::DecorationStyle::Solid"),
    ("wavy", "::telar::DecorationStyle::Wavy"),
];

/// `text_case:` — the case text is shown in, paired with the `TextCase` variant each spelling is.
pub const TEXT_CASE_VALUES: &[(&str, &str)] = &[
    ("upper", "TextCase::Upper"),
    ("lower", "TextCase::Lower"),
    ("capitalize", "TextCase::Capitalize"),
    ("none", "TextCase::AsWritten"),
];

/// `text_wrap:` — whether text wraps into its box or keeps one line.
///
/// Named apart from the container's `wrap:`, which is flex-wrap.
pub const TEXT_WRAP_VALUES: &[(&str, &str)] =
    &[("wrap", "TextWrap::Wrap"), ("nowrap", "TextWrap::NoWrap")];

/// `text_align:` — where the lines sit inside the text's own box, as against a container's `align:`, which places the box among its siblings.
pub const TEXT_ALIGN_VALUES: &[(&str, &str)] = &[
    ("start", "TextAlign::Start"),
    ("center", "TextAlign::Center"),
    ("end", "TextAlign::End"),
    ("justify", "TextAlign::Justify"),
];

/// What an attribute's value has to be for its key to mean anything, so a value outside it is a build error on the attribute instead of a property quietly dropped or quietly defaulted.
///
/// The counterpart to [`tag_attr_keys`]: that answers which keys a tag has, this answers what those keys take. A key absent from [`value_kind`] carries a value only rustc can judge — a string, a callback, an expression — and is left alone.
#[derive(Clone, Copy)]
pub enum ValueKind {
    /// A closed set of spellings, each paired with the Rust name it generates. Also the completion list.
    Keywords(&'static [(&'static str, &'static str)]),
    /// A closed set of spellings *or* a number, for the one axis that is genuinely both: an OpenType weight *is* a number, and the names are the nine steps of it everyone actually writes. Like a [`Number`](Self::Number), the number may be any Rust expression that yields one (`$theme.font_weight_strong`, a constant, a parenthesized expression), but a bare lowercase word is always a spelling.
    KeywordsOrNumber(&'static [(&'static str, &'static str)]),
    /// A closed set of spellings, or any Rust expression yielding the value they name, for a value a component works out from its props: `role:(Role::Heading(level))`. A bare lowercase word is always a spelling.
    KeywordsOrExpression(&'static [(&'static str, &'static str)]),
    /// A number: a literal, a `50%`, a fraction of the surface on a length (`50sw`, `50sh`, `50smin`, `50smax`), a length in a box's own text on a `row`, `col`, `grid` or `box` (`0.5em` of its size, `1lh` of the height one line of it takes, also inside an expression: `(1lh + $pad * 2)`), or any Rust expression that yields one.
    Number,
    /// A yes or a no: the bare key, `true`/`false`, or any Rust expression that yields one. Only the first three are literals — the rest is read, so a style carrying one re-resolves from what it reads.
    Boolean,
    /// One number per edge: a single value, or the CSS 2/3/4-value shorthand.
    Edges,
    /// A color: a hex literal, `transparent`, a `$signal`, or any Rust expression that yields one.
    Color,
    /// The columns of a grid: a count, which may be any Rust expression that yields one, or the list of their sizes.
    Columns,
}

/// Which way the value of an attribute goes between the box and what surrounds it, which its key says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    /// A function the box calls to tell of what happened: `on_press`.
    Handler,
    /// A signal of the author's that the box writes and nothing else should: `track_rect`.
    Written,
    /// A signal the box both reads and writes, named for the state it holds: `value`.
    Bound,
    /// What the box is given: a word, a number, an expression it follows as it reads.
    Reading,
}

/// What a `$` read in the value of an attribute the box is given (`Flow::Reading`) comes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateRead {
    /// The box takes the value again as the state changes.
    Followed,
    /// Refused where it is written, since the value decides what is built: what to write instead.
    Refused(&'static str),
    /// Taken once because of what the attribute means, and why.
    Once(&'static str),
}

/// What to write in place of a `$` read in a value a box is built from.
const BUILD_ANOTHER: &str = "build one for each value in an `if` or a `match`";

/// What to write in place of a `$` read of a handle, which a box holds for as long as it stands.
const NAME_THE_HANDLE: &str = "name it without the `$`";

/// One attribute of one tag: its spelling, what its value has to be, and what it does.
///
/// The single entry the whole DSL vocabulary is described by. Completion lists [`key`](Self::key), the emitter validates against [`kind`](Self::kind), and hover, the tags' docs pages and `cargo telar docs` show [`takes`](Self::takes) and [`doc`](field@Self::doc) — so a key cannot be offered by the editor without the build knowing what it takes, nor without saying what it does.
#[derive(Clone, Copy)]
pub struct AttrSpec {
    /// The attribute's spelling in the markup.
    pub key: &'static str,
    /// Which way its value goes.
    pub flow: Flow,
    /// What becomes of a value that reads state.
    pub state: StateRead,
    /// What the value has to be, or `None` when only rustc can judge it — a string, a callback, an arbitrary expression.
    pub kind: Option<ValueKind>,
    /// What the attribute does.
    pub doc: &'static str,
}

/// An attribute that does not say yet what it does, which no table takes: [`doc`](Self::doc) makes it an [`AttrSpec`].
#[derive(Clone, Copy)]
struct Undescribed(AttrSpec);

impl Undescribed {
    const fn doc(self, doc: &'static str) -> AttrSpec {
        AttrSpec { doc, ..self.0 }
    }
}

impl AttrSpec {
    const fn of(key: &'static str, kind: Option<ValueKind>) -> Undescribed {
        Undescribed(Self {
            key,
            flow: Flow::Reading,
            state: StateRead::Followed,
            kind,
            doc: "",
        })
    }

    const fn flowing(key: &'static str, flow: Flow) -> Undescribed {
        Undescribed(Self {
            flow,
            ..Self::free(key).0
        })
    }

    const fn handler(key: &'static str) -> Undescribed {
        Self::flowing(key, Flow::Handler)
    }

    const fn written(key: &'static str) -> Undescribed {
        Self::flowing(key, Flow::Written)
    }

    const fn bound(key: &'static str) -> Undescribed {
        Self::flowing(key, Flow::Bound)
    }

    /// A key whose value only rustc can judge.
    const fn free(key: &'static str) -> Undescribed {
        Self::of(key, None)
    }

    const fn num(key: &'static str) -> Undescribed {
        Self::of(key, Some(ValueKind::Number))
    }

    const fn color(key: &'static str) -> Undescribed {
        Self::of(key, Some(ValueKind::Color))
    }

    const fn edges(key: &'static str) -> Undescribed {
        Self::of(key, Some(ValueKind::Edges))
    }

    const fn boolean(key: &'static str) -> Undescribed {
        Self::of(key, Some(ValueKind::Boolean))
    }

    /// A key that is the assertion itself: writing it turns the thing on, and a condition in parentheses turns it on where that holds as the box is built. See [`FLAG_VALUES`].
    const fn flag(key: &'static str) -> Undescribed {
        Undescribed(
            Self::of(key, Some(ValueKind::KeywordsOrExpression(FLAG_VALUES)))
                .0
                .built_with(BUILD_ANOTHER),
        )
    }

    const fn keywords(
        key: &'static str,
        table: &'static [(&'static str, &'static str)],
    ) -> Undescribed {
        Self::of(key, Some(ValueKind::Keywords(table)))
    }

    const fn keywords_or_number(
        key: &'static str,
        table: &'static [(&'static str, &'static str)],
    ) -> Undescribed {
        Self::of(key, Some(ValueKind::KeywordsOrNumber(table)))
    }

    const fn keywords_or_expression(
        key: &'static str,
        table: &'static [(&'static str, &'static str)],
    ) -> Undescribed {
        Self::of(key, Some(ValueKind::KeywordsOrExpression(table)))
    }

    /// A key whose value decides what is built, so a `$` read in it is refused, saying to write `instead`.
    const fn built_with(self, instead: &'static str) -> Self {
        Self {
            state: StateRead::Refused(instead),
            ..self
        }
    }

    /// A key that takes its value once by what it means, because of `why`.
    const fn read_once(self, why: &'static str) -> Self {
        Self {
            state: StateRead::Once(why),
            ..self
        }
    }

    /// What the value is written as, in the words an author reads: the spellings the key takes, or the kind of value it wants.
    pub fn takes(&self) -> String {
        let spellings = |table: &'static [(&'static str, &'static str)]| {
            table
                .iter()
                .map(|(name, _)| match name.is_empty() {
                    true => "no value",
                    false => *name,
                })
                .collect::<Vec<_>>()
                .join(" | ")
        };
        match self.kind {
            Some(ValueKind::Keywords(table)) => spellings(table),
            Some(ValueKind::KeywordsOrNumber(table)) => {
                format!("{} | a number", spellings(table))
            }
            Some(ValueKind::KeywordsOrExpression(table)) => {
                format!("{} | an expression", spellings(table))
            }
            Some(ValueKind::Number) => "a number".to_string(),
            Some(ValueKind::Boolean) => "true | false".to_string(),
            Some(ValueKind::Edges) => "one number, or one per edge".to_string(),
            Some(ValueKind::Color) => "a color".to_string(),
            Some(ValueKind::Columns) => "a count | a list of sizes".to_string(),
            None => match self.flow {
                Flow::Handler => "a handler".to_string(),
                Flow::Written | Flow::Bound => "a signal, named bare".to_string(),
                Flow::Reading => "a value".to_string(),
            },
        }
    }
}

/// The spec for `tag`'s `key`, or `None` when the tag does not take it.
///
/// A component tag has no table of its own — its keys are `Props` fields, which rustc checks — but the layout and paint attributes written on one still mean what they mean on a container, so it is read against `box`.
pub fn attr_spec(tag: &str, key: &str) -> Option<AttrSpec> {
    if key == WITH_ATTR && !matches!(tag, "children" | "view") {
        return Some(WITH);
    }
    if key == SLOT_ATTR {
        return Some(SLOT);
    }
    if key == HANDED_ATTR {
        return Some(HANDED);
    }
    if !is_builtin_tag(tag) {
        if let Some(spec) = COMPONENT_INSTANCE_ATTRS.iter().find(|spec| spec.key == key) {
            return Some(*spec);
        }
        if STATE_STYLE_KEYS.contains(&key) {
            return None;
        }
        if is_part_style_key(key) {
            return Some(PART_STYLE);
        }
    }
    let lens = if is_builtin_tag(tag) { tag } else { "box" };
    tag_attr_specs(lens)
        .into_iter()
        .find(|spec| spec.key == key)
}

/// What a built-in attribute is said of, for a component call that names one its props do not have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AttributeOwner {
    /// Text, on the `text` itself or on any box around it.
    Text,
    /// A box.
    Box,
    /// One tag alone, the first that takes it.
    Tag(&'static str),
}

/// What the attribute `key` is said of, or `None` when no built-in tag takes it.
pub(crate) fn attribute_owner(key: &str) -> Option<AttributeOwner> {
    let taken_by = |tag: &str| tag_attr_specs(tag).iter().any(|spec| spec.key == key);
    if is_inheritable_text_attr(key) {
        return Some(AttributeOwner::Text);
    }
    if taken_by("box") {
        return Some(AttributeOwner::Box);
    }
    builtin_tags()
        .iter()
        .map(|(tag, _)| *tag)
        .find(|tag| taken_by(tag))
        .map(AttributeOwner::Tag)
}

/// The value schema of `tag`'s `key`, or `None` when the key takes a free-form value.
///
/// Tag-aware because one key takes more on one tag than on another: `stroke_width` is a number per edge on a box and one plain number on a `path`, and a `text` says fewer roles than a box. That distinction lives in the per-tag tables rather than here, so a key and its schema cannot be added in different places.
pub fn value_kind(tag: &str, key: &str) -> Option<ValueKind> {
    attr_spec(tag, key).and_then(|spec| spec.kind)
}

/// One line on what `tag`'s `key` does, for hover and completion detail.
pub fn attr_doc(tag: &str, key: &str) -> Option<&'static str> {
    attr_spec(tag, key).map(|spec| spec.doc)
}

/// Whether `key` is one of the declarative affine transform attributes (see `container::transform_call`, which gates `.with_transform` emission on exactly this set).
pub fn is_transform_attr(key: &str) -> bool {
    TRANSFORM_ATTRS.iter().any(|spec| spec.key == key)
}

/// Whether `key` is a text property that flows down the tree, so a container may name it for everything beneath it and a leaf takes what it did not name itself.
///
/// The same set on a container and on a `text`, which is the point: `font_size:11` means one thing, and where it is written decides how far it reaches rather than what it says. Absent from it are the properties that clamp *one* paragraph — `max_lines`, `ellipsis` — which would be nonsense applied to a subtree, and which [`renderer_core::Declared`] has no way to spell for the same reason.
pub fn is_inheritable_text_attr(key: &str) -> bool {
    INHERITABLE_TEXT_ATTRS.iter().any(|spec| spec.key == key)
}

/// The Rust name a keyword spelling generates, or `None` when the set does not contain it.
pub fn keyword(
    table: &'static [(&'static str, &'static str)],
    value: &str,
) -> Option<&'static str> {
    table
        .iter()
        .find(|(name, _)| *name == value)
        .map(|(_, rust)| *rust)
}

/// The text properties that flow down the tree. See [`is_inheritable_text_attr`].
const INHERITABLE_TEXT_ATTRS: &[AttrSpec] = &[
    AttrSpec::num("font_size").doc(
        "The size of the text: pixels (`24`), a multiple of the inherited size (`1.5em`) or a fraction of the surface (`22sw`, `10sh`, `5smin`, `5smax`), the number before a unit also written as a parenthesized expression (`(scale)em`). On a `text`, `fit(60%)` instead sets its one line to a width: a percentage of the box holding it, a length (`fit(480)`, `fit(40sw)`) or an expression yielding a `FitWidth`, with an optional cap, `fit(60%, max_height:56sh)`. The line scales whole, tracking in `em` included, and never wraps; see docs/surface-size.md.",
    ),
    AttrSpec::free("font_family").doc(
        "A generic (sans_serif|serif|monospace|system_ui|cursive|fantasy, bare or quoted), a quoted face (\"Inter\"), a quoted comma list for an ordered fallback (\"Inter, sans_serif\"), or any expression yielding a FontFamily.",
    ),
    AttrSpec::keywords_or_number("font_weight", FONT_WEIGHT_VALUES).doc("How heavy the glyphs are: a name, or a number from 1 to 1000 as the face's weight axis takes it."),
    AttrSpec::keywords("font_style", FONT_STYLE_VALUES).doc("The slant of the glyphs: `normal`, `italic`, a face drawn as one, or `oblique`, the upright face slanted."),
    AttrSpec::color("color").doc("The color of the glyphs, or an `Option` of one whose `None` keeps what the text inherits."),
    AttrSpec::keywords_or_expression("text_align", TEXT_ALIGN_VALUES).doc("Where the lines stand in the text's own box: at its `start` (the default), `center` or `end`, or `justify`, every line but the last spread to fill it; or an expression yielding a `TextAlign`. A box around the text places it with `align:` instead."),
    AttrSpec::keywords_or_expression("text_wrap", TEXT_WRAP_VALUES).doc("Whether text goes on in another line where its box ends, `wrap` (the default), or stays on one whatever its width, `nowrap`, or an expression yielding a `TextWrap`, followed as it reads."),
    AttrSpec::num("line_height").doc("How tall each line is, as a multiple of the size of the text: `line_height:1.5`. The face's own where it is not written."),
    AttrSpec::num("letter_spacing").doc("What each glyph is moved on by past its own width: pixels, `em` of the text's size or a fraction of the surface."),
    AttrSpec::keywords("raster", RASTER_VALUES).doc("How glyphs meet the pixel grid, and the pictures under a box that says it: `smooth` (the default), or `pixel`, each glyph on whole pixels with no blended edge, as a face drawn for a pixel grid wants, and each pixel of a picture a hard-edged square."),
    AttrSpec::free("font_variation").doc(
        "Where the face sits on its variation axes: `font_variation:(wght 650, wdth $w)`, each a four-letter tag and a value that may read state. Replaces what it inherits, and `wght` wins over `font_weight`. Animates with `transition(font_variation 300ms)`.",
    ),
    AttrSpec::free("font_features").doc(
        "Which OpenType features are on: `font_features:(tnum, liga 0, ss01)`; a tag named alone is turned on. Replaces what it inherits.",
    ),
    AttrSpec::keywords("text_case", TEXT_CASE_VALUES).doc(
        "The case the text is shown in, whatever case it is written in: `upper`, `lower`, `capitalize` (each word's first letter) or `none`. Mapped by the rules of the text's `lang:` (Turkish dots its capital İ), measured as shown on every target, and read out as written. An `input` keeps the case it was typed in.",
    ),
    AttrSpec::boolean("underline").doc(
        "Draws a line under the glyphs: bare, `true`/`false`, or a `$`-reading expression, so `underline:$hovered` follows the pointer. Its offset, thickness and color are the font's own and the text's unless `underline_offset`, `decoration_thickness` and `decoration_color` say otherwise.",
    ),
    AttrSpec::boolean("strikethrough").doc(
        "Draws a line through the glyphs, where the face says a strike-through lies: bare, `true`/`false`, or a `$`-reading expression, so `strikethrough:$done` follows state. It takes the underline's style, thickness and color, as a document draws both lines alike, and may be drawn with an underline.",
    ),
    AttrSpec::keywords("decoration_style", DECORATION_STYLE_VALUES).doc(
        "How the underline and the strike-through are drawn: `solid`, the default, or `wavy`, the mark a checker leaves under what it says is wrong. A terminal draws its one underline for either.",
    ),
    AttrSpec::num("underline_offset").doc(
        "How far below the baseline the underline's top edge sits, as CSS `text-underline-offset`: pixels, `em` of the text's size (`0.18em`) or a fraction of the surface.",
    ),
    AttrSpec::num("decoration_thickness").doc(
        "How thick the underline and the strike-through are: pixels, `em` of the text's size or a fraction of the surface; never thinner than a device pixel.",
    ),
    AttrSpec::color("decoration_color")
        .doc("The color of the underline and the strike-through; the text's own when it names none."),
];

/// The transform attributes, appended to every container's key set. See [`is_transform_attr`].
const TRANSFORM_ATTRS: &[AttrSpec] = &[
    AttrSpec::free("rotate").doc("Turns the box by this many degrees, drawing it turned where it is laid out: nothing beside it moves."),
    AttrSpec::free("scale").doc("Draws the box this many times its size, about its `transform_origin`, with nothing beside it moving: 1 is its own."),
    AttrSpec::free("scale_x").doc("Draws the box this many times its width, over `scale`."),
    AttrSpec::free("scale_y").doc("Draws the box this many times its height, over `scale`."),
    AttrSpec::free("translate_x").doc("Draws the box this many pixels across from where it is laid out, with nothing beside it moving."),
    AttrSpec::free("translate_y").doc("Draws the box this many pixels down from where it is laid out, with nothing beside it moving."),
    AttrSpec::free("transform_origin").doc(
        "The point `rotate` and `scale` pivot on: `transform_origin:start`, `center` (the default) or `end` along the writing direction with the vertical middle, or a pair `transform_origin:(x y)` of start|center|end or fractions of the box (0 is the inline-start and top edge, 1 the inline-end and bottom edge) that may read state. `start` and `end` swap sides in right-to-left text. Moves the pivot only, and is ignored on a terminal, which does not transform.",
    ),
];

/// Where a box sits in the `grid` holding it, carried by every box a grid can hold.
const GRID_ITEM_ATTRS: &[AttrSpec] = &[
    AttrSpec::num("col_at").doc(
        "The column line of its `grid` the box starts at, counted from 1, or from the end where negative; where it is not written the box takes the next free place, in the order the boxes are written. A whole number, or an expression yielding an `i16`, followed as it reads: `col_at:(line())` for a box that moves among the columns while the order it is written in stays. Boxes at one line of both axes share a cell and stand over one another, the later on top. Read only on a box a `grid` holds directly.",
    ),
    AttrSpec::num("row_at").doc(
        "The row line of its `grid` the box starts at: `col_at`, along the other axis.",
    ),
    AttrSpec::free("col_span").doc(
        "How many of its `grid`'s columns the box takes, a whole number; one where it is not written. Read only on a box a `grid` holds directly.",
    ),
    AttrSpec::free("row_span").doc(
        "How many of its `grid`'s rows the box takes, a whole number; one where it is not written. Read only on a box a `grid` holds directly.",
    ),
];

/// What clamps one paragraph and would be nonsense applied to a subtree, which is why these are a `text`'s alone rather than [`INHERITABLE_TEXT_ATTRS`].
const TEXT_ONLY_ATTRS: &[AttrSpec] = &[
    AttrSpec::keywords_or_expression("role", TEXT_ROLE_VALUES).doc(
        "What the paragraph is, beyond text: a heading (`h1`–`h6`), or an expression yielding a `Role` that describes it (`role:(Role::Heading(level))`).",
    ),
    AttrSpec::free("max_lines").doc(
        "The most lines the paragraph shows, a whole number: what runs past them is cut, or ends in an ellipsis with `ellipsis`.",
    ),
    AttrSpec::boolean("ellipsis").doc(
        "Ends the last line `max_lines:` leaves in an ellipsis where the text is cut: bare, or only while `ellipsis:(…)` reads true.",
    ),
    AttrSpec::boolean("shimmer").doc(
        "Moves the glyphs as the theme's `loading_motion` moves a placeholder, in step with every one on the surface: a pulse lightens the text's own ink and brings it back, a shimmer sends a band of it lightened across from the side the text starts at, once each theme `loading_period`. Bare, `true`/`false`, or a `$`-reading expression, so `shimmer:$running` stops once the work is done. What says a label names work still under way, such as \"Thinking…\" or a file still uploading. Held still, in the text's ink, while the person asked for less motion or the theme's `loading_motion` is still; the text is read as ever.",
    ),
    AttrSpec::free("spans").doc(
        "Restyles runs of the text by byte range: an expression yielding a `Vec<Span>`, each a range and the text properties it declares over the text's own. Re-read when what it reads changes, so the runs follow the text: matches, mentions, highlighted tokens. For a fixed paragraph written in pieces, `span` children read better.",
    ),
    AttrSpec::free("transition").doc(
        "Animates a property on change: `transition(prop dur [easing|spring(k,c)])`, comma-separated for several. Easing is linear|ease_in|ease_out|ease_in_out|cubic_bezier(a,b,c,d)|steps(n[, position]); see docs/animations.md.",
    ),
];

/// Every attribute `tag` accepts, with what each one takes and what it does.
///
/// The authority the rest of the vocabulary is read off: [`tag_attr_keys`] projects the spellings for completion, [`value_kind`] reads the schema, [`attr_doc`] the prose. Mirrors the per-tag attribute handling in `crate::view`; a component tag (not built-in) takes its `Props` fields, so it returns nothing.
pub fn tag_attr_specs(tag: &str) -> Vec<AttrSpec> {
    let layout = || -> Vec<AttrSpec> {
        layout_parts(tag)
            .iter()
            .flat_map(|part| part.attrs().iter().copied())
            .collect()
    };
    let with = |extra: &[AttrSpec]| {
        let mut specs = layout();
        specs.extend_from_slice(extra);
        specs.extend_from_slice(ACCESSIBILITY_ATTRS);
        specs
    };
    match tag {
        // A `text` is a leaf in a flex box, so it takes the layout keys that place it among its siblings.
        "text" => {
            let mut specs = with(INHERITABLE_TEXT_ATTRS);
            specs.extend_from_slice(TEXT_ONLY_ATTRS);
            specs.extend([SELECTABLE, COPIES, COPIED_AS, KEPT_WITH_WORD]);
            specs
        }
        // A run of a paragraph: the text properties it restyles itself with, the ground it is drawn on, where it links and the reading set above it. It is laid out as part of its `text`, so it takes no layout keys.
        "span" => {
            let mut specs = INHERITABLE_TEXT_ATTRS.to_vec();
            specs.push(AttrSpec::color("fill").doc(
                "Draws the run on a ground of its own, across the height of each line it takes: what was searched for, words set apart. One color, or an `Option` of one for a ground shown only sometimes; a run takes no gradient there.",
            ));
            specs.push(AttrSpec::free("to").doc(
                "Makes the run a link inside its paragraph: a typed route, `page_anchor(\"name\")` or `external(\"https://…\")`. An `<a href>` in a document; followed on a tap elsewhere.",
            ));
            specs.push(PREFETCH);
            specs.push(AttrSpec::free("ruby").doc(
                "Sets a reading above the run, its ruby (furigana): `\"かんじ\"`, interpolating `{…}`, or an expression that is a `String` or an `Option<String>`, re-read when the `$` values it reads change. The run stays on one line, its line grows to hold the reading, and a screen reader hears the reading after the run. A terminal writes it after the run in parentheses.",
            ));
            specs
        }
        // Spliced children own their own style, so the placeholder takes no layout or paint keys.
        "children" => vec![
            AttrSpec::free("with").doc(
                "The value a `Template` prop is built with where it is placed, `children props.row with:node`, as the call that handed it names it in `with:`. A `Children` prop takes none.",
            ).built_with(NAME_THE_HANDLE),
            AttrSpec::free("in").doc(
                "A `Context` the placed children read with `use_context`, while they are built and whenever they draw or handle an event later. A `Membership` is handed with `member_of:` instead.",
            ).built_with(NAME_THE_HANDLE),
            AttrSpec::free("member_of").doc(
                "A `Membership` the placed children read with `use_membership`, never a `Context`: the group they are members of, as a field's control or a toolbar's items are. Unlike `in:`, content drawn apart from where it is declared, an overlay's or a layer's, is built outside it, so a menu opened from a member holds no members.",
            ).built_with(NAME_THE_HANDLE),
        ],
        "view" => vec![AttrSpec::free(WITH_ATTR).doc(
            "The values the named view is handed, in the order its header names them: `view channel with:(\"H\", hue)` for `[view \"channel\" with:(label: &'static str, value: RwSignal<f32>)]`, or one alone, `with:hue`. The compiler holds each to its type.",
        ).built_with(NAME_THE_HANDLE)],
        // box/col/row/grid share one paint set; grid adds its track keys.
        "grid" => {
            let mut specs = with(CONTAINER_PAINT);
            specs.extend_from_slice(TRANSFORM_ATTRS);
            specs.push(DIR);
            specs.extend_from_slice(INHERITABLE_TEXT_ATTRS);
            specs.push(AttrSpec::of("cols", Some(ValueKind::Columns)).doc(
                "The columns the grid places its children in, required on every `grid`: a count of equal columns (`cols:3`, `cols:$count`, or `cols:(count)` for any expression yielding a `u16`, where a 0 read while the application runs is one column), each a whole number of pixels, all widening together as the grid does and the few pixels left over split to either side; sizes (`cols(240 25sw 1fr auto)`), each in pixels, a fraction of the surface, a share of the room left (`fr`), `auto`, the width of what it holds, giving some up where there is no room, `content`, that width and never less, or `minmax(160 1fr)`, a length it is never under and the size it takes past it; or `cols(fill 260)`, as many columns at least 260 wide as fit, sharing the room left, and `cols(fit 260)` the same with the columns nothing fills folded away. Children take the columns in order, a new row starting when one is full. Boxes that only run side by side are a `row`.",
            ));
            specs.extend_from_slice(GRID_ITEM_ATTRS);
            specs.push(PRESENCE);
            specs.extend([SELECTABLE, COPIES, COPIED_AS, KEPT_WITH_WORD]);
            specs
        }
        "col" | "row" | "box" => {
            let mut specs = with(CONTAINER_PAINT);
            specs.extend_from_slice(TRANSFORM_ATTRS);
            specs.push(DIR);
            specs.extend_from_slice(INHERITABLE_TEXT_ATTRS);
            // A box is a grid *item* wherever its parent is a grid, so it carries the placement keys.
            specs.extend_from_slice(GRID_ITEM_ATTRS);
            specs.push(AttrSpec::boolean("contents").doc(
                "Bare, or only while `contents:(…)` reads true, the box laid out by its other keys while it does not. Takes the box out of layout, keeping what it holds in it: each is laid out by the box holding this one, as if held there directly, so a `grid` places them in its own columns. Its own box is the smallest covering them, where it is hit, drawn and read, so it takes no sizes, padding, gap or alignment. What a row of cells a reader hears as one needs, `box role:row contents`, its cells lined up with every other row's.",
            ));
            specs.push(AttrSpec::free("anchored").doc(
                "Sets the box beside a target inside an `overlay`, re-read as the box is laid out and drawn: an expression yielding an `Anchored`, `anchored:(Anchored::below(anchor).gap(4))` under the box whose `track_node_id:` writes `anchor`, `Anchored::at(point)` under a point. The box is laid out at the overlay's top-left, as large as what it holds up to the room it has beside its target, and drawn beside it, on the other side where the asked-for one is too small, or on the other axis where neither holds it and the `Anchored` names a side there (`.or(Side::End)`). A stroke that starts on it is its own. Takes no `rotate`, `scale` or `translate`.",
            ));
            specs.push(AttrSpec::written("track_side").doc(
                "Writes which side of its target an `anchored:` box is on into a signal of `Option<Side>`, named bare (`track_side:side`): the side asked for, or the one it flipped or turned to for want of room; `None` while its target is not laid out. What the box draws an arrow at the edge facing its target by, or squares the corners toward it. Needs `anchored:` on the same box.",
            ));
            specs.push(PRESENCE);
            specs.extend([SELECTABLE, COPIES, COPIED_AS, KEPT_WITH_WORD]);
            specs
        }
        // `radius` rounds the picture itself; a leaf takes no other paint key. Its `alt` names it, in place of `a11y_label`.
        "image" => {
            let mut specs = with(&[
                AttrSpec::free("src").doc(
                    "The picture: a quoted path to a file the build bakes, a decoded `ImageData`, or where a load of one stands (an `ImageSource`, or an asset loader's state), in which case the theme's loading placeholder of the picture's size stands in while it loads, and a quiet box showing `alt` where it cannot be had.",
                ),
                AttrSpec::free("alt").doc(
                    "What the picture shows, in words: the name a reader hears it by, and what stands in for it where it cannot be had. Required, because only the author knows it: `alt:\"\"` says the picture only decorates, and a reader steps over it.",
                ),
                AttrSpec::keywords("fit", FIT_VALUES).doc("How the picture is scaled into its box: `contain` (the default) shows all of it, `cover` fills the box and cuts what runs past, `fill` stretches it, `contain_integer` scales it by whole numbers alone, and `tile` repeats it at its own size."),
                AttrSpec::keywords("raster", RASTER_VALUES).doc("How the picture is sampled when it is drawn at another size: `smooth`, or `pixel`, each of its pixels a hard-edged square, as pixel art wants. As the boxes around it say where it is not written, and `smooth` where none does."),
                AttrSpec::edges("radius").doc("Rounds the corners the picture is cut to, in pixels, as a box's `radius` does."),
                AttrSpec::flag("priority").doc("Marks the picture as wanted with the page, as a hero or a cover is: a document fetches it first, at once rather than as it nears the view."),
                COPIES,
                COPIED_AS,
                KEPT_WITH_WORD,
            ]);
            specs.extend(
                CONTAINER_PAINT
                    .iter()
                    .filter(|spec| spec.key.starts_with("radius_")),
            );
            specs.retain(|spec| spec.key != A11Y_LABEL_ATTR);
            specs
        }
        // `keep` names the kept scroll position, so a remounted tree reopens where it was.
        "scroll" => {
            let mut specs = with(&[
                AttrSpec::free("keep")
                    .doc(
                        "Keeps where the view is under this name, a word or a quoted string, so a scroll built again under it reopens where the reader left it.",
                    )
                    .built_with("write one scroll for each name in an `if` or a `match`"),
                AttrSpec::edges("arrival_margin").doc(
                    "How far short of each edge of its view the scroll stops what it brings into view (an anchor arrived at, a selection followed, a control focused), for a bar drawn over that strip: one number, or the CSS shorthand as `scroll-padding` takes it (`arrival_margin:\"40 0 0\"`). `arrival_margin_top` and its siblings name one edge. A document makes it the element's `scroll-padding`; every other target stops its own reveals there.",
                ),
                AttrSpec::edges("arrival_margin_top").doc("How far short of the top edge of the view the scroll stops what it brings into view, over `arrival_margin`."),
                AttrSpec::edges("arrival_margin_end").doc("How far short of the end edge of the view the scroll stops what it brings into view, over `arrival_margin`."),
                AttrSpec::edges("arrival_margin_bottom").doc("How far short of the bottom edge of the view the scroll stops what it brings into view, over `arrival_margin`."),
                AttrSpec::edges("arrival_margin_start").doc("How far short of the start edge of the view the scroll stops what it brings into view, over `arrival_margin`."),
                AttrSpec::edges("arrival_margin_x").doc("How far short of both edges across of the view the scroll stops what it brings into view, over `arrival_margin`."),
                AttrSpec::edges("arrival_margin_y").doc("How far short of the top and the bottom edges of the view the scroll stops what it brings into view, over `arrival_margin`."),
                AttrSpec::flag("fade_edges").doc(
                    "Fades the content toward each edge of the view past which there is more of it, so a row or a column that runs on shows that it does: from unseen at the edge to whole the theme's `scroll_fade` in, and never deeper than the content still runs past that edge, so the fade grows as the view leaves an end and is gone at it. Right to left a row opens at its right end with only its left edge faded. Nothing fades while the content fits, and the bars and the keyboard's ring stay whole over it.",
                ),
                AttrSpec::flag("drag_scrolls").doc(
                    "Lets a mouse move the content by dragging it, as a finger does: once a press on the content has moved past the drag threshold the content follows the pointer, the press is no longer what it landed on, and letting go carries it on and comes to rest at a snap point as a lifted finger does. A press that something inside drags itself, a slider or a row being reordered, stays that one's. For a row of cards or a gallery a mouse is expected to slide; off by default, so a press dragged across the content selects text. The same on every target: in a document Telar moves the box's own scroll under the mouse, and the browser glides it to where it comes to rest.",
                ),
                AttrSpec::flag("wheel_scrolls_sideways").doc(
                    "Moves the content sideways for a vertical turn of the wheel while it has nowhere to go down, for a row of tabs, tags or attachments that a mouse with one wheel could otherwise move only by dragging or by its bar: turning the wheel toward the reader goes on toward the end of the line, leftward right to left. Off by default, so a block that only scrolls sideways lets the page around it take the wheel.",
                ),
                AttrSpec::flag("reserve_bar").doc(
                    "Keeps the vertical bar's width beside the content while there is more of it than shows, the content laid out that much narrower and the bar up for as long: for rows whose far edge says something a floating bar would cover.",
                ),
                AttrSpec::written("track_viewport").doc(
                    "Writes the scroll's viewport into a signal of `Option<ScrollViewport>`, named bare (`track_viewport:view`), as the scroll is built, and withdraws it with the scroll: what code outside it reads its offset by, and brings a box into view with.",
                ),
                AttrSpec::keywords_or_expression("role", ROLE_VALUES).doc(
                    "Makes the scroll itself the control of this role, for a list, a tree or a menu whose items a cursor walks while the keyboard stays on the control: a Tab stop whether or not its content overflows, which a reader meets as one element. A role a person operates, by name, or an expression yielding one, re-read when what it reads changes, or an `Option` of one, `None` as the scroll is built being a plain scroll.",
                ),
                AttrSpec::flag("presented").doc(
                    "With `role:`, a control that is announced and never takes focus: the list a combobox opens, whose keyboard stays on the combobox that `controls:` it.",
                ),
                AttrSpec::free("stop_while").doc(
                    "With `role:`, makes the scroll a Tab stop only while it reads true, re-read when what it reads changes: one of the panels of a control, of which only the one holding the keyboard is a stop.",
                ),
                AttrSpec::handler("on_key").doc(
                    "With `role:`, hears the keys pressed while the scroll holds focus, those its role keeps and those `consumes_keys:` adds; one it answers `true` for does not also scroll.",
                ),
                AttrSpec::free("consumes_keys").doc(
                    "With `role:`, the keys and chords the control keeps on top of those of its role, named as a box's `consumes_keys:` names them.",
                ),
                AttrSpec::handler("on_focus").doc(
                    "With `role:`, told `true` as the control takes the keyboard and `false` as it loses it.",
                ),
                AttrSpec::free("active_descendant").doc(
                    "With `role:`, the item the cursor rests on while the keyboard stays on the control, which a reader announces as it moves: an expression yielding an `Option<FocusId>`.",
                ),
                AttrSpec::flag("multiselectable").doc(
                    "With `role:`, says the control lets more than one of its items be chosen at once.",
                ),
                AttrSpec::free("focus_ring").doc(
                    "With `role:`, the ring the control wears while the keyboard reached it, in place of the theme's, re-read when what it reads changes: an expression yielding an `Option<FocusRing>`, `None` where the item the cursor rests on wears it.",
                ),
                AttrSpec::written("track_focus_id").doc(
                    "With `role:`, writes the id the control holds focus by into a signal of `Option<FocusId>`, named bare, and withdraws it with the scroll.",
                ),
                AttrSpec::flag("bars_hidden").doc(
                    "Draws no bars over the view, for a scroll moved by controls of its own, as a carousel's slides are by its Previous, Next and dots: a press where a bar would stand reaches the content, and the wheel, the keys and a finger still scroll it.",
                ),
                AttrSpec::keywords_or_expression("snap_x", SNAP_VALUES).doc(
                    "Makes the view come to rest at snap points across: one for each box the scroll holds directly, with its `start`, `center` or `end` at that part of the view the `arrival_margin` leaves, the start and the end of a line read in its direction. A finger, a touchpad or a dragged bar let go of, and a wheel once it stops, take it to the point it lands on: thrown as fast as the theme's `motion_swipe_speed`, on to the next point the way it went, and slower, to the nearest; a notch of the wheel and an arrow key go to the next point that way. It gets there over the theme's `motion_long`, at once under reduced motion. An item longer than the view lets it rest anywhere it fills the view. A part worked out when the scroll is built is an expression yielding an `Align`. One of `snap_x` and `snap_y`.",
                ).built_with(BUILD_ANOTHER),
                AttrSpec::keywords_or_expression("snap_y", SNAP_VALUES).doc(
                    "Makes the view come to rest at snap points down: `snap_x`, along the other axis.",
                ).built_with(BUILD_ANOTHER),
                AttrSpec::flag("snap_near").doc(
                    "Comes to rest at a snap point only when the view would stop within a third of it, and where it stops otherwise, for a feed whose items line up when they are near to.",
                ),
                AttrSpec::flag("snap_several").doc(
                    "Lets a fling carry the view past as many snap points as its speed takes it, coming to rest at the one nearest where it would have stopped, in place of one point at a time.",
                ),
                AttrSpec::free("snap_every").doc(
                    "Comes to rest at the first of each run of this many boxes the scroll holds, in the order they are written, in place of at each one: `snap_every:3` for a row moved a page of three at a time, the boxes between coming to rest with the first of their run. A whole number, at least one, re-read when what it reads changes: `snap_every:(page())` for a page that holds fewer on a narrow surface.",
                ),
                AttrSpec::bound("snapped").doc(
                    "Binds the snap point the view rests at, counted from the first, to a signal of `usize` named bare (`snapped:page`) or any `Binding<usize>`: written as the view comes to rest at one, and the view taken to the one written there. Before the scroll is laid out, it opens there.",
                ),
                AttrSpec::written("track_snap_count").doc(
                    "Writes how many snap points the view has into a signal of `usize`, named bare: `track_snap_count:pages`. Items that come to rest at the same place count once, so a row whose last items fit in the view together has fewer points than items.",
                ),
                AttrSpec::boolean("follow_end").doc(
                    "Makes the view follow the end of its content down the view while it is at it, for a log, a terminal, a feed or a conversation: content that grows leaves the end in view. Anything that moves the view away from the end lets go, the reader's wheel, finger, keys, bar or selection as much as a jump the app asks for; reaching the end again takes it up again. While a press is held on the view, content arriving does not move it. `follow_end:(…)` follows only while what it reads is true.",
                ),
                AttrSpec::bound("following").doc(
                    "Binds whether the view follows its end to a signal of `bool` named bare (`following:live`) or any `Binding<bool>`: written as it takes it up and lets it go, and the view taken to the end when `true` is written there, as a button to the latest line does. Needs `follow_end`.",
                ),
                AttrSpec::keywords_or_expression("open_at", OPEN_AT_VALUES).doc(
                    "Where the view opens, the first time its content is laid out: `start` (the default), `end`, or an expression naming the anchor to open with at the top of the view, `open_at:(last_turn())`, at the end when what runs from it to the end fits in the view. Read once. A scroll reopened at a place `keep:` kept opens where the reader left it instead.",
                ).read_once("a view opens once, and `following:` or a scroll of its own moves it from then on"),
                AttrSpec::written("track_page_anchors").doc(
                    "Writes the anchors whose boxes show in the view into a signal of `Vec<Arc<str>>`, named bare: `track_page_anchors:seen`, in the order a reader comes to them. The view is the part the `arrival_margin` leaves.",
                ),
            ]);
            for spec in specs.iter_mut().filter(|spec| spec.key == A11Y_LABEL_ATTR) {
                *spec = AttrSpec::free(A11Y_LABEL_ATTR).doc(
                    "The name a reader hears for the scroll while it is a Tab stop of its own: while its content overflows and nothing inside it is a stop. A scroll that fits, or is scrolled by moving through the controls in it, stays nameless, so the box around it is not announced twice. A quoted string, `t!(…)`, or an expression reading `$state`.",
                );
            }
            specs.extend([SELECTABLE, COPIES, COPIED_AS, KEPT_WITH_WORD]);
            specs
        }
        "canvas" => with(&[AttrSpec::free("paint")
            .doc(
                "What draws the picture: a closure `|rect| …` answering what to draw in the box it is handed, run again as the state it reads changes, or the name of one.",
            )
            .built_with("read the state inside the closure, which runs again as it changes"), COPIES, COPIED_AS, KEPT_WITH_WORD]),
        // `input` amends the text style the tree declared, so it takes the same inheritable keys a `text` does.
        "input" => {
            let mut specs = with(&[
                AttrSpec::bound("value").doc("Binds the text the field holds to a signal of `String`, named bare (`value:draft`), or any `Binding<String>`: written as the person types, and shown as the application writes it."),
                AttrSpec::free("placeholder").doc(
                    "The muted hint shown while the field is empty: a quoted string interpolating `{…}`, `t!(…)`, or an expression, re-read when what it reads changes.",
                ),
                AttrSpec::handler("on_submit").doc("Runs as Enter is pressed in the field, where its `lines:` leaves Enter to it."),
                AttrSpec::handler("on_cancel").doc("Runs as Escape is pressed in the field, just before it lets the keyboard go."),
                AttrSpec::free("secret").doc(
                    "Draws a dot in place of every character, for a password or a PIN: the value keeps what was typed, a reader hears the dots, and nothing can be copied or cut out of it. Bare, always; or while an expression reads true, re-read when what it reads changes (`secret:(!$shown)`), so a person can see what they typed, the field then shown, heard and copied from as any other.",
                ),
                AttrSpec::flag("overwrites_when_full").doc(
                    "Types over the characters after the caret once the field holds its `max_chars`, as a code typed into a row of cells does: while the cap leaves room what is typed pushes what follows along as in any field, so a full field still takes a character typed inside it.",
                ),
                AttrSpec::flag("content_hidden").doc(
                    "Draws none of what the field holds, its caret or its selection, leaving them to what is drawn around it, as a code typed into a row of cells draws each character in its own cell. It still takes keys, presses and the platform's text entry, and a reader still hears what it holds.",
                ),
                AttrSpec::flag("select_on_focus").doc(
                    "Selects all the field holds each time it takes focus, so what is typed replaces it, as a part of a date typed one after another does.",
                ),
                AttrSpec::flag("select_on_press").doc(
                    "Selects all the field holds on every press, wherever it lands, so what is typed next replaces it whole, as a part of a date pressed and typed into does: a press never places the caret inside it or starts a selection dragged across it.",
                ),
                AttrSpec::free("characters").doc(
                    "The characters the field takes, read as each arrives: an expression yielding a `Characters` (`Characters::Digits`). Any other typed, pasted, composed by an input method or set by a reader is left out; the keyboard a platform raises follows `text_kind:`.",
                ),
                AttrSpec::free("text_kind").doc(
                    "The kind of text the field holds, re-read when what it reads changes: an expression yielding a `TextKind` (`TextKind::Email`), for which a platform raises the keyboard that types it, one with an `@` or the digits. An address, a phone number or a number reads left to right on a right-to-left page too, as a box with `dir:ltr` does, its `placeholder` in the direction of its own first letter. It lets in any character; `characters:` filters.",
                ),
                AttrSpec::free("max_chars").doc(
                    "The most characters the field takes, read as each arrives: an expression yielding a `usize`. What is typed, pasted, composed or set past it is left out, so the field never takes more; what it already holds stays where the most comes down.",
                ),
                AttrSpec::free("autofill").doc(
                    "What the platform may offer to fill the field with, re-read when what it reads changes: an expression yielding an `Autofill` (`Autofill::OneTimeCode`). A document names it in the field's `autocomplete`.",
                ),
                AttrSpec::free("letter_case").doc(
                    "The case the field keeps letters in, read as each arrives: an expression yielding a `LetterCase` (`LetterCase::Upper`). A letter typed, pasted or composed in another goes in turned into it, so the value holds what the field shows; a document raises capitals on the keyboard.",
                ),
                AUTOFOCUS,
                AttrSpec::flag("focus_when_built").doc(
                    "Gives the field the keyboard as it is built, so a surface that exists to be typed into, a search opened on a key or a value edited in place on a page, is typed into rather than clicked into first. Apart from `autofocus`, which marks where a layer around the field lands the keyboard as it opens.",
                ),
                // Says which id the field holds the keyboard under.
                AttrSpec::written("track_focus_id").doc("Writes the id the field holds the keyboard by into a signal of `Option<FocusId>`, named bare: what a label or a list of suggestions names the field with."),
                AttrSpec::free("lines").doc(
                    "How many lines the field holds, decided when it is built: an expression yielding a `Lines`. `Lines::One` (the default) never wraps and runs `on_submit` on Enter; `Lines::Several { wrap, tab_key, enter_key }` grows with the rows it is drawn in and says whether a long line wraps, what Tab does and whether Enter breaks the line or runs `on_submit`.",
                ).built_with(BUILD_ANOTHER),
                AttrSpec::handler("on_key").doc(
                    "Hears the keys pressed while the field holds the keyboard, before the field acts on it: a closure `|key, modifiers| …` answering `true` to take the key, or an `Option` of one a component may not have been handed. It is offered the keys the field keeps, those it edits with, and those `consumes_keys:` names.",
                ),
                AttrSpec::free("consumes_keys").doc(
                    "Keys and chords the field's `on_key:` answers on top of those the field keeps, named as a box's `consumes_keys:` names them (`tab`, `paging`, `alt+down`) or a `$`-reading expression that yields a `ConsumedKeys`, re-read every frame: the hook is offered no other key, and a document target keeps exactly these and the field's own from the page.",
                ),
                AttrSpec::handler("on_paste").doc(
                    "Hears the paste about to happen, however it was asked for: a closure taking a `PasteRequest` and answering a `PasteAnswer`, or an `Option` of one a component may not have been handed. Without it the field inserts what was pasted.",
                ),
                AttrSpec::free("described").doc(
                    "What a reader says after the field's name, role and state, as help rather than identity, re-read when what it reads changes: an expression yielding an `Option<String>`.",
                ),
                AttrSpec::free("invalid").doc(
                    "Says what the field holds fails its checks while it reads true, re-read when what it reads changes; give the reason with `described:`.",
                ),
                AttrSpec::free("required").doc(
                    "Says the field must be filled in before what it belongs to is submitted while it reads true, re-read when what it reads changes.",
                ),
                AttrSpec::free("active_descendant").doc(
                    "The suggestion a cursor rests on while the keyboard stays in the field, which a reader announces as it moves, re-read when what it reads changes: an expression yielding an `Option<FocusId>`.",
                ),
                AttrSpec::free("controls").doc(
                    "The list of suggestions the field opens, re-read when what it reads changes: an expression yielding an `Option<FocusId>`.",
                ),
                AttrSpec::free("described_by").doc(
                    "The box whose words a reader hears after the field's own description, wherever it is drawn, re-read when what it reads changes: a note beside the field's label, by the `track_node_id:` of the box that holds it. An expression yielding an `Option<NodeId>`.",
                ),
                AttrSpec::free("accent").doc(
                    "The color the caret and the selection are drawn in, re-read when what it reads changes: a field marked in its tone. An expression yielding an `Option<Color>`; while it is `None`, as it is when the attribute is left out, the caret takes the text's own color and the selection the theme's `selection` band.",
                ),
                AttrSpec::keywords("role", INPUT_ROLE_VALUES).doc(
                    "`spinbutton` makes the field a number typed as text, which a reader steps and sets whole: say its reading with `valued:`, how a step moves it with `on_step:` and how it takes a value with `on_assign:`. `combobox` makes a field of one line one whose text filters a list of choices it opens: say whether the list shows with `expanded:` and what opens it with `on_open:`, and point a reader at it with `controls:` and `active_descendant:`. A field takes no other role.",
                ),
                AttrSpec::free("expanded").doc(
                    "With `role:combobox`, whether the list the field opens shows, re-read when what it reads changes.",
                ),
                AttrSpec::handler("on_open").doc(
                    "With `role:combobox`, what opens the list: a closure taking nothing, or a `Handler` of one, run on a primary press on the field once the press has put the caret, and when a reader activates the field once it has taken the keyboard.",
                ),
                AttrSpec::free("valued").doc(
                    "With `role:spinbutton`, the number a reader hears the field hold, re-read when what it reads changes: an expression yielding an `Option<NumericValue>`.",
                ),
                AttrSpec::handler("on_step").doc(
                    "With `role:spinbutton`, how a step a reader asks for moves the number: a closure taking a `Step` and answering whether it moved.",
                ),
                AttrSpec::handler("on_assign").doc(
                    "With `role:spinbutton`, how the field takes a value a reader sets whole: a closure taking a `&Value` and answering whether it took it.",
                ),
                AttrSpec::handler("on_scrub").doc(
                    "Hears a drag across the field, once past the slop of a click, in place of selecting: a closure taking a `Scrub`, each move's travel and then `Ended`, or `Canceled` when Escape, another button or the window losing focus gives the drag up and what it changed goes back, or an `Option` of one. A press still puts the caret and a double-click still selects.",
                ),
                AttrSpec::written("track_text").doc(
                    "Mirrors the text the field draws, its own `font_size` included, into a signal of `BoxText`, written bare (`track_text:held`): the size and line heights a box around it sizes itself from.",
                ),
            ]);
            specs.extend_from_slice(INHERITABLE_TEXT_ATTRS);
            specs
        }
        "svg" => with(&[
            AttrSpec::free("src").doc("The picture: a quoted path to an `.svg` the build bakes, or an expression yielding one, re-read when what it reads changes."),
            AttrSpec::color("color").doc("The one color the whole picture is drawn in, in place of its own, followed as it reads: how an icon takes its ink from the theme."),
            AttrSpec::num("stroke_width").doc(
                "How wide every stroke the picture draws is, over the widths it was drawn with and in the same units. A picture with no stroke, for every shape of it is filled or it uses a filter, a mask, a pattern or another feature that is drawn as pixels, is drawn as it is, which the bake warns of.",
            ),
            AttrSpec::boolean("stroke_in_pixels").doc(
                "Whether `stroke_width:` is a width in px, and the dashes of a stroke are as long, whatever size the picture is drawn at, rather than in the units it was drawn in, which grow with it.",
            ),
            AttrSpec::keywords("fit", FIT_VALUES).doc("How the picture is scaled into its box: `contain` (the default) shows all of it, `cover` fills the box and cuts what runs past, `fill` stretches it, `contain_integer` scales it by whole numbers alone, and `tile` repeats it at its own size."),
            COPIES,
            COPIED_AS,
            KEPT_WITH_WORD,
        ]),
        "overlay" => with(&[
            AttrSpec::flag("click_through").doc(
                "Takes no pointer of its own and holds no keyboard: a press, a hover or a scroll anywhere but on what it holds reaches the page behind it, and the page keeps its focus. For something shown because the pointer is near, such as a tooltip's bubble, which `anchored:` sets beside its trigger. It closes only when the view takes it out, so it refuses `on_dismiss:` and `press_away:`.",
            ),
            AttrSpec::flag("disclosed").doc(
                "With `on_dismiss:`, an overlay holding what the control it is `owned_by` discloses over the page, as a navigation menu's panel under its item: modeless, it leaves the keyboard where it is as it opens, so a pointer resting on that control opens it without moving focus; it takes only a press on its own boxes, its stops come right after that control's, before whatever follows it, Escape and Back reach it only while the keyboard is inside it or on that control, and a press anywhere else closes it as it goes down unless `press_away:` says otherwise. It needs `owned_by:`, and refuses `modality:` and `click_through`.",
            ),
            AttrSpec::handler("on_dismiss").doc(
                "What closes the overlay: a closure taking the `CloseRequest` a person made, or a `Handler` of one, run on Escape and Back and, as `press_away:` says, on a press away from what it holds, as its `cause()` says; it closes the overlay, or keeps it open with `hold()`. The overlay then takes the keyboard as it opens, unless it is `disclosed`, onto the first stop inside it unless what it holds took the keyboard itself, showing it there only as the focus it takes over showed it, and gives the keyboard back as it goes.",
            ),
            AttrSpec::keywords_or_expression("modality", MODALITY_VALUES).doc(
                "With `on_dismiss:`, what the overlay does to the page around it: `modal`, the default, takes every press, holds Tab inside it and leaves a reader nothing else to hear; `modeless` takes only a press on its own boxes, lets Tab walk out into the page and back, its stops after the page's, hears Escape and Back only while the keyboard is inside it or on the control it is `owned_by`, and leaves the page heard, for a panel worked on beside the page. Or an expression yielding a `Modality`.",
            ).built_with(BUILD_ANOTHER),
            AttrSpec::keywords_or_expression("press_away", PRESS_AWAY_VALUES).doc(
                "With `on_dismiss:`, what a press away from what the overlay holds does: `dismisses_on_release` runs `on_dismiss` as Escape does once a press both begun and let go away from it is over, so a press can be taken back and a finger that scrolls closes nothing; `dismisses_on_press` runs it as the button goes down, as a menu closes; and `holds` keeps the overlay up, for a dialog that asks for an answer. A modal overlay holds the press on its backdrop; under a modeless one it still reaches the page. The default is the modality's, `dismisses_on_release` for a modal overlay and `holds` for a modeless one, but `dismisses_on_press` for a `disclosed` one. Or an expression yielding a `PressAway`.",
            ).built_with(BUILD_ANOTHER),
            AttrSpec::free("owned_by").doc(
                "The control the overlay was opened from: the signal its `track_node_id:` writes, written bare, or an expression yielding a `NodeId`, an `Option` of one or a memo of one, re-read when what it reads changes. A reader still hears it while the overlay holds the keyboard, Escape reaches the overlay while that control is shown, and a `disclosed` overlay's stops come right after it.",
            ),
        ]),
        "lazy" => with(&[AttrSpec::free("when").doc("Whether what it holds shows: built the first time this reads true, then kept, shown and hidden as it changes.")]),
        "mask" | "outlet" => with(&[]),
        // A `path`'s stroke is one plain width, not the four `crate::edges` collects for a box, and `fill_rule` is a keyword rather than paint.
        "path" => with(&[
            COPIES,
            COPIED_AS,
            KEPT_WITH_WORD,
            AttrSpec::free("d").doc(
                "The shape, as SVG path data: `M`, `L`, `H`, `V`, `C`, `Q`, `A` and `Z`, absolute in capitals and relative in lower case. Read when the view is built, so a command it does not know is a build error on this line.",
            ),
            AttrSpec::free("view_box").doc(
                "The rectangle of `d`'s coordinates that is drawn, as `\"min_x min_y width height\"`: it is scaled, keeping its proportions, to the largest size that fits the path's box and centered in it, so `view_box:\"0 0 24 24\"` draws an icon at whatever size the box is. The box is the view box's size unless `width` or `height` says otherwise. Without it, `d` is drawn in the box's own pixels and the box takes the size the shape reaches.",
            ),
            AttrSpec::color("fill").doc("The color the inside of the shape is painted with; nothing is where it is not written."),
            AttrSpec::color("stroke").doc(
                "The color the outline is drawn in. `$text.ink` is the ink of the text around the path, so a drawn mark follows a region that declares its own.",
            ),
            AttrSpec::num("stroke_width").doc(
                "How wide the `stroke` is, in pixels whatever the `view_box` scale. Without it, the theme's strong border width, the width a checkbox's frame takes.",
            ),
            AttrSpec::keywords("stroke_cap", STROKE_CAP_VALUES).doc(
                "How each open end of the `stroke` is drawn: `butt`, the default, stops at the end; `round` and `square` reach half the stroke's width past it.",
            ),
            AttrSpec::free("stroke_dash").doc(
                "Draws the `stroke` in dashes: lengths that alternate drawn and skipped, drawn first, separated by spaces or commas. `stroke_dash:\"1 4\"` is a dotted line; an odd list repeats, as in SVG. Every target dashes it except the terminal, which draws a dashed or dotted line character.",
            ),
            AttrSpec::free("stroke_dash_offset").doc(
                "How far into the `stroke_dash` pattern the stroke starts, a plain number; a positive one shifts the dashes back along the path.",
            ),
            AttrSpec::keywords("fill_rule", FILL_RULE_VALUES).doc("Which parts of a shape that crosses itself are inside: `nonzero` (the default), wherever the outline winds around, or `even_odd`, where a line from the point crosses it an odd number of times."),
        ]),
        _ => layout(),
    }
}

/// Completion attribute keys for `tag`: the spellings [`tag_attr_specs`] carries.
pub fn tag_attr_keys(tag: &str) -> Vec<&'static str> {
    tag_attr_specs(tag)
        .into_iter()
        .map(|spec| spec.key)
        .collect()
}

#[cfg(test)]
#[path = "registry.test.rs"]
mod tests;

/// The roles an application may name on a box, and the variant each one is.
///
/// Written here rather than derived from `semantics-core` because the transpiler emits a *path*, and a path is not something a runtime value can produce. Kept beside the tag tables for the same reason they are here: tooling offers these as completions, and an unknown one is a diagnostic rather than a box that silently means nothing.
pub const ROLE_VALUES: &[(&str, &str)] = &[
    ("group", "Group"),
    ("banner", "Banner"),
    ("navigation", "Navigation"),
    ("main", "Main"),
    ("complementary", "Complementary"),
    ("contentinfo", "ContentInfo"),
    ("article", "Article"),
    ("section", "Section"),
    ("form", "Form"),
    ("search", "Search"),
    ("namedgroup", "NamedGroup"),
    ("h1", "Heading(::telar::HeadingLevel::One)"),
    ("h2", "Heading(::telar::HeadingLevel::Two)"),
    ("h3", "Heading(::telar::HeadingLevel::Three)"),
    ("h4", "Heading(::telar::HeadingLevel::Four)"),
    ("h5", "Heading(::telar::HeadingLevel::Five)"),
    ("h6", "Heading(::telar::HeadingLevel::Six)"),
    ("list", "List"),
    ("listitem", "ListItem"),
    ("dialog", "Dialog"),
    ("alertdialog", "AlertDialog"),
    ("button", "Button"),
    ("link", "Link(::telar::Link { destination: None })"),
    ("checkbox", "CheckBox"),
    ("radiogroup", "RadioGroup"),
    ("radio", "Radio"),
    ("switch", "Switch"),
    ("tablist", "TabList"),
    ("tab", "Tab"),
    ("tabpanel", "TabPanel"),
    ("menu", "Menu"),
    ("menuitem", "MenuItem"),
    ("menuitemcheckbox", "MenuItemCheckBox"),
    ("menuitemradio", "MenuItemRadio"),
    ("listbox", "ListBox"),
    ("option", "Option"),
    ("combobox", "ComboBox"),
    ("slider", "Slider"),
    ("spinbutton", "SpinButton"),
    ("progressbar", "ProgressBar"),
    ("meter", "Meter"),
    ("tree", "Tree"),
    ("grid", "Grid"),
    ("row", "Row"),
    ("rowgroup", "RowGroup"),
    ("gridcell", "GridCell"),
    ("columnheader", "ColumnHeader"),
    ("rowheader", "RowHeader"),
    ("treeitem", "TreeItem"),
    ("treegrid", "TreeGrid"),
    ("toolbar", "Toolbar"),
    ("menubar", "MenuBar"),
    ("splitter", "Splitter"),
    ("separator", "Separator"),
    ("status", "Status"),
    ("log", "Log"),
    ("label", "Label"),
    ("keyboardinput", "KeyboardInput"),
    ("disclosure", "Disclosure"),
];

/// The roles an application may name on a box, as [`ROLE_VALUES`].
pub fn role_values() -> &'static [(&'static str, &'static str)] {
    ROLE_VALUES
}

/// The variant `name` spells, or `None` for a word nothing answers to.
pub fn role_variant(name: &str) -> Option<&'static str> {
    role_values()
        .iter()
        .find(|(spelling, _)| *spelling == name)
        .map(|(_, variant)| *variant)
}

#[cfg(test)]
#[path = "registry.builders.test.rs"]
mod builder_tests;

#[cfg(test)]
#[path = "registry.naming.test.rs"]
mod naming_tests;

#[cfg(test)]
#[path = "registry.role.test.rs"]
mod role_tests;

#[cfg(test)]
#[path = "registry.vocabulary.test.rs"]
mod vocabulary_tests;

/// The names of keys and groups `consumes_keys:` takes, and the `ConsumedKeys` constant each one is; a letter, a digit, a function key and punctuation are spelled through [`key_expression`] instead.
///
/// Written here for the same reason as [`ROLE_VALUES`]: the transpiler emits a path. `every_key_name_is_one_the_runtime_reads` holds it to `ConsumedKeys::named`.
pub const KEY_VALUES: &[(&str, &str)] = &[
    ("tab", "TAB"),
    ("space", "SPACE"),
    ("enter", "ENTER"),
    ("backspace", "BACKSPACE"),
    ("up", "ARROW_UP"),
    ("down", "ARROW_DOWN"),
    ("left", "ARROW_LEFT"),
    ("right", "ARROW_RIGHT"),
    ("pageup", "PAGE_UP"),
    ("pagedown", "PAGE_DOWN"),
    ("home", "HOME"),
    ("end", "END"),
    ("escape", "ESCAPE"),
    ("delete", "DELETE"),
    ("arrows", "ARROWS"),
    ("vertical_arrows", "VERTICAL_ARROWS"),
    ("horizontal_arrows", "HORIZONTAL_ARROWS"),
    ("activation", "ACTIVATION"),
    ("paging", "PAGING"),
    ("edges", "EDGES"),
    ("scrolling", "SCROLLING"),
    ("characters", "CHARACTERS"),
    ("all_but_tab", "ALL_BUT_TAB"),
    ("none", "EMPTY"),
];

/// The modifiers a chord named in `consumes_keys:` may hold, and the `ChordModifiers` constant each one is; `every_key_name_is_one_the_runtime_reads` holds it to `ChordModifiers::named`.
pub const MODIFIER_VALUES: &[(&str, &str)] = &[
    ("ctrl", "CTRL"),
    ("alt", "ALT"),
    ("shift", "SHIFT"),
    ("meta", "META"),
];

/// The expression `name` spells in `consumes_keys:`: a key or a group as its `ConsumedKeys` constant, a character or a function key as the set of it, or a chord of either, after the modifiers held with it (`alt+home`, `ctrl+k`), as that set made a chord; `None` for a word nothing answers to.
pub fn key_expression(name: &str) -> Option<String> {
    let (held, key) = match name.rsplit_once('+') {
        Some((held, key)) => (Some(held), key),
        None => (None, name),
    };
    let keys = match keyword(KEY_VALUES, key) {
        Some(constant) => format!("::telar::ConsumedKeys::{constant}"),
        None => single_key_expression(key)?,
    };
    let Some(held) = held else {
        return Some(keys);
    };
    let modifiers = held
        .split('+')
        .map(|modifier| {
            keyword(MODIFIER_VALUES, modifier)
                .map(|constant| format!("::telar::ChordModifiers::{constant}"))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(format!("{keys}.chord({})", modifiers.join(" | ")))
}

/// A character as `ConsumedKeys::character` of it, or a function key as `ConsumedKeys::function_key` of its number, for a name `ConsumedKeys::named` reads as that one key.
fn single_key_expression(name: &str) -> Option<String> {
    use semantics_core::ConsumedKeys;
    if let Some(c) = ConsumedKeys::character_named(name) {
        return Some(format!("::telar::ConsumedKeys::character({c:?})"));
    }
    let number = name.strip_prefix('f')?.parse::<u8>().ok()?;
    (ConsumedKeys::named(name) == Some(ConsumedKeys::function_key(number)))
        .then(|| format!("::telar::ConsumedKeys::function_key({number})"))
}

#[cfg(test)]
#[path = "registry.keys.test.rs"]
mod keys_tests;

#[cfg(test)]
#[path = "registry.blend.test.rs"]
mod blend_tests;

#[cfg(all(test, feature = "transpile"))]
#[path = "registry.values.test.rs"]
mod values_tests;

#[cfg(all(test, feature = "transpile"))]
#[path = "registry.layout.test.rs"]
mod layout_tests;
