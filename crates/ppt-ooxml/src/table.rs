//! Table parsing: `a:tbl` and the table styles in `ppt/tableStyles.xml`.

use std::collections::HashMap;
use std::sync::Arc;

use ppt_model::table::{Border, CellFill, StylePart, TableCell, TableFlags, TableRow, TableStyle};
use ppt_model::{Anchor, Compound, Line, Paint, Shadow, Table};
use roxmltree::Node;

use crate::style::{ColorCtx, LevelStyle, attr_bool, attr_i64, child, children, outer_shadow_with, path};
use crate::package::Rel;
use crate::{FillSpecColor, Master, fill_spec, text_body};

/// PowerPoint's default table style, "Medium Style 2 - Accent 1".
pub const MEDIUM_STYLE_2: &str = "{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}";

/// Definition of [`MEDIUM_STYLE_2`], for decks that use it without defining it
/// (PowerPoint knows its built-in styles by id) and for the built-in template.
pub const MEDIUM_STYLE_2_XML: &str = r#"<a:tblStyle styleId="{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}" styleName="Medium Style 2 - Accent 1"><a:wholeTbl><a:tcTxStyle><a:fontRef idx="minor"><a:prstClr val="black"/></a:fontRef><a:schemeClr val="dk1"/></a:tcTxStyle><a:tcStyle><a:tcBdr><a:left><a:ln w="12700" cmpd="sng"><a:solidFill><a:schemeClr val="lt1"/></a:solidFill></a:ln></a:left><a:right><a:ln w="12700" cmpd="sng"><a:solidFill><a:schemeClr val="lt1"/></a:solidFill></a:ln></a:right><a:top><a:ln w="12700" cmpd="sng"><a:solidFill><a:schemeClr val="lt1"/></a:solidFill></a:ln></a:top><a:bottom><a:ln w="12700" cmpd="sng"><a:solidFill><a:schemeClr val="lt1"/></a:solidFill></a:ln></a:bottom><a:insideH><a:ln w="12700" cmpd="sng"><a:solidFill><a:schemeClr val="lt1"/></a:solidFill></a:ln></a:insideH><a:insideV><a:ln w="12700" cmpd="sng"><a:solidFill><a:schemeClr val="lt1"/></a:solidFill></a:ln></a:insideV></a:tcBdr><a:fill><a:solidFill><a:schemeClr val="accent1"><a:tint val="20000"/></a:schemeClr></a:solidFill></a:fill></a:tcStyle></a:wholeTbl><a:band1H><a:tcStyle><a:tcBdr/><a:fill><a:solidFill><a:schemeClr val="accent1"><a:tint val="40000"/></a:schemeClr></a:solidFill></a:fill></a:tcStyle></a:band1H><a:band2H><a:tcStyle><a:tcBdr/></a:tcStyle></a:band2H><a:band1V><a:tcStyle><a:tcBdr/><a:fill><a:solidFill><a:schemeClr val="accent1"><a:tint val="40000"/></a:schemeClr></a:solidFill></a:fill></a:tcStyle></a:band1V><a:band2V><a:tcStyle><a:tcBdr/></a:tcStyle></a:band2V><a:lastCol><a:tcTxStyle b="on"><a:fontRef idx="minor"><a:prstClr val="black"/></a:fontRef><a:schemeClr val="lt1"/></a:tcTxStyle><a:tcStyle><a:tcBdr/><a:fill><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:fill></a:tcStyle></a:lastCol><a:firstCol><a:tcTxStyle b="on"><a:fontRef idx="minor"><a:prstClr val="black"/></a:fontRef><a:schemeClr val="lt1"/></a:tcTxStyle><a:tcStyle><a:tcBdr/><a:fill><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:fill></a:tcStyle></a:firstCol><a:lastRow><a:tcTxStyle b="on"><a:fontRef idx="minor"><a:prstClr val="black"/></a:fontRef><a:schemeClr val="lt1"/></a:tcTxStyle><a:tcStyle><a:tcBdr><a:top><a:ln w="38100" cmpd="sng"><a:solidFill><a:schemeClr val="lt1"/></a:solidFill></a:ln></a:top></a:tcBdr><a:fill><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:fill></a:tcStyle></a:lastRow><a:firstRow><a:tcTxStyle b="on"><a:fontRef idx="minor"><a:prstClr val="black"/></a:fontRef><a:schemeClr val="lt1"/></a:tcTxStyle><a:tcStyle><a:tcBdr><a:bottom><a:ln w="38100" cmpd="sng"><a:solidFill><a:schemeClr val="lt1"/></a:solidFill></a:ln></a:bottom></a:tcBdr><a:fill><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:fill></a:tcStyle></a:firstRow></a:tblStyle>"#;

/// Default cell margins (`a:tcPr`): 0.1" left/right, 0.05" top/bottom.
const MARGIN_LR: i64 = 91_440;
const MARGIN_TB: i64 = 45_720;
/// Width of a border line without `w`.
const DEFAULT_BORDER: i64 = 12_700;

/// A border element (`a:lnL`, `a:left/a:ln`, ...): `Some(None)` when explicitly empty.
fn border(ln: Node, ctx: &ColorCtx) -> Option<Border> {
    match fill_spec(ln, ctx).color() {
        FillSpecColor::Solid(color) => {
            let compound = ln.attribute("cmpd").map_or(Compound::Single, Compound::parse);
            Some(Some(Line { compound, ..Line::new(color, attr_i64(ln, "w").unwrap_or(DEFAULT_BORDER)) }))
        }
        FillSpecColor::None => Some(None),
        FillSpecColor::Unset => None,
    }
}

/// `a:lnRef`：佈景主題的第 idx 個線條樣式，`phClr` 換成參照的顏色。
fn line_ref(r: Node, ctx: &ColorCtx) -> Option<Border> {
    let idx = attr_i64(r, "idx").unwrap_or(0);
    if idx <= 0 {
        return Some(None);
    }
    let ph = ctx.color_in(r, None);
    let Some(xml) = ctx.theme.line_styles.get(idx as usize - 1) else {
        return ph.map(|c| Some(Line::new(c, ctx.theme.line_widths.get(idx as usize - 1).copied().unwrap_or(DEFAULT_BORDER))));
    };
    let doc = roxmltree::Document::parse(xml).ok()?;
    let ln = doc.root_element().first_element_child()?;
    if child(ln, "noFill").is_some() {
        return Some(None);
    }
    let color = child(ln, "solidFill").and_then(|f| ctx.color_in(f, ph)).or(ph)?;
    let compound = ln.attribute("cmpd").map_or(Compound::Single, Compound::parse);
    Some(Some(Line { compound, ..Line::new(color, attr_i64(ln, "w").unwrap_or(9525)) }))
}

