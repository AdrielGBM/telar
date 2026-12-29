//! Writes one component for each layout attribute on each tag that takes it, and one without the attribute, for the tests to draw side by side.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use telar_transpiler::{builtin_tags, is_layout_attr, tag_attr_keys, transpile_source};

/// Where the box is drawn, with boxes beside it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Around {
    Row,
    Col,
    Grid,
    /// A scroll the test turns before it looks, with room before and after the box.
    Scroll,
}

/// How one attribute is written so that it has something to say: its values, any of which may be the one a tag already lays out by, the attributes that give it room to, and where the box is drawn.
struct Written {
    values: &'static [&'static str],
    beside: &'static str,
    around: Around,
}

const ROOM: &str = "width:120 height:80";
/// Room for two of the boxes a tag holds, whichever way it lays them out: as its size, or as the most of one on a tag as large as the surface.
const TWO: &str = "width:70 height:44 max_width:70 max_height:44";
const TWO_AND_WRAP: &str = "wrap width:70 height:44 max_width:70 max_height:44";

fn written(key: &str) -> Written {
    use Around::{Col, Grid, Row, Scroll};
    let (values, beside, around): (&'static [&'static str], _, _) = match key {
        "clip" => (&[""], "width:12 height:8", Row),
        "width" | "min_width" => (&["110"], "", Row),
        "height" | "min_height" => (&["110"], "", Col),
        "max_width" => (&["12"], "align:end", Row),
        "max_height" => (&["8"], "", Col),
        "main_size" | "min_main_size" => (&["110"], "axis:row", Row),
        "cross_size" | "min_cross_size" => (&["110"], "axis:col", Row),
        "max_main_size" => (&["12"], "axis:row", Row),
        "max_cross_size" => (&["12"], "axis:col", Row),
        "aspect" => (&["2", "0.5"], "width:110", Col),
        "shown" => (&["(false)"], "", Row),
        "basis" => (&["110"], "", Row),
        "grow" => (&["1"], "", Row),
        "shrink" => (&["0", "1"], "width:250", Row),
        "align_self" => (&["start", "center", "end", "stretch"], "", Row),
        "margin_start" | "margin_end" => (&["9"], "", Row),
        "margin_top" | "margin_bottom" => (&["9"], "", Col),
        "absolute" => (&["", "fill"], "", Row),
        "inset_start" | "inset_end" | "inset_top" | "inset_bottom" | "inset_main_start"
        | "inset_main_end" | "inset_cross_start" | "inset_cross_end" => (&["9"], "absolute", Row),
        "sticky" => (&[""], "inset_top:0", Scroll),
        "pad" | "pad_x" | "pad_y" | "pad_start" | "pad_end" | "pad_top" | "pad_bottom"
        | "pad_main" | "pad_cross" | "pad_main_start" | "pad_main_end" => (&["9"], ROOM, Row),
        "align" => (&["start", "center", "end", "stretch"], ROOM, Row),
        "justify" => (&["start", "center", "end", "between"], ROOM, Row),
        "axis" => (&["row", "col", "row_reverse"], ROOM, Row),
        "gap" | "gap_x" | "gap_y" => (&["9"], TWO_AND_WRAP, Row),
        "wrap" => (&[""], TWO, Row),
        "cols" => (&["3"], ROOM, Row),
        "col_span" | "row_span" => (&["2"], "", Grid),
        "col_at" | "row_at" => (&["3"], "", Grid),
        "contents" => (&[""], "", Grid),
        _ => panic!("say how `{key}:` is written so that what it does shows"),
    };
    Written {
        values,
        beside,
        around,
    }
}

/// The attributes `tag` cannot be written without or would not show without, and the lines it holds: boxes that leave room to stand elsewhere in, or, `filled`, one that takes all there is, so the room kept on any side of it shows.
fn subject(tag: &str, filled: bool) -> (&'static [&'static str], &'static [&'static str]) {
    const BOXES: &[&str] = &[
        "box fill:#d02020 width:30 height:20",
        "box fill:#20a020 width:30 height:20",
        "box fill:#2020d0 width:30 height:20",
    ];
    const FILLING: &[&str] = &["box fill:#d02020 width:100% height:100%"];
    let boxes = if filled { FILLING } else { BOXES };
    match tag {
        "box" | "row" | "col" | "layer" | "overlay" => (&[], boxes),
        "lazy" => (&["when:true"], boxes),
        "grid" if filled => (&["cols:1"], boxes),
        "grid" => (&["cols(30 30)"], boxes),
        "scroll" if filled => (
            &["bars_hidden", "open_at:end"],
            &[
                "col width:100%",
                "    box fill:#d02020 width:100% height:78",
            ],
        ),
        "scroll" => (
            &["bars_hidden"],
            &["col", "    box fill:#d02020 width:30 height:70"],
        ),
        "mask" if filled => (
            &[],
            &[
                "box fill:#ffffff width:300 height:300",
                "box fill:#d02020 width:100% height:100%",
            ],
        ),
        "mask" => (
            &[],
            &[
                "box fill:#ffffff width:200 height:200",
                "box fill:#d02020 width:30 height:20",
            ],
        ),
        "outlet" if filled => (&["filling"], &[]),
        "outlet" => (&["standing"], &[]),
        "text" => (&["\"Two words\"", "color:#d02020"], &[]),
        "input" => (&["value:(typed())", "color:#d02020", "width:60"], &[]),
        "image" => (&["src:(picture())", "alt:\"\"", "fit:fill"], &[]),
        "svg" => (&["src:(drawing())"], &[]),
        "path" => (
            &[
                "d:\"M0,0 L20,0 L20,20 L0,20 Z\"",
                "view_box:\"0 0 20 20\"",
                "stroke:#d02020",
                "stroke_width:6",
            ],
            &[],
        ),
        "canvas" => (&["paint:disc", "width:20", "height:20"], &[]),
        _ => panic!("say how a `{tag}` is written, with what it needs and what it holds"),
    }
}

