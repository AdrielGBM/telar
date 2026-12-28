[logic]
#[derive(Clone, PartialEq)]
pub struct Source {
    pub id: u32,
}

pub struct Props {
    pub source: Source,
}

[view]
text "{props.source.id}"