/// `a:tblBg` 的填色：直接寫的 solidFill/gradFill，或參照佈景主題的 `a:fillRef`。
fn table_background(bg: Node, ctx: &ColorCtx) -> Option<Paint> {
    if let Some(r) = child(bg, "fillRef") {
        return crate::theme_fill(r, ctx);
    }
    if let Some(g) = child(bg, "gradFill") {
        return crate::gradient(g, ctx, None).map(|g| Paint::Gradient(Arc::new(g)));
    }
    child(bg, "solidFill").and_then(|f| ctx.color_in(f, None)).map(Paint::Solid)
}

/// `a:tblBg` 的陰影：直接寫的 `a:effectLst`，或參照佈景主題的 `a:effectRef`。
fn table_shadow(bg: Node, ctx: &ColorCtx) -> Option<Shadow> {
    if let Some(r) = child(bg, "effectRef") {
        let idx = attr_i64(r, "idx").unwrap_or(0);
        let xml = ctx.theme.effect_styles.get((idx as usize).checked_sub(1)?)?;
        let doc = roxmltree::Document::parse(xml).ok()?;
        let s = path(doc.root_element().first_element_child()?, &["effectLst", "outerShdw"])?;
        return outer_shadow_with(s, ctx, ctx.color_in(r, None));
    }
    path(bg, &["effectLst", "outerShdw"]).and_then(|s| outer_shadow_with(s, ctx, None))
}

fn cell_fill(n: Node, ctx: &ColorCtx) -> Option<CellFill> {
    match fill_spec(n, ctx).color() {
        FillSpecColor::Solid(c) => Some(CellFill::Solid(c)),
        FillSpecColor::None => Some(CellFill::None),
        FillSpecColor::Unset => None,
    }
}

fn style_part(n: Option<Node>, ctx: &ColorCtx) -> StylePart {
    let Some(n) = n else { return StylePart::default() };
    let mut part = StylePart::default();
    if let Some(tx) = child(n, "tcTxStyle") {
        let on = |name| tx.attribute(name).map(|v| v == "on");
        part.bold = on("b");
        part.italic = on("i");
        // A direct color child wins over the one inside `fontRef`.
        part.color = ctx.color_in(tx, None).or_else(|| child(tx, "fontRef").and_then(|f| ctx.color_in(f, None)));
    }
    if let Some(tc) = child(n, "tcStyle") {
        part.fill = child(tc, "fill").and_then(|f| cell_fill(f, ctx));
        if let Some(bdr) = child(tc, "tcBdr") {
            let edge = |name: &str| {
                let e = child(bdr, name)?;
                match child(e, "ln") {
                    Some(ln) => border(ln, ctx),
                    None => child(e, "lnRef").and_then(|r| line_ref(r, ctx)),
                }
            };
            part.left = edge("left");
            part.right = edge("right");
            part.top = edge("top");
            part.bottom = edge("bottom");
            part.inside_h = edge("insideH");
            part.inside_v = edge("insideV");
        }
    }
    part
}

/// "Light Style 3 - Accent 1"：全部框線 1pt、標題列下緣 2pt、合計列上緣雙線，
/// 帶狀列/欄填 20% 的輔色。框線粗細與顏色已和 PowerPoint 匯出的 PDF 比對過。
const LIGHT_STYLE_3_XML: &str = r#"<a:tblStyle styleId="{BC89EF96-8CEA-46FF-86C4-4CE0E7609802}" styleName="Light Style 3 - Accent 1"><a:wholeTbl><a:tcTxStyle><a:fontRef idx="minor"><a:prstClr val="black"/></a:fontRef><a:schemeClr val="tx1"/></a:tcTxStyle><a:tcStyle><a:tcBdr><a:left><a:ln w="12700" cmpd="sng"><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:ln></a:left><a:right><a:ln w="12700" cmpd="sng"><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:ln></a:right><a:top><a:ln w="12700" cmpd="sng"><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:ln></a:top><a:bottom><a:ln w="12700" cmpd="sng"><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:ln></a:bottom><a:insideH><a:ln w="12700" cmpd="sng"><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:ln></a:insideH><a:insideV><a:ln w="12700" cmpd="sng"><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:ln></a:insideV></a:tcBdr><a:fill><a:noFill/></a:fill></a:tcStyle></a:wholeTbl><a:band1H><a:tcStyle><a:tcBdr/><a:fill><a:solidFill><a:schemeClr val="accent1"><a:alpha val="20000"/></a:schemeClr></a:solidFill></a:fill></a:tcStyle></a:band1H><a:band1V><a:tcStyle><a:tcBdr/><a:fill><a:solidFill><a:schemeClr val="accent1"><a:alpha val="20000"/></a:schemeClr></a:solidFill></a:fill></a:tcStyle></a:band1V><a:lastCol><a:tcTxStyle b="on"/><a:tcStyle><a:tcBdr/></a:tcStyle></a:lastCol><a:firstCol><a:tcTxStyle b="on"/><a:tcStyle><a:tcBdr/></a:tcStyle></a:firstCol><a:lastRow><a:tcTxStyle b="on"/><a:tcStyle><a:tcBdr><a:top><a:ln w="50800" cmpd="dbl"><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:ln></a:top></a:tcBdr><a:fill><a:noFill/></a:fill></a:tcStyle></a:lastRow><a:firstRow><a:tcTxStyle b="on"/><a:tcStyle><a:tcBdr><a:bottom><a:ln w="25400" cmpd="sng"><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:ln></a:bottom></a:tcBdr><a:fill><a:noFill/></a:fill></a:tcStyle></a:firstRow></a:tblStyle>"#;

