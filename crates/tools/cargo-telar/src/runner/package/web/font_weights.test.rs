use std::io::Write;

use super::*;

const VARIABLE: &[u8] =
    include_bytes!("../../../../../../renderer/renderer-text/test-fonts/TelarTest.ttf");
const REGULAR_FACE: &[u8] =
    include_bytes!("../../../../../../../apps/catalogue/assets/fonts/DejaVuSansMono.ttf");
const BOLD_FACE: &[u8] =
    include_bytes!("../../../../../../../apps/catalogue/assets/fonts/DejaVuSansMono-Bold.ttf");

fn tables(sfnt: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
    let font = FontRef::new(sfnt).unwrap();
    font.table_directory()
        .table_records()
        .iter()
        .map(|record| {
            let data = font.data_for_tag(record.tag()).unwrap().as_bytes();
            (record.tag().to_be_bytes(), data.to_vec())
        })
        .collect()
}

fn header(signature: &[u8; 4], tables: usize, length: usize) -> Vec<u8> {
    let mut header = signature.to_vec();
    header.extend([0, 1, 0, 0]);
    header.resize(12, 0);
    header.extend(u16::try_from(tables).unwrap().to_be_bytes());
    header.resize(length, 0);
    header
}

fn u32_bytes(value: usize) -> [u8; 4] {
    u32::try_from(value).unwrap().to_be_bytes()
}

fn woff(sfnt: &[u8]) -> Vec<u8> {
    let tables = tables(sfnt);
    let mut file = header(b"wOFF", tables.len(), 44);
    let mut data: Vec<u8> = Vec::new();
    let start = file.len() + tables.len() * 20;
    for (tag, table) in &tables {
        let mut packer = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        packer.write_all(table).unwrap();
        let packed = packer.finish().unwrap();
        let stored = match packed.len() < table.len() {
            true => &packed,
            false => table,
        };
        file.extend(tag);
        file.extend(u32_bytes(start + data.len()));
        file.extend(u32_bytes(stored.len()));
        file.extend(u32_bytes(table.len()));
        file.extend([0; 4]);
        data.extend(stored);
    }
    file.extend(data);
    file
}

fn woff2(sfnt: &[u8]) -> Vec<u8> {
    let tables = tables(sfnt);
    let mut directory = Vec::new();
    let mut data = Vec::new();
    for (tag, table) in &tables {
        match tag {
            b"OS/2" => directory.push(6),
            b"fvar" => directory.push(47),
            b"glyf" => directory.push(10),
            b"loca" => directory.push(3 << 6 | 11),
            _ => {
                directory.push(63);
                directory.extend(tag);
            }
        }
        directory.extend(spelled_base_128(table.len()));
        // The outlines stand in for a transformed table, which is stored at another length than its own.
        let stored = match tag {
            b"glyf" => &table[..table.len() / 2],
            _ => table,
        };
        if tag == b"glyf" {
            directory.extend(spelled_base_128(stored.len()));
        }
        data.extend(stored);
    }
    let mut packed = Vec::new();
    brotli::CompressorWriter::new(&mut packed, 4096, 1, 22)
        .write_all(&data)
        .unwrap();
    let mut file = header(b"wOF2", tables.len(), 48);
    file[20..24].copy_from_slice(&u32_bytes(packed.len()));
    file.extend(directory);
    file.extend(packed);
    file
}

fn spelled_base_128(value: usize) -> Vec<u8> {
    let mut bytes = vec![(value & 0x7f) as u8];
    let mut rest = value >> 7;
    while rest > 0 {
        bytes.insert(0, (rest & 0x7f) as u8 | 0x80);
        rest >>= 7;
    }
    bytes
}

#[test]
fn a_variable_file_has_every_weight_of_its_axis_and_any_other_its_own() {
    for (file, css) in [
        (VARIABLE, "100 900"),
        (REGULAR_FACE, "400"),
        (BOLD_FACE, "700"),
    ] {
        let weights = |file: &[u8]| weights_in(file).map(FontWeight::to_css);
        assert_eq!(weights(file).as_deref(), Some(css));
        assert_eq!(weights(&woff(file)).as_deref(), Some(css), "as WOFF");
        assert_eq!(weights(&woff2(file)).as_deref(), Some(css), "as WOFF2");
    }
}

#[test]
fn a_file_that_is_no_face_has_no_weights() {
    for file in [
        &b""[..],
        b"face",
        b"\0\x01\0\0 face",
        b"wOFF face",
        b"wOF2 face",
        &woff(VARIABLE)[..200],
        &woff2(VARIABLE)[..200],
    ] {
        assert_eq!(weights_in(file), None);
    }
}
