// Ports used by the standalone marks bundle.
#[derive(Clone, Default)]
pub struct Cells(Vec<i32>);
impl Cells {
    pub fn new() -> Self { Self::default() }
}

pub fn cells_at(cells: &Cells, index: i32) -> i32 { cells.0[index as usize] }
pub fn cells_set(cells: &mut Cells, index: i32, value: i32) { cells.0[index as usize] = value; }
pub fn cells_len(cells: &Cells) -> i32 { cells.0.len() as i32 }
pub fn cells_push(cells: &mut Cells, value: i32) -> i32 {
    let index = cells_len(cells);
    cells.0.push(value);
    index
}
pub fn cells_drop(cells: &mut Cells, length: i32) { cells.0.truncate(length as usize); }
pub fn cells_grow(cells: &mut Cells, count: i32, value: i32) {
    cells.0.resize(cells.0.len() + count as usize, value);
}

pub struct Buf(Vec<u8>);
pub fn buf_len(buf: &Buf) -> i32 { buf.0.len() as i32 }
pub fn buf_at(buf: &Buf, index: i32) -> i32 { i32::from(buf.0[index as usize]) }
pub fn blob_u8(blob: &[u8], index: i32) -> i32 { i32::from(blob[index as usize]) }
pub fn text_ascii(text: &mut String, ascii: &str) { text.push_str(ascii); }
