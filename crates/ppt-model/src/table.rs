//! Tables (`a:tbl` inside a `p:graphicFrame`).
//!
//! Cells keep only their explicit properties (`a:tcPr`); the table style
//! fills in the rest when a cell is drawn, so banding and header formatting
//! follow structural edits.

use std::sync::Arc;

use crate::{Color, Emu, Line, TextBody, Xfrm};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    /// Grid column widths (`a:gridCol@w`).
    pub cols: Vec<Emu>,
    pub rows: Vec<TableRow>,
    pub flags: TableFlags,
    pub style: Option<Arc<TableStyle>>,
}

/// Which table style parts apply (`a:tblPr` attributes).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TableFlags {
    pub first_row: bool,
    pub last_row: bool,
    pub first_col: bool,
    pub last_col: bool,
    pub band_row: bool,
    pub band_col: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableRow {
    /// Minimum height; rows grow to fit their text.
    pub height: Emu,
    pub cells: Vec<TableCell>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TableCell {
    pub text: TextBody,
    /// Columns / rows this cell spans (1 = no merge).
    pub grid_span: u32,
    pub row_span: u32,
    /// Covered by a merged cell to the left / above; not drawn.
    pub h_merge: bool,
    pub v_merge: bool,
    pub fill: CellFill,
    /// Explicit left, top, right, bottom borders; `None` defers to the table style.
    pub borders: [Option<Border>; 4],
}

impl Default for TableCell {
    fn default() -> Self {
        Self { text: TextBody::default(), grid_span: 1, row_span: 1, h_merge: false, v_merge: false, fill: CellFill::Inherit, borders: [None; 4] }
    }
}

impl TableCell {
    /// Whether this cell is hidden under a merged neighbor.
    pub fn is_covered(&self) -> bool {
        self.h_merge || self.v_merge
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum CellFill {
    /// From the table style.
    #[default]
    Inherit,
    None,
    Solid(Color),
}

/// A border edge: drawn with `Some(line)`, explicitly absent with `None`.
pub type Border = Option<Line>;

/// Edges are indexed left, top, right, bottom.
pub const LEFT: usize = 0;
pub const TOP: usize = 1;
pub const RIGHT: usize = 2;
pub const BOTTOM: usize = 3;

/// A table style (`a:tblStyle`), with colors already resolved against the theme.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableStyle {
    pub id: String,
    pub name: String,
    pub whole: StylePart,
    pub band1_h: StylePart,
    pub band2_h: StylePart,
    pub band1_v: StylePart,
    pub band2_v: StylePart,
    pub first_row: StylePart,
    pub last_row: StylePart,
    pub first_col: StylePart,
    pub last_col: StylePart,
    /// 角落儲存格（`a:nwCell` 等）：標題列/合計列和首欄/末欄同時開啟時，四個角各自的格式。
    pub nw_cell: StylePart,
    pub ne_cell: StylePart,
    pub sw_cell: StylePart,
    pub se_cell: StylePart,
    /// 表格背景（`a:tblBg`）：鋪在整個表格下面、儲存格填色之下，可以是漸層。
    pub background: Option<crate::Paint>,
    /// 表格背景的陰影（`a:tblBg` 的效果）。
    pub shadow: Option<crate::Shadow>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StylePart {
    pub fill: Option<CellFill>,
    pub left: Option<Border>,
    pub right: Option<Border>,
    pub top: Option<Border>,
    pub bottom: Option<Border>,
    pub inside_h: Option<Border>,
    pub inside_v: Option<Border>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub color: Option<Color>,
}

/// 表格樣式部位涵蓋的範圍：整個表格、一整列（帶狀列、標題列、合計列）或一整欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Region {
    Table,
    Row,
    Col,
    /// 單一儲存格（角落）：四邊都是外緣。
    Cell,
}

/// Fill and borders of one cell after applying the table style.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CellLook {
    pub fill: Option<Color>,
    pub borders: [Option<Line>; 4],
}

impl Table {
    pub fn cell(&self, row: usize, col: usize) -> Option<&TableCell> {
        self.rows.get(row)?.cells.get(col)
    }

    pub fn cell_mut(&mut self, row: usize, col: usize) -> Option<&mut TableCell> {
        self.rows.get_mut(row)?.cells.get_mut(col)
    }

    /// Style parts that apply to cell (`row`, `col`), lowest priority first.
    pub fn parts_for(&self, row: usize, col: usize) -> Vec<&StylePart> {
        self.regions_for(row, col).into_iter().map(|(p, _)| p).collect()
    }

    /// 和 [`Self::parts_for`] 相同，另外附上每個部位涵蓋的區域。
    fn regions_for(&self, row: usize, col: usize) -> Vec<(&StylePart, Region)> {
        let Some(style) = self.style.as_deref() else { return Vec::new() };
        let f = &self.flags;
        let (rows, cols) = (self.rows.len(), self.cols.len());
        let mut parts = vec![(&style.whole, Region::Table)];
        if f.band_col && !(f.first_col && col == 0) && !(f.last_col && col + 1 == cols) {
            let i = col - usize::from(f.first_col);
            parts.push((if i.is_multiple_of(2) { &style.band1_v } else { &style.band2_v }, Region::Col));
        }
        if f.band_row {
            let header = f.first_row && row == 0;
            let footer = f.last_row && row + 1 == rows;
            if !header && !footer {
                let i = row - usize::from(f.first_row);
                parts.push((if i.is_multiple_of(2) { &style.band1_h } else { &style.band2_h }, Region::Row));
            }
        }
        if f.first_col && col == 0 {
            parts.push((&style.first_col, Region::Col));
        }
        if f.last_col && col + 1 == cols {
            parts.push((&style.last_col, Region::Col));
        }
        if f.last_row && row + 1 == rows {
            parts.push((&style.last_row, Region::Row));
        }
        if f.first_row && row == 0 {
            parts.push((&style.first_row, Region::Row));
        }
        // 角落儲存格的優先權最高，蓋過標題列/合計列與首欄/末欄
        let (top, bottom, left, right) = (row == 0, row + 1 == rows, col == 0, col + 1 == cols);
        let corners = [
            (f.last_row && f.last_col && bottom && right, &style.se_cell),
            (f.last_row && f.first_col && bottom && left, &style.sw_cell),
            (f.first_row && f.last_col && top && right, &style.ne_cell),
            (f.first_row && f.first_col && top && left, &style.nw_cell),
        ];
        parts.extend(corners.into_iter().filter(|(on, _)| *on).map(|(_, p)| (p, Region::Cell)));
        parts
    }

    /// Effective fill and borders of cell (`row`, `col`). A merged cell's right
    /// and bottom edges come from the last row / column it covers.
    pub fn look(&self, row: usize, col: usize) -> CellLook {
        let Some(cell) = self.cell(row, col) else { return CellLook::default() };
        let last_row = row + cell.row_span.max(1) as usize - 1;
        let last_col = col + cell.grid_span.max(1) as usize - 1;
        let (rows, cols) = (self.rows.len(), self.cols.len());

        let mut fill = CellFill::None;
        let mut edges: [Border; 4] = [None; 4];
        for (part, region) in self.regions_for(row, col) {
            if let Some(f) = part.fill {
                fill = f;
            }
            // 部位的 left/right/top/bottom 只用在它所涵蓋區域的外緣，區域內部用 insideH/insideV
            // （例如 wholeTbl 的 top 只畫表格最上緣；標題列的 bottom 畫在第一列下緣）。
            let row_region = matches!(region, Region::Row | Region::Cell);
            let col_region = matches!(region, Region::Col | Region::Cell);
            let pick = |outer: Option<Border>, inside: Option<Border>, is_outer: bool| if is_outer { outer } else { inside };
            let left = pick(part.left, part.inside_v, col_region || col == 0);
            let top = pick(part.top, part.inside_h, row_region || row == 0);
            let right = pick(part.right, part.inside_v, col_region || last_col + 1 >= cols);
            let bottom = pick(part.bottom, part.inside_h, row_region || last_row + 1 >= rows);
            for (edge, value) in edges.iter_mut().zip([left, top, right, bottom]) {
                if let Some(v) = value {
                    *edge = v;
                }
            }
        }
        if cell.fill != CellFill::Inherit {
            fill = cell.fill;
        }
        for (edge, explicit) in edges.iter_mut().zip(cell.borders) {
            if let Some(b) = explicit {
                *edge = b;
            }
        }
        CellLook { fill: if let CellFill::Solid(c) = fill { Some(c) } else { None }, borders: edges }
    }

    /// Slide-space frame of cell (`row`, `col`) for the given row heights
    /// (see `TextEngine::table_row_heights`). Table rotation is ignored.
    pub fn cell_frame(&self, heights: &[Emu], table: &Xfrm, row: usize, col: usize) -> Xfrm {
        let cols = self.col_offsets();
        let cell = self.cell(row, col);
        let col = col.min(self.cols.len());
        let row = row.min(heights.len());
        let end_c = (col + cell.map_or(1, |c| c.grid_span.max(1) as usize)).min(self.cols.len());
        let end_r = (row + cell.map_or(1, |c| c.row_span.max(1) as usize)).min(heights.len());
        let y0: Emu = heights[..row].iter().sum();
        let h: Emu = heights[row..end_r].iter().sum();
        Xfrm { x: table.x + cols[col], y: table.y + y0, w: cols[end_c] - cols[col], h, ..Default::default() }
    }

    /// The visible cell covering grid position (`row`, `col`): itself, or the
    /// merged cell it lies under.
    pub fn anchor_of(&self, row: usize, col: usize) -> (usize, usize) {
        let (mut r, mut c) = (row, col);
        while c > 0 && self.cell(r, c).is_some_and(|x| x.h_merge) {
            c -= 1;
        }
        while r > 0 && self.cell(r, c).is_some_and(|x| x.v_merge) {
            r -= 1;
        }
        // A cell can be under a block merged both ways.
        while c > 0 && self.cell(r, c).is_some_and(|x| x.h_merge) {
            c -= 1;
        }
        (r, c)
    }

    /// Visible cells in reading order.
    pub fn visible_cells(&self) -> Vec<(usize, usize)> {
        let cols = self.cols.len();
        (0..self.rows.len())
            .flat_map(|r| (0..self.rows[r].cells.len().min(cols)).map(move |c| (r, c)))
            .filter(|&(r, c)| self.cell(r, c).is_some_and(|x| !x.is_covered()))
            .collect()
    }

    /// Left edge of each grid column plus the total width, relative to the table.
    pub fn col_offsets(&self) -> Vec<Emu> {
        let mut out = Vec::with_capacity(self.cols.len() + 1);
        let mut x = 0;
        out.push(0);
        for w in &self.cols {
            x += w;
            out.push(x);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(r: u8) -> Line {
        Line::new(Color::rgb(r, 0, 0), 12_700)
    }

    fn table(rows: usize, cols: usize) -> Table {
        let style = TableStyle {
            whole: StylePart {
                fill: Some(CellFill::Solid(Color::rgb(1, 1, 1))),
                left: Some(Some(line(1))),
                right: Some(Some(line(1))),
                top: Some(Some(line(1))),
                bottom: Some(Some(line(1))),
                inside_h: Some(Some(line(2))),
                inside_v: Some(Some(line(3))),
                ..Default::default()
            },
            band1_h: StylePart { fill: Some(CellFill::Solid(Color::rgb(9, 9, 9))), ..Default::default() },
            first_row: StylePart { fill: Some(CellFill::Solid(Color::rgb(7, 7, 7))), bottom: Some(Some(line(4))), ..Default::default() },
            ..Default::default()
        };
        Table {
            cols: vec![100; cols],
            rows: (0..rows).map(|_| TableRow { height: 50, cells: vec![TableCell::default(); cols] }).collect(),
            flags: TableFlags { first_row: true, band_row: true, ..Default::default() },
            style: Some(Arc::new(style)),
        }
    }

    #[test]
    fn header_band_and_plain_rows() {
        let t = table(4, 2);
        assert_eq!(t.look(0, 0).fill, Some(Color::rgb(7, 7, 7)));
        // Banding starts after the header row.
        assert_eq!(t.look(1, 0).fill, Some(Color::rgb(9, 9, 9)));
        assert_eq!(t.look(2, 0).fill, Some(Color::rgb(1, 1, 1)));
        assert_eq!(t.look(3, 1).fill, Some(Color::rgb(9, 9, 9)));
    }

    #[test]
    fn outer_and_inside_borders() {
        let t = table(3, 2);
        let header = t.look(0, 0).borders;
        assert_eq!(header[LEFT], Some(line(1)));
        assert_eq!(header[RIGHT], Some(line(3)));
        assert_eq!(header[BOTTOM], Some(line(4)));
        let corner = t.look(2, 1).borders;
        assert_eq!(corner[RIGHT], Some(line(1)));
        assert_eq!(corner[BOTTOM], Some(line(1)));
        assert_eq!(corner[TOP], Some(line(2)));
    }

    #[test]
    fn whole_table_edges_stay_on_the_outside() {
        // wholeTbl 只有上下緣（像淺色樣式 1）：表格內部不畫橫線
        let mut t = table(3, 2);
        let style = TableStyle { whole: StylePart { top: Some(Some(line(1))), bottom: Some(Some(line(1))), ..Default::default() }, ..Default::default() };
        t.style = Some(Arc::new(style));
        t.flags = TableFlags::default();
        assert_eq!(t.look(0, 0).borders[TOP], Some(line(1)));
        assert_eq!(t.look(0, 0).borders[BOTTOM], None);
        assert_eq!(t.look(1, 0).borders[TOP], None);
        assert_eq!(t.look(2, 0).borders[BOTTOM], Some(line(1)));
    }

    #[test]
    fn row_and_column_parts_use_their_own_edges() {
        // 帶狀列的上下緣畫在每一列；首欄的右緣畫在每一列的第一格右邊
        let mut t = table(4, 3);
        let style = TableStyle {
            band1_h: StylePart { top: Some(Some(line(5))), ..Default::default() },
            first_col: StylePart { right: Some(Some(line(6))), ..Default::default() },
            ..Default::default()
        };
        t.style = Some(Arc::new(style));
        t.flags = TableFlags { band_row: true, first_col: true, ..Default::default() };
        assert_eq!(t.look(2, 1).borders[TOP], Some(line(5)));
        assert_eq!(t.look(1, 1).borders[TOP], None, "band2H has no edges");
        assert_eq!(t.look(3, 0).borders[RIGHT], Some(line(6)));
        assert_eq!(t.look(3, 1).borders[RIGHT], None);
    }

    #[test]
    fn corner_cells_win_over_rows_and_columns() {
        let mut t = table(3, 3);
        let style = TableStyle {
            first_col: StylePart { color: Some(Color::WHITE), ..Default::default() },
            last_row: StylePart { bold: Some(true), ..Default::default() },
            sw_cell: StylePart { color: Some(Color::BLACK), ..Default::default() },
            ..Default::default()
        };
        t.style = Some(Arc::new(style));
        t.flags = TableFlags { first_col: true, last_row: true, ..Default::default() };
        let color = |r, c| t.parts_for(r, c).iter().rev().find_map(|p| p.color);
        assert_eq!(color(2, 0), Some(Color::BLACK));
        assert_eq!(color(1, 0), Some(Color::WHITE));
        assert_eq!(color(2, 2), None);
    }

    #[test]
    fn explicit_cell_properties_win() {
        let mut t = table(2, 2);
        let cell = t.cell_mut(1, 0).unwrap();
        cell.fill = CellFill::None;
        cell.borders[TOP] = Some(None);
        let look = t.look(1, 0);
        assert_eq!(look.fill, None);
        assert_eq!(look.borders[TOP], None);
    }

    #[test]
    fn merged_cell_takes_far_edges() {
        let mut t = table(2, 3);
        t.cell_mut(1, 0).unwrap().grid_span = 3;
        assert_eq!(t.look(1, 0).borders[RIGHT], Some(line(1)));
        assert_eq!(t.col_offsets(), vec![0, 100, 200, 300]);
    }
}