// ---- 內建樣式的 XML 產生器 ----
// 顏色寫成 "accent1"、"accent1 tint=20000"、"lt1 alpha=20000"；"none" 表示 noFill。

fn clr(spec: &str) -> String {
    let mut it = spec.split_whitespace();
    let name = it.next().unwrap_or("tx1");
    let mods: String = it.filter_map(|m| m.split_once('=')).map(|(k, v)| format!(r#"<a:{k} val="{v}"/>"#)).collect();
    if mods.is_empty() { format!(r#"<a:schemeClr val="{name}"/>"#) } else { format!(r#"<a:schemeClr val="{name}">{mods}</a:schemeClr>"#) }
}

fn fill(spec: &str) -> String {
    if spec == "none" { "<a:noFill/>".into() } else { format!("<a:solidFill>{}</a:solidFill>", clr(spec)) }
}

/// 框線 `(邊, 寬度 EMU, 顏色)`；寬度 0 表示明確無框線，負數 -n 表示參照佈景主題第 n 個線條樣式
/// （`a:lnRef idx="n"`），顏色前加 "dbl " 表示雙線。
type Edge<'a> = (&'a str, i64, &'a str);

fn tc_bdr(edges: &[Edge]) -> String {
    let inner: String = edges
        .iter()
        .map(|&(edge, w, spec)| {
            let ln = if w == 0 {
                "<a:ln><a:noFill/></a:ln>".to_string()
            } else if w < 0 {
                format!(r#"<a:lnRef idx="{}">{}</a:lnRef>"#, -w, clr(spec))
            } else {
                let (cmpd, spec) = spec.strip_prefix("dbl ").map(|s| ("dbl", s)).unwrap_or(("sng", spec));
                format!(r#"<a:ln w="{w}" cmpd="{cmpd}">{}</a:ln>"#, fill(spec))
            };
            format!("<a:{edge}>{ln}</a:{edge}>")
        })
        .collect();
    if inner.is_empty() { "<a:tcBdr/>".into() } else { format!("<a:tcBdr>{inner}</a:tcBdr>") }
}

/// 一個部位（`a:wholeTbl`、`a:firstRow`…）：粗體、文字顏色、框線、填色。
fn part(tag: &str, bold: bool, text: Option<&str>, edges: &[Edge], cell_fill: Option<&str>) -> String {
    let b = if bold { r#" b="on""# } else { "" };
    let tx = match text {
        Some(c) => format!(r#"<a:tcTxStyle{b}><a:fontRef idx="minor"><a:prstClr val="black"/></a:fontRef>{}</a:tcTxStyle>"#, clr(c)),
        None if bold => format!("<a:tcTxStyle{b}/>"),
        None => String::new(),
    };
    let f = cell_fill.map(|s| format!("<a:fill>{}</a:fill>", fill(s))).unwrap_or_default();
    format!("<a:{tag}>{tx}<a:tcStyle>{}{f}</a:tcStyle></a:{tag}>", tc_bdr(edges))
}

/// `a:tblBg`：參照佈景主題第 `fill` 個填滿樣式，`effect` 不為 0 時加上效果樣式（陰影）。
fn tbl_bg(fill: u32, effect: u32, c: &str) -> String {
    let effect = if effect == 0 { String::new() } else { format!(r#"<a:effectRef idx="{effect}">{}</a:effectRef>"#, clr(c)) };
    format!(r#"<a:tblBg><a:fillRef idx="{fill}">{}</a:fillRef>{effect}</a:tblBg>"#, clr(c))
}

const ALL_EDGES: [&str; 6] = ["left", "right", "top", "bottom", "insideH", "insideV"];

fn edges<'a>(names: &[&'a str], w: i64, spec: &'a str) -> Vec<Edge<'a>> {
    names.iter().map(|&n| (n, w, spec)).collect()
}

/// 各系列的部位定義；`c` 是主色（輔色或無輔色版的顏色），`c2` 是深色樣式 2 的標題列顏色。
fn family_parts(family: &str, c: &str, c2: &str) -> Vec<String> {
    let t = |m: &str| format!("{c} {m}");
    match family {
        "Light Style 1" => vec![
            part("wholeTbl", false, Some("tx1"), &[("top", 12_700, c), ("bottom", 12_700, c)], Some("none")),
            part("band1H", false, None, &[], Some(&t("alpha=20000"))),
            part("band1V", false, None, &[], Some(&t("alpha=20000"))),
            part("lastCol", true, None, &[], None),
            part("firstCol", true, None, &[], None),
            part("lastRow", true, None, &[("top", 12_700, c)], Some("none")),
            part("firstRow", true, None, &[("bottom", 12_700, c)], Some("none")),
        ],
        "Light Style 2" => vec![
            part("wholeTbl", false, Some("tx1"), &edges(&["left", "right", "top", "bottom"], 12_700, c), Some("none")),
            part("band1H", false, None, &[("top", 12_700, c), ("bottom", 12_700, c)], None),
            part("band1V", false, None, &[("left", 12_700, c), ("right", 12_700, c)], None),
            part("band2V", false, None, &[("left", 12_700, c), ("right", 12_700, c)], None),
            part("lastCol", true, None, &[], None),
            part("firstCol", true, None, &[], None),
            part("lastRow", true, None, &[("top", 50_800, &format!("dbl {c}"))], Some("none")),
            part("firstRow", true, Some("bg1"), &[], Some(c)),
        ],
        "Medium Style 1" => vec![
            part("wholeTbl", false, Some("dk1"), &edges(&["left", "right", "top", "bottom", "insideH"], 12_700, c), Some("lt1")),
            part("band1H", false, None, &[], Some(&t("tint=20000"))),
            part("band1V", false, None, &[], Some(&t("tint=20000"))),
            part("lastCol", true, None, &[], None),
            part("firstCol", true, None, &[], None),
            part("lastRow", true, None, &[("top", 50_800, &format!("dbl {c}"))], Some("lt1")),
            part("firstRow", true, Some("lt1"), &[], Some(c)),
        ],
        "Medium Style 3" => vec![
            part("wholeTbl", false, Some("dk1"), &[("left", 0, ""), ("right", 0, ""), ("top", 25_400, "dk1"), ("bottom", 25_400, "dk1"), ("insideH", 0, ""), ("insideV", 0, "")], Some("lt1")),
            part("band1H", false, None, &[], Some("dk1 tint=20000")),
            part("band1V", false, None, &[], Some("dk1 tint=20000")),
            part("lastCol", true, Some("lt1"), &[], Some(c)),
            part("firstCol", true, Some("lt1"), &[], Some(c)),
            part("lastRow", true, None, &[("top", 50_800, "dbl dk1")], Some("lt1")),
            part("firstRow", true, Some("lt1"), &[("bottom", 25_400, "dk1")], Some(c)),
            part("seCell", false, Some("dk1"), &[], None),
            part("swCell", false, Some("dk1"), &[], None),
        ],
        "Medium Style 4" => vec![
            part("wholeTbl", false, Some("dk1"), &edges(&ALL_EDGES, 12_700, c), Some(&t("tint=20000"))),
            part("band1H", false, None, &[], Some(&t("tint=40000"))),
            part("band1V", false, None, &[], Some(&t("tint=40000"))),
            part("lastCol", true, None, &[], None),
            part("firstCol", true, None, &[], None),
            part("lastRow", true, None, &[("top", 25_400, c)], Some(&t("tint=20000"))),
            part("firstRow", true, None, &[], Some(&t("tint=20000"))),
        ],
        "Dark Style 1" => {
            // 輔色版把輔色加深；無輔色版則是把 dk1 調淡（PowerPoint 實測）
            let (whole, band, edge, last) = if c == "dk1" {
                (t("tint=20000"), t("tint=40000"), t("tint=60000"), t("tint=60000"))
            } else {
                (c.to_string(), t("shade=60000"), t("shade=60000"), t("shade=40000"))
            };
            vec![
                part("wholeTbl", false, Some("lt1"), &[], Some(&whole)),
                part("band1H", false, None, &[], Some(&band)),
                part("band1V", false, None, &[], Some(&band)),
                part("lastCol", true, None, &[("left", 25_400, "lt1")], Some(&edge)),
                part("firstCol", true, None, &[("right", 25_400, "lt1")], Some(&edge)),
                // 標題列與合計列裡不畫首欄/末欄旁的直線
                part("lastRow", true, None, &[("top", 25_400, "lt1"), ("insideV", 0, "")], Some(&last)),
                part("firstRow", true, None, &[("bottom", 25_400, "lt1"), ("insideV", 0, "")], Some("dk1")),
            ]
        }
        "Dark Style 2" => vec![
            part("wholeTbl", false, Some("dk1"), &[], Some(&t("tint=20000"))),
            part("band1H", false, None, &[], Some(&t("tint=40000"))),
            part("band1V", false, None, &[], Some(&t("tint=40000"))),
            part("lastCol", true, None, &[], None),
            part("firstCol", true, None, &[], None),
            part("lastRow", true, None, &[("top", 50_800, "dbl dk1")], Some(&t("tint=20000"))),
            part("firstRow", true, Some("lt1"), &[], Some(c2)),
        ],
        // 佈景主題樣式：背景是佈景主題的漸層，框線取佈景主題的線條樣式（idx 1 細線、2 為 2pt、3 為 3pt）
        "Themed Style 1" => vec![
            tbl_bg(2, 1, c),
            part("wholeTbl", false, Some("dk1"), &edges(&ALL_EDGES, -1, c), Some("none")),
            part("band1H", false, None, &[], Some(&t("alpha=40000"))),
            part("band1V", false, None, &[], Some(&t("alpha=40000"))),
            part("lastCol", true, None, &[("left", -2, c)], None),
            part("firstCol", true, None, &[("right", -2, c)], None),
            // 標題列與合計列裡沒有直線
            part("lastRow", true, None, &[("top", -2, c), ("bottom", -2, c), ("insideV", 0, "")], Some("none")),
            part("firstRow", true, Some("lt1"), &[("bottom", -2, "lt1"), ("insideV", 0, "")], Some(c)),
        ],
        "Themed Style 2" => {
            let line = t("tint=50000");
            vec![
                tbl_bg(3, 3, c),
                part("wholeTbl", false, Some("lt1"), &[("left", -1, &line), ("right", -1, &line), ("top", -1, &line), ("bottom", -1, &line), ("insideH", 0, ""), ("insideV", 0, "")], Some("none")),
                part("band1H", false, None, &[], Some("lt1 alpha=20000")),
                part("band1V", false, None, &[], Some("lt1 alpha=20000")),
                part("lastCol", true, None, &[("left", -2, "lt1")], None),
                part("firstCol", true, None, &[("right", -2, "lt1")], None),
                part("lastRow", true, None, &[("top", -2, "lt1"), ("insideV", 0, "")], Some("none")),
                part("firstRow", true, None, &[("bottom", -3, "lt1")], Some("none")),
                // 白線框住中間的儲存格：右上、左下、右下的角落不畫橫線（PowerPoint 實測）
                part("seCell", false, None, &[("top", 0, "")], None),
                part("swCell", false, None, &[("top", 0, "")], None),
                part("neCell", false, None, &[("bottom", 0, "")], None),
            ]
        }
        _ => Vec::new(),
    }
}

/// 一個版本：(id, 輔色名稱, 主色, 第二色)。
type Variant = (&'static str, &'static str, &'static str, &'static str);

/// 各系列與其版本。佈景主題樣式 1、2 的無輔色版就是「No Style, No Grid / Table Grid」，另外定義。
const FAMILIES: [(&str, [Variant; 7]); 9] = [
    ("Themed Style 1", [
        ("{3C2FFA5D-87B4-456A-9821-1D502468CF0F}", "Accent 1", "accent1", ""),
        ("{284E427A-3D55-4303-BF80-6455036E1DE7}", "Accent 2", "accent2", ""),
        ("{69C7853C-536D-4A76-A0AE-DD22124D55A5}", "Accent 3", "accent3", ""),
        ("{775DCB02-9BB8-47FD-8907-85C794F793BA}", "Accent 4", "accent4", ""),
        ("{35758FB7-9AC5-4552-8A53-C91805E547FA}", "Accent 5", "accent5", ""),
        ("{08FB837D-C827-4EFA-A057-4D05807E0F7C}", "Accent 6", "accent6", ""),
        ("", "", "", ""),
    ]),
    ("Themed Style 2", [
        ("{D113A9D2-9D6B-4929-AA2D-F23B5EE8CBE7}", "Accent 1", "accent1", ""),
        ("{18603FDC-E32A-4AB5-989C-0864C3EAD2B8}", "Accent 2", "accent2", ""),
        ("{306799F8-075E-4A3A-A7F6-7FBC6576F1A4}", "Accent 3", "accent3", ""),
        ("{E269D01E-BC32-4049-B463-5C60D7B0CCD2}", "Accent 4", "accent4", ""),
        ("{327F97BB-C833-4FB7-BDE5-3F7075034690}", "Accent 5", "accent5", ""),
        ("{638B1855-1B75-4FBE-930C-398BA8C253C6}", "Accent 6", "accent6", ""),
        ("", "", "", ""),
    ]),
    ("Light Style 1", [
        ("{9D7B26C5-4107-4FEC-AEDC-1716B250A1EF}", "", "tx1", ""),
        ("{3B4B98B0-60AC-42C2-AFA5-B58CD77FA1E5}", "Accent 1", "accent1", ""),
        ("{0E3FDE45-AF77-4B5C-9715-49D594BDF05E}", "Accent 2", "accent2", ""),
        ("{C083E6E3-FA7D-4D7B-A595-EF9225AFEA82}", "Accent 3", "accent3", ""),
        ("{D27102A9-8310-4765-A935-A1911B00CA55}", "Accent 4", "accent4", ""),
        ("{5FD0F851-EC5A-4D38-B0AD-8093EC10F338}", "Accent 5", "accent5", ""),
        ("{68D230F3-CF80-4859-8CE7-A43EE81993B5}", "Accent 6", "accent6", ""),
    ]),
    ("Light Style 2", [
        ("{7E9639D4-E3E2-4D34-9284-5A2195B3D0D7}", "", "tx1", ""),
        ("{69012ECD-51FC-41F1-AA8D-1B2483CD663E}", "Accent 1", "accent1", ""),
        ("{72833802-FEF1-4C79-8D5D-14CF1EAF98D9}", "Accent 2", "accent2", ""),
        ("{F2DE63D5-997A-4646-A377-4702673A728D}", "Accent 3", "accent3", ""),
        ("{17292A2E-F333-43FB-9621-5CBBE7FDCDCB}", "Accent 4", "accent4", ""),
        ("{5A111915-BE36-4E01-A7E5-04B1672EAD32}", "Accent 5", "accent5", ""),
        ("{912C8C85-51F0-491E-9774-3900AFEF0FD7}", "Accent 6", "accent6", ""),
    ]),
    ("Medium Style 1", [
        ("{793D81CF-94F2-401A-BA57-92F5A7B2D0C5}", "", "dk1", ""),
        ("{B301B821-A1FF-4177-AEE7-76D212191A09}", "Accent 1", "accent1", ""),
        ("{9DCAF9ED-07DC-4A11-8D7F-57B35C25682E}", "Accent 2", "accent2", ""),
        ("{1FECB4D8-DB02-4DC6-A0A2-4F2EBAE1DC90}", "Accent 3", "accent3", ""),
        ("{1E171933-4619-4E11-9A3F-F7608DF75F80}", "Accent 4", "accent4", ""),
        ("{FABFCF23-3B69-468F-B69F-88F6DE6A72F2}", "Accent 5", "accent5", ""),
        ("{10A1B5D5-9B99-4C35-A422-299274C87663}", "Accent 6", "accent6", ""),
    ]),
    ("Medium Style 3", [
        ("{8EC20E35-A176-4012-BC5E-935CFFF8708E}", "", "dk1", ""),
        ("{6E25E649-3F16-4E02-A733-19D2CDBF48F0}", "Accent 1", "accent1", ""),
        ("{85BE263C-DBD7-4A20-BB59-AAB30ACAA65A}", "Accent 2", "accent2", ""),
        ("{EB344D84-9AFB-497E-A393-DC336BA19D2E}", "Accent 3", "accent3", ""),
        ("{EB9631B5-78F2-41C9-869B-9F39066F8104}", "Accent 4", "accent4", ""),
        ("{74C1A8A3-306A-4EB7-A6B1-4F7E0EB9C5D6}", "Accent 5", "accent5", ""),
        ("{2A488322-F2BA-4B5B-9748-0D474271808F}", "Accent 6", "accent6", ""),
    ]),
    ("Medium Style 4", [
        ("{D7AC3CCA-C797-4891-BE02-D94E43425B78}", "", "dk1", ""),
        ("{69CF1AB2-1976-4502-BF36-3FF5EA218861}", "Accent 1", "accent1", ""),
        ("{8A107856-5554-42FB-B03E-39F5DBC370BA}", "Accent 2", "accent2", ""),
        ("{0505E3EF-67EA-436B-97B2-0124C06EBD24}", "Accent 3", "accent3", ""),
        ("{C4B1156A-380E-4F78-BDF5-A606A8083BF9}", "Accent 4", "accent4", ""),
        ("{22838BEF-8BB2-4498-84A7-C5851F593DF1}", "Accent 5", "accent5", ""),
        ("{16D9F66E-5EB9-4882-86FB-DCBF35E3C3E4}", "Accent 6", "accent6", ""),
    ]),
    ("Dark Style 1", [
        ("{E8034E78-7F5D-4C2E-B375-FC64B27BC917}", "", "dk1", ""),
        ("{125E5076-3810-47DD-B79F-674D7AD40C01}", "Accent 1", "accent1", ""),
        ("{37CE84F3-28C3-443E-9E96-99CF82512B78}", "Accent 2", "accent2", ""),
        ("{D03447BB-5D67-496B-8E87-E561075AD55C}", "Accent 3", "accent3", ""),
        ("{E929F9F4-4A8F-4326-A1B4-22849713DDAB}", "Accent 4", "accent4", ""),
        ("{8FD4443E-F989-4FC4-A0C8-D5A2AF1F390B}", "Accent 5", "accent5", ""),
        ("{AF606853-7671-496A-8E4F-DF71F8EC918B}", "Accent 6", "accent6", ""),
    ]),
    // 深色樣式 2 只有 4 種，輔色成對；用空 id 補滿陣列，產生時略過。
    ("Dark Style 2", [
        ("{5202B0CA-FC54-4496-8BCA-5EF66A818D29}", "", "dk1", "dk1"),
        ("{0660B408-B3CF-4A94-85FC-2B1E0A45F4A2}", "Accent 1/Accent 2", "accent1", "accent2"),
        ("{91EBBBCC-DAD2-459C-BE2E-F6DE35CF9A28}", "Accent 3/Accent 4", "accent3", "accent4"),
        ("{46F890A9-2807-4EBB-B81D-B2AA78EC7F39}", "Accent 5/Accent 6", "accent5", "accent6"),
        ("", "", "", ""),
        ("", "", "", ""),
        ("", "", "", ""),
    ]),
];

/// Built-in styles offered in the gallery: (id, name, definition).
/// Each family ("Light Style 3", "Medium Style 2") differs only in its theme color.
/// Ids from Microsoft's list of built-in table styles.
pub(crate) fn builtin_styles() -> Vec<(&'static str, String, String)> {
    const LIGHT3: [(&str, &str, &str); 7] = [
        ("{616DA210-FB5B-4158-B5E0-FEB733F419BA}", "Light Style 3", "tx1"),
        ("{BC89EF96-8CEA-46FF-86C4-4CE0E7609802}", "Light Style 3 - Accent 1", "accent1"),
        ("{5DA37D80-6434-44D0-A028-1B22A696006F}", "Light Style 3 - Accent 2", "accent2"),
        ("{8799B23B-EC83-4686-B30A-512413B5E67A}", "Light Style 3 - Accent 3", "accent3"),
        ("{ED083AE6-46FA-4A59-8FB0-9F97EB10719F}", "Light Style 3 - Accent 4", "accent4"),
        ("{BDBED569-4797-4DF1-A0F4-6AAB3CD982D8}", "Light Style 3 - Accent 5", "accent5"),
        ("{E8B1032C-EA38-4F05-BA0D-38AFFFC7BED3}", "Light Style 3 - Accent 6", "accent6"),
    ];
    const MEDIUM2: [(&str, &str, &str); 7] = [
        ("{073A0DAA-6AF3-43AB-8588-CEC1D06C72B9}", "Medium Style 2", "dk1"),
        (MEDIUM_STYLE_2, "Medium Style 2 - Accent 1", "accent1"),
        // PowerPoint 只認 …AFE0；以前寫成 …AFE8，PowerPoint 會當成未知樣式。
        ("{21E4AEA4-8DFA-4A89-87EB-49C32662AFE0}", "Medium Style 2 - Accent 2", "accent2"),
        ("{F5AB1C69-6EDB-4FF4-983F-18BD219EF322}", "Medium Style 2 - Accent 3", "accent3"),
        ("{00A15C55-8517-42AA-B614-E9B94910E393}", "Medium Style 2 - Accent 4", "accent4"),
        ("{7DF18680-E054-41AD-8BC1-D1AEF772440D}", "Medium Style 2 - Accent 5", "accent5"),
        ("{93296810-A885-4BE3-A3E7-6D5BEEA58F35}", "Medium Style 2 - Accent 6", "accent6"),
    ];
    let mut out: Vec<(&str, String, String)> = vec![
        ("{2D5ABB26-0587-4C30-8999-92F81FD0307C}", "No Style, No Grid".into(), r#"<a:tblStyle styleId="{2D5ABB26-0587-4C30-8999-92F81FD0307C}" styleName="No Style, No Grid"><a:wholeTbl><a:tcTxStyle><a:fontRef idx="minor"/><a:schemeClr val="tx1"/></a:tcTxStyle><a:tcStyle><a:tcBdr><a:left><a:ln><a:noFill/></a:ln></a:left><a:right><a:ln><a:noFill/></a:ln></a:right><a:top><a:ln><a:noFill/></a:ln></a:top><a:bottom><a:ln><a:noFill/></a:ln></a:bottom><a:insideH><a:ln><a:noFill/></a:ln></a:insideH><a:insideV><a:ln><a:noFill/></a:ln></a:insideV></a:tcBdr><a:fill><a:noFill/></a:fill></a:tcStyle></a:wholeTbl></a:tblStyle>"#.into()),
        ("{5940675A-B579-460E-94D1-54222C63F5DA}", "No Style, Table Grid".into(), r#"<a:tblStyle styleId="{5940675A-B579-460E-94D1-54222C63F5DA}" styleName="No Style, Table Grid"><a:wholeTbl><a:tcTxStyle><a:fontRef idx="minor"/><a:schemeClr val="tx1"/></a:tcTxStyle><a:tcStyle><a:tcBdr><a:left><a:ln w="12700"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill></a:ln></a:left><a:right><a:ln w="12700"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill></a:ln></a:right><a:top><a:ln w="12700"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill></a:ln></a:top><a:bottom><a:ln w="12700"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill></a:ln></a:bottom><a:insideH><a:ln w="12700"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill></a:ln></a:insideH><a:insideV><a:ln w="12700"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill></a:ln></a:insideV></a:tcBdr><a:fill><a:noFill/></a:fill></a:tcStyle></a:wholeTbl></a:tblStyle>"#.into()),
    ];
    let families = [
        (LIGHT_STYLE_3_XML, "{BC89EF96-8CEA-46FF-86C4-4CE0E7609802}", "Light Style 3 - Accent 1", &LIGHT3),
        (MEDIUM_STYLE_2_XML, MEDIUM_STYLE_2, "Medium Style 2 - Accent 1", &MEDIUM2),
    ];
    for (template, template_id, template_name, variants) in families {
        for &(id, name, color) in variants {
            let xml = template
                .replace(template_id, id)
                .replace(template_name, name)
                .replace(r#"val="accent1""#, &format!(r#"val="{color}""#));
            out.push((id, name.to_string(), xml));
        }
    }
    for (family, variants) in &FAMILIES {
        for &(id, accent, c, c2) in variants.iter().filter(|v| !v.0.is_empty()) {
            let name = if accent.is_empty() { family.to_string() } else { format!("{family} - {accent}") };
            let xml = format!(r#"<a:tblStyle styleId="{id}" styleName="{name}">{}</a:tblStyle>"#, family_parts(family, c, c2).concat());
            out.push((id, name, xml));
        }
    }
    out
}

fn parse_style_xml(xml: &str, id: &str, ctx: &ColorCtx) -> Option<TableStyle> {
    let wrapped = format!(r#"<a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">{xml}</a:tblStyleLst>"#);
    let doc = roxmltree::Document::parse(&wrapped).ok()?;
    let n = doc.root_element().first_element_child()?;
    Some(parse_style(n, id, ctx))
}

/// The gallery's built-in styles resolved against a theme.
pub(crate) fn resolved_builtins(ctx: &ColorCtx) -> Vec<TableStyle> {
    builtin_styles().into_iter().filter_map(|(id, _, xml)| parse_style_xml(&xml, id, ctx)).collect()
}

/// Finds and resolves style `id` in a `tableStyles.xml` document, falling back
/// to the built-in definitions (PowerPoint knows its built-in styles by id).
pub(crate) fn table_style(xml: Option<&str>, id: &str, ctx: &ColorCtx) -> Option<TableStyle> {
    let doc = xml.and_then(|x| roxmltree::Document::parse(x).ok());
    let found = doc.as_ref().and_then(|d| children(d.root_element(), "tblStyle").find(|s| s.attribute("styleId") == Some(id)));
    if let Some(n) = found {
        return Some(parse_style(n, id, ctx));
    }
    let (_, _, xml) = builtin_styles().into_iter().find(|(b, _, _)| *b == id)?;
    parse_style_xml(&xml, id, ctx)
}

/// Default table style id of a `tableStyles.xml` (`a:tblStyleLst@def`).
pub(crate) fn default_style_id(xml: Option<&str>) -> String {
    xml.and_then(|x| roxmltree::Document::parse(x).ok())
        .and_then(|d| d.root_element().attribute("def").map(str::to_string))
        .unwrap_or_else(|| MEDIUM_STYLE_2.to_string())
}

fn parse_style(n: Node, id: &str, ctx: &ColorCtx) -> TableStyle {
    let part = |name| style_part(child(n, name), ctx);
    TableStyle {
        id: id.to_string(),
        name: n.attribute("styleName").unwrap_or_default().to_string(),
        whole: part("wholeTbl"),
        band1_h: part("band1H"),
        band2_h: part("band2H"),
        band1_v: part("band1V"),
        band2_v: part("band2V"),
        first_row: part("firstRow"),
        last_row: part("lastRow"),
        first_col: part("firstCol"),
        last_col: part("lastCol"),
        nw_cell: part("nwCell"),
        ne_cell: part("neCell"),
        sw_cell: part("swCell"),
        se_cell: part("seCell"),
        background: child(n, "tblBg").and_then(|b| table_background(b, ctx)),
        shadow: child(n, "tblBg").and_then(|b| table_shadow(b, ctx)),
    }
}

pub(crate) fn table_flags(tbl: Node) -> TableFlags {
    let flag = |name| path(tbl, &["tblPr"]).and_then(|p| attr_bool(p, name)).unwrap_or(false);
    TableFlags {
        first_row: flag("firstRow"),
        last_row: flag("lastRow"),
        first_col: flag("firstCol"),
        last_col: flag("lastCol"),
        band_row: flag("bandRow"),
        band_col: flag("bandCol"),
    }
}

pub(crate) fn style_id(tbl: Node) -> Option<String> {
    path(tbl, &["tblPr", "tableStyleId"]).and_then(|n| n.text()).map(|s| s.trim().to_string())
}

/// Parses `a:tbl`. Cell text inherits the style's text formatting for its position.
pub(crate) fn table(tbl: Node, master: &Master, style: Option<Arc<TableStyle>>, rels: &HashMap<String, Rel>) -> Table {
    let ctx = &master.ctx;
    let cols: Vec<i64> = path(tbl, &["tblGrid"]).map(|g| children(g, "gridCol").map(|c| attr_i64(c, "w").unwrap_or(0)).collect()).unwrap_or_default();
    let mut table = Table { cols, rows: Vec::new(), flags: table_flags(tbl), style };
    // Shape the rows first so style parts (which depend on the row count) resolve correctly.
    let row_nodes: Vec<Node> = children(tbl, "tr").collect();
    table.rows = row_nodes.iter().map(|tr| TableRow { height: attr_i64(*tr, "h").unwrap_or(0), cells: Vec::new() }).collect();

    for (r, tr) in row_nodes.iter().enumerate() {
        let mut cells = Vec::new();
        for (c, tc) in children(*tr, "tc").enumerate() {
            let pr = child(tc, "tcPr");
            // Text formatting from the table style for this position, lowest priority first.
            let mut text_style = LevelStyle { latin: Some("+mn-lt".into()), ea: Some("+mn-ea".into()), ..Default::default() };
            for part in table.parts_for(r, c) {
                text_style.bold = part.bold.or(text_style.bold);
                text_style.italic = part.italic.or(text_style.italic);
                text_style.color = part.color.or(text_style.color);
            }
            let mut text = child(tc, "txBody").map(|tx| text_body(tx, master, None, &[], Some(text_style), rels)).unwrap_or_default();
            let margin = |name, default| pr.and_then(|p| attr_i64(p, name)).unwrap_or(default);
            text.insets = [margin("marL", MARGIN_LR), margin("marT", MARGIN_TB), margin("marR", MARGIN_LR), margin("marB", MARGIN_TB)];
            text.anchor = match pr.and_then(|p| p.attribute("anchor")) {
                Some("ctr") => Anchor::Middle,
                Some("b") => Anchor::Bottom,
                _ => Anchor::Top,
            };
            text.wrap = true;
            text.auto_grow = false;
            let edge = |name| pr.and_then(|p| child(p, name)).and_then(|ln| border(ln, ctx));
            cells.push(TableCell {
                text,
                grid_span: attr_i64(tc, "gridSpan").unwrap_or(1).max(1) as u32,
                row_span: attr_i64(tc, "rowSpan").unwrap_or(1).max(1) as u32,
                h_merge: attr_bool(tc, "hMerge").unwrap_or(false),
                v_merge: attr_bool(tc, "vMerge").unwrap_or(false),
                fill: pr.and_then(|p| cell_fill(p, ctx)).unwrap_or(CellFill::Inherit),
                borders: [edge("lnL"), edge("lnT"), edge("lnR"), edge("lnB")],
            });
        }
        // Keep rows rectangular even when a file omits trailing cells.
        cells.resize_with(table.cols.len().max(cells.len()), TableCell::default);
        table.rows[r].cells = cells;
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;
    use ppt_model::Color;

    fn ctx() -> ColorCtx {
        let theme = crate::style::Theme::parse(
            r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:themeElements><a:clrScheme name="t"><a:dk1><a:srgbClr val="000000"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1><a:accent3><a:srgbClr val="196B24"/></a:accent3></a:clrScheme></a:themeElements></a:theme>"#,
        );
        ColorCtx { theme, clr_map: Default::default() }
    }

    #[test]
    fn light_style_3_is_built_in() {
        // 檔案只寫了樣式 id、沒有定義時，也要畫出 PowerPoint 內建的框線
        let s = table_style(None, "{8799B23B-EC83-4686-B30A-512413B5E67A}", &ctx()).expect("Light Style 3 - Accent 3 is built in");
        assert_eq!(s.name, "Light Style 3 - Accent 3");
        let width = |b: Option<Border>| b.flatten().map(|l| (l.width, l.color));
        let green = Color::rgb(0x19, 0x6B, 0x24);
        for edge in [s.whole.left, s.whole.right, s.whole.top, s.whole.bottom, s.whole.inside_h, s.whole.inside_v] {
            assert_eq!(width(edge), Some((12_700, green)));
        }
        assert_eq!(width(s.first_row.bottom), Some((25_400, green)));
        assert_eq!(s.first_row.bold, Some(true));
        assert_eq!(s.last_row.top.flatten().map(|l| (l.width, l.compound)), Some((50_800, Compound::Double)), "total row has a double line");
        assert!(matches!(s.band1_h.fill, Some(CellFill::Solid(c)) if c.a < 255), "bands are translucent");
    }

    #[test]
    fn every_builtin_style_parses() {
        // 產生器組出的 XML 都要能解析，名稱與 id 一致
        for (id, name, xml) in builtin_styles() {
            let s = parse_style_xml(&xml, id, &ctx()).unwrap_or_else(|| panic!("{name} parses"));
            assert_eq!(s.name, name);
            assert!(s.whole != StylePart::default(), "{name} has a whole-table part");
        }
    }

    #[test]
    fn themed_styles_use_the_theme() {
        // 佈景主題樣式 2：背景是佈景主題第 3 個填滿（漸層），陰影來自第 3 個效果，框線取第 1 個線條樣式
        let theme = crate::style::Theme::parse(
            r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:themeElements>
              <a:clrScheme name="t"><a:dk1><a:srgbClr val="000000"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1><a:accent1><a:srgbClr val="4F81BD"/></a:accent1></a:clrScheme>
              <a:fmtScheme name="f">
                <a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
                  <a:gradFill><a:gsLst><a:gs pos="0"><a:schemeClr val="phClr"/></a:gs><a:gs pos="100000"><a:schemeClr val="phClr"><a:tint val="50000"/></a:schemeClr></a:gs></a:gsLst><a:lin ang="16200000" scaled="0"/></a:gradFill></a:fillStyleLst>
                <a:lnStyleLst><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="25400"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="38100"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst>
                <a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle>
                  <a:effectStyle><a:effectLst><a:outerShdw blurRad="40000" dist="23000" dir="5400000"><a:srgbClr val="000000"><a:alpha val="35000"/></a:srgbClr></a:outerShdw></a:effectLst></a:effectStyle></a:effectStyleLst>
              </a:fmtScheme></a:themeElements></a:theme>"#,
        );
        let ctx = ColorCtx { theme, clr_map: Default::default() };
        let s = table_style(None, "{D113A9D2-9D6B-4929-AA2D-F23B5EE8CBE7}", &ctx).expect("Themed Style 2 - Accent 1");
        assert!(matches!(&s.background, Some(Paint::Gradient(g)) if g.stops.len() == 2), "{:?}", s.background);
        assert_eq!(s.shadow.map(|sh| (sh.blur, sh.dist)), Some((40_000, 23_000)));
        assert_eq!(s.whole.left.flatten().map(|l| l.width), Some(9_525), "outer border from lnRef idx 1");
        assert_eq!(s.whole.inside_h, Some(None), "no inner grid");
        assert_eq!(s.first_row.bottom.flatten().map(|l| (l.width, l.color)), Some((38_100, Color::WHITE)));
    }

    #[test]
    fn dark_style_2_pairs_its_accents() {
        let s = table_style(None, "{0660B408-B3CF-4A94-85FC-2B1E0A45F4A2}", &ctx()).expect("Dark Style 2 - Accent 1/Accent 2");
        assert_eq!(s.name, "Dark Style 2 - Accent 1/Accent 2");
        let xml = builtin_styles().into_iter().find(|(i, _, _)| *i == "{91EBBBCC-DAD2-459C-BE2E-F6DE35CF9A28}").map(|(_, _, x)| x).unwrap();
        assert!(xml.contains(r#"val="accent3""#) && xml.contains(r#"val="accent4""#) && !xml.contains(r#"val="accent1""#));
    }

    #[test]
    fn builtin_ids_are_powerpoints() {
        let ids: Vec<&str> = builtin_styles().into_iter().map(|(id, _, _)| id).collect();
        assert!(ids.contains(&"{21E4AEA4-8DFA-4A89-87EB-49C32662AFE0}"));
        assert!(!ids.contains(&"{21E4AEA4-8DFA-4A89-87EB-49C32662AFE8}"));
        // 微軟清單裡的 74 種內建樣式都有
        assert_eq!(ids.len(), 74);
        for id in ["{9D7B26C5-4107-4FEC-AEDC-1716B250A1EF}", "{69CF1AB2-1976-4502-BF36-3FF5EA218861}", "{46F890A9-2807-4EBB-B81D-B2AA78EC7F39}"] {
            assert!(ids.contains(&id), "{id}");
        }
        let mut unique = ids.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), ids.len());
    }
}
