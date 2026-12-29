//! A value folded into the parts it is made of, for [`View::data`](super::View::data): read through `Serialize` straight into them, so its fields keep their order and one past the limit costs only being counted.

use std::borrow::Cow;
use std::fmt;

use serde::ser::{self, Serialize, Serializer};
use ui_tree::{PanelData, PanelNode, PanelText};

/// How many parts of a value are kept.
const MAX_PARTS: usize = 2_000;

pub(super) fn folded(label: String, value: &(impl Serialize + ?Sized)) -> PanelData {
    let mut parts = Parts::quoting(true);
    if let Err(Unreadable(why)) = value.serialize(Part::whole(&mut parts)) {
        parts = Parts::quoting(true);
        parts.add(0, Cow::Borrowed(""), || {
            format!("cannot be shown: {why}").into()
        });
    }
    PanelData {
        label,
        nodes: parts.kept,
        omitted: parts.omitted,
    }
}

/// Why a value would not be read.
#[derive(Debug)]
struct Unreadable(String);

impl fmt::Display for Unreadable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Unreadable {}

impl ser::Error for Unreadable {
    fn custom<T: fmt::Display>(message: T) -> Self {
        Self(message.to_string())
    }
}

struct Parts {
    kept: Vec<PanelNode>,
    omitted: usize,
    /// Whether text is quoted, which tells it from a number or a name; the text of a key is not.
    quoted: bool,
}

impl Parts {
    fn quoting(quoted: bool) -> Self {
        Self {
            kept: Vec::new(),
            omitted: 0,
            quoted,
        }
    }

    fn is_full(&self) -> bool {
        self.kept.len() >= MAX_PARTS
    }

    /// Adds a part, or counts it once there is no room, answering where it was put.
    fn add(
        &mut self,
        depth: usize,
        name: Cow<'static, str>,
        value: impl FnOnce() -> PanelText,
    ) -> Option<usize> {
        if self.is_full() {
            self.omitted += 1;
            return None;
        }
        self.kept.push(PanelNode {
            depth,
            name: name.into_owned(),
            value: value(),
        });
        Some(self.kept.len() - 1)
    }
}

/// Where the value being read goes among the parts.
struct Part<'a> {
    parts: &'a mut Parts,
    depth: usize,
    name: Cow<'static, str>,
}

impl<'a> Part<'a> {
    fn whole(parts: &'a mut Parts) -> Self {
        Self {
            parts,
            depth: 0,
            name: Cow::Borrowed(""),
        }
    }

    fn holds(self, value: impl FnOnce() -> PanelText) -> Result<(), Unreadable> {
        self.parts.add(self.depth, self.name, value);
        Ok(())
    }

    fn prints(self, value: impl fmt::Display) -> Result<(), Unreadable> {
        self.holds(|| value.to_string().into())
    }

    /// Opens a part made of others.
    fn opens(self, made: Made) -> Inside<'a> {
        let (value, brackets) = match made {
            Made::Named(name) => (name, None),
            Made::List => ("", Some(['[', ']'])),
            Made::Map => ("", Some(['{', '}'])),
        };
        let at = self.parts.add(self.depth, self.name, || value.into());
        Inside {
            parts: self.parts,
            depth: self.depth + 1,
            counted: at.zip(brackets),
            count: 0,
            key: Cow::Borrowed(""),
        }
    }
}

/// What a part made of others is told by: its name, or how many it has where it has none.
enum Made {
    Named(&'static str),
    List,
    Map,
}

/// A part whose own parts are being read.
struct Inside<'a> {
    parts: &'a mut Parts,
    depth: usize,
    /// Where the part is that says how many it has once they are read, and between what.
    counted: Option<(usize, [char; 2])>,
    count: usize,
    /// The key read last, whose value comes next.
    key: Cow<'static, str>,
}

impl Inside<'_> {
    fn named(
        &mut self,
        name: Cow<'static, str>,
        value: &(impl Serialize + ?Sized),
    ) -> Result<(), Unreadable> {
        self.count += 1;
        value.serialize(Part {
            parts: self.parts,
            depth: self.depth,
            name,
        })
    }

    fn placed(&mut self, value: &(impl Serialize + ?Sized)) -> Result<(), Unreadable> {
        let name = match self.parts.is_full() {
            true => Cow::Borrowed(""),
            false => Cow::Owned(self.count.to_string()),
        };
        self.named(name, value)
    }

    fn close(self) -> Result<(), Unreadable> {
        if let Some((at, [open, close])) = self.counted {
            self.parts.kept[at].value = format!("{open}{}{close}", self.count).into();
        }
        Ok(())
    }
}

/// What a key is called: its own text, or for one made of parts, what they are.
fn key_name(key: &(impl Serialize + ?Sized)) -> Result<String, Unreadable> {
    let mut parts = Parts::quoting(false);
    key.serialize(Part::whole(&mut parts))?;
    let texts: Vec<_> = parts
        .kept
        .into_iter()
        .map(|part| part.value.shown)
        .collect();
    Ok(match texts.as_slice() {
        [_, inside @ ..] if !inside.is_empty() => inside.join(", "),
        _ => texts.concat(),
    })
}