const BEFORE: &str = "box fill:#808080 width:20 height:10";
const AFTER: &str = "box fill:#404040 width:20 height:10";

fn source(tag: &str, key: &str, value: Option<&str>) -> String {
    let taken = tag_attr_keys(tag);
    let written = written(key);
    let (needs, holds) = subject(tag, key.starts_with("pad"));
    let beside: Vec<&str> = written.beside.split(' ').collect();
    let named = |attribute: &str| {
        attribute
            .split([':', '('])
            .next()
            .unwrap_or_default()
            .to_string()
    };
    let mut attributes: Vec<String> = needs
        .iter()
        .copied()
        .filter(|need| !beside.iter().any(|other| named(other) == named(need)))
        // A box given both sides has none left to work out from the other.
        .filter(|need| key != "aspect" || named(need) != "height")
        .chain(beside.iter().copied())
        .filter(|attribute| {
            let named = named(attribute);
            let replaced = value.is_some() && named == key;
            let refused = is_layout_attr(&named) && !taken.contains(&named.as_str());
            !attribute.is_empty() && !replaced && !refused
        })
        .map(str::to_string)
        .collect();
    attributes.extend(value.map(|value| match value {
        "" => key.to_string(),
        value => format!("{key}:{value}"),
    }));
    let mut lines = vec![format!("{tag} {}", attributes.join(" "))];
    lines.extend(holds.iter().map(|line| format!("    {line}")));
    let (opens, before, after) = match written.around {
        Around::Row => ("row width:300 height:200 gap:35 align:start", BEFORE, AFTER),
        Around::Col => ("col width:300 height:270 gap:10 align:start", BEFORE, AFTER),
        Around::Grid => ("grid cols:3 width:300", BEFORE, AFTER),
        Around::Scroll => (
            "col",
            "box fill:#808080 width:20 height:30",
            "box fill:#404040 width:20 height:400",
        ),
    };
    let mut around = vec![opens.to_string(), format!("    {before}")];
    around.extend(lines.iter().map(|line| format!("    {line}")));
    let afters = if written.around == Around::Grid { 4 } else { 2 };
    around.extend(std::iter::repeat_n(format!("    {after}"), afters));
    if written.around == Around::Scroll {
        around
            .iter_mut()
            .for_each(|line| line.insert_str(0, "    "));
        around.insert(0, "scroll width:200 height:120 bars_hidden".to_string());
    }
    let made = match tag {
        "outlet" => "[logic]\nlet standing = standing()?;\nlet filling = filling()?;\n\n",
        _ => "",
    };
    format!("{made}[view]\n{}\n", around.join("\n"))
}

/// The components written so far, by what they were written from.
struct Components<'a> {
    dir: &'a Path,
    named: HashMap<String, String>,
    modules: String,
}

impl Components<'_> {
    fn of(&mut self, source: String) -> String {
        if let Some(name) = self.named.get(&source) {
            return name.clone();
        }
        let name = format!("drawn_{}", self.named.len());
        let code = transpile_source(&source, &name, None, None)
            .unwrap_or_else(|error| panic!("{error:?}\n{source}"))
            .rust_code;
        let path = self.dir.join(format!("{name}.rs"));
        std::fs::write(&path, code).expect("the build directory is written to");
        writeln!(self.modules, "#[path = {path:?}]\nmod {name};").expect("a string takes text");
        self.named.insert(source, name.clone());
        name
    }
}

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo names the build directory"));
    let mut components = Components {
        dir: &dir,
        named: HashMap::new(),
        modules: String::new(),
    };
    let mut shown = String::new();
    for (tag, _) in builtin_tags() {
        for key in tag_attr_keys(tag) {
            if !is_layout_attr(key) {
                continue;
            }
            let without_source = source(tag, key, None);
            let without = components.of(without_source.clone());
            write!(shown, "    Attribute {{ tag: {tag:?}, key: {key:?}, without: Drawn {{ source: {without_source:?}, build: || {without}::{without}({without}::{}Props {{}}) }}, with: &[", pascal(&without)).expect("a string takes text");
            for value in written(key).values {
                let source = source(tag, key, Some(value));
                let with = components.of(source.clone());
                write!(shown, "Drawn {{ source: {source:?}, build: || {with}::{with}({with}::{}Props {{}}) }}, ", pascal(&with)).expect("a string takes text");
            }
            shown.push_str("] },\n");
        }
    }
    let modules = components.modules;
    std::fs::write(
        dir.join("attributes.rs"),
        format!("{modules}\npub static ATTRIBUTES: &[Attribute] = &[\n{shown}];\n"),
    )
    .expect("the build directory is written to");
}

fn pascal(name: &str) -> String {
    name.split('_')
        .map(|word| word[..1].to_uppercase() + &word[1..])
        .collect()
}