macro_rules! printed {
    ($($method:ident: $ty:ty),+ $(,)?) => {
        $(fn $method(self, value: $ty) -> Result<(), Unreadable> {
            self.prints(value)
        })+
    };
}

impl<'a> Serializer for Part<'a> {
    type Ok = ();
    type Error = Unreadable;
    type SerializeSeq = Inside<'a>;
    type SerializeTuple = Inside<'a>;
    type SerializeTupleStruct = Inside<'a>;
    type SerializeTupleVariant = Inside<'a>;
    type SerializeMap = Inside<'a>;
    type SerializeStruct = Inside<'a>;
    type SerializeStructVariant = Inside<'a>;

    printed!(
        serialize_bool: bool,
        serialize_i8: i8,
        serialize_i16: i16,
        serialize_i32: i32,
        serialize_i64: i64,
        serialize_i128: i128,
        serialize_u8: u8,
        serialize_u16: u16,
        serialize_u32: u32,
        serialize_u64: u64,
        serialize_u128: u128,
        serialize_f32: f32,
        serialize_f64: f64,
    );

    fn serialize_char(self, value: char) -> Result<(), Unreadable> {
        self.serialize_str(value.encode_utf8(&mut [0; 4]))
    }

    fn serialize_str(self, value: &str) -> Result<(), Unreadable> {
        let quoted = self.parts.quoted;
        self.holds(|| {
            let mut text = PanelText::from(value);
            if quoted {
                text.shown = format!("{:?}", text.shown);
            }
            text
        })
    }

    fn serialize_bytes(self, value: &[u8]) -> Result<(), Unreadable> {
        self.prints(format_args!("{} bytes", value.len()))
    }

    fn serialize_none(self) -> Result<(), Unreadable> {
        self.prints("None")
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<(), Unreadable> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<(), Unreadable> {
        self.prints("()")
    }

    fn serialize_unit_struct(self, name: &'static str) -> Result<(), Unreadable> {
        self.prints(name)
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
    ) -> Result<(), Unreadable> {
        self.prints(variant)
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<(), Unreadable> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<(), Unreadable> {
        let mut inside = self.opens(Made::Named(variant));
        inside.placed(value)?;
        inside.close()
    }

    fn serialize_seq(self, _len: Option<usize>) -> Result<Inside<'a>, Unreadable> {
        Ok(self.opens(Made::List))
    }

    fn serialize_tuple(self, _len: usize) -> Result<Inside<'a>, Unreadable> {
        Ok(self.opens(Made::List))
    }

    fn serialize_tuple_struct(
        self,
        name: &'static str,
        _len: usize,
    ) -> Result<Inside<'a>, Unreadable> {
        Ok(self.opens(Made::Named(name)))
    }

    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        _len: usize,
    ) -> Result<Inside<'a>, Unreadable> {
        Ok(self.opens(Made::Named(variant)))
    }

    fn serialize_map(self, _len: Option<usize>) -> Result<Inside<'a>, Unreadable> {
        Ok(self.opens(Made::Map))
    }

    fn serialize_struct(self, name: &'static str, _len: usize) -> Result<Inside<'a>, Unreadable> {
        Ok(self.opens(Made::Named(name)))
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        _len: usize,
    ) -> Result<Inside<'a>, Unreadable> {
        Ok(self.opens(Made::Named(variant)))
    }
}

macro_rules! in_place {
    ($($compound:ident::$method:ident),+ $(,)?) => {
        $(impl ser::$compound for Inside<'_> {
            type Ok = ();
            type Error = Unreadable;

            fn $method<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Unreadable> {
                self.placed(value)
            }

            fn end(self) -> Result<(), Unreadable> {
                self.close()
            }
        })+
    };
}

in_place!(
    SerializeSeq::serialize_element,
    SerializeTuple::serialize_element,
    SerializeTupleStruct::serialize_field,
    SerializeTupleVariant::serialize_field,
);

macro_rules! by_field {
    ($($compound:ident),+ $(,)?) => {
        $(impl ser::$compound for Inside<'_> {
            type Ok = ();
            type Error = Unreadable;

            fn serialize_field<T: Serialize + ?Sized>(
                &mut self,
                name: &'static str,
                value: &T,
            ) -> Result<(), Unreadable> {
                self.named(Cow::Borrowed(name), value)
            }

            fn end(self) -> Result<(), Unreadable> {
                self.close()
            }
        })+
    };
}

by_field!(SerializeStruct, SerializeStructVariant);

impl ser::SerializeMap for Inside<'_> {
    type Ok = ();
    type Error = Unreadable;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), Unreadable> {
        if !self.parts.is_full() {
            self.key = Cow::Owned(key_name(key)?);
        }
        Ok(())
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Unreadable> {
        let key = std::mem::take(&mut self.key);
        self.named(key, value)
    }

    fn end(self) -> Result<(), Unreadable> {
        self.close()
    }
}
