//! 多線線條（`a:ln@cmpd`：雙線、粗細線、三線）：把路徑往法線方向平移，每條線各描一次。

use vello::kurbo::{self as kurbo, BezPath, CubicBez, PathEl, PathSeg, Point, Vec2};

/// 路徑上的一段平移結果。
enum Piece {
    Line(Point, Point),
    /// 平移後的曲線（第一個元素是 MoveTo），連同起點與終點的切線方向。
    Curve(BezPath, Vec2, Vec2),
}

impl Piece {
    fn start(&self) -> Point {
        match self {
            Piece::Line(p, _) => *p,
            Piece::Curve(path, _, _) => path.elements().first().and_then(|e| e.end_point()).unwrap_or_default(),
        }
    }

    fn end(&self) -> Point {
        match self {
            Piece::Line(_, p) => *p,
            Piece::Curve(path, _, _) => path.elements().last().and_then(|e| e.end_point()).unwrap_or_default(),
        }
    }

    fn start_dir(&self) -> Vec2 {
        match self {
            Piece::Line(a, b) => (*b - *a).normalize(),
            Piece::Curve(_, d, _) => *d,
        }
    }

    fn end_dir(&self) -> Vec2 {
        match self {
            Piece::Line(a, b) => (*b - *a).normalize(),
            Piece::Curve(_, _, d) => *d,
        }
    }
}

/// 前進方向的左側法線（y 軸向下）。
fn left(dir: Vec2) -> Vec2 {
    Vec2::new(dir.y, -dir.x)
}

/// 切線方向；端點和控制點重合時往內找。
fn cubic_dirs(c: &CubicBez) -> Option<(Vec2, Vec2)> {
    let pick = |vs: [Vec2; 3]| vs.into_iter().find(|v| v.hypot() > 1e-9).map(Vec2::normalize);
    let start = pick([c.p1 - c.p0, c.p2 - c.p0, c.p3 - c.p0])?;
    let end = pick([c.p3 - c.p2, c.p3 - c.p1, c.p3 - c.p0])?;
    Some((start, end))
}

fn offset_segment(seg: PathSeg, d: f64) -> Option<Piece> {
    let c = match seg {
        PathSeg::Line(l) => {
            let dir = l.p1 - l.p0;
            if dir.hypot() < 1e-9 {
                return None;
            }
            let n = left(dir.normalize()) * d;
            return Some(Piece::Line(l.p0 + n, l.p1 + n));
        }
        PathSeg::Quad(q) => q.raise(),
        PathSeg::Cubic(c) => c,
    };
    let (sd, ed) = cubic_dirs(&c)?;
    // 控制點都在弦上（其實是直線）時，offset_cubic 不適用
    let chord = c.p3 - c.p0;
    let off_line = |p: Point| if chord.hypot() < 1e-9 { (p - c.p0).hypot() } else { chord.cross(p - c.p0).abs() / chord.hypot() };
    if off_line(c.p1) < 1e-6 && off_line(c.p2) < 1e-6 {
        return offset_segment(PathSeg::Line(kurbo::Line::new(c.p0, c.p3)), d);
    }
    let expected = c.p0 + left(sd) * d;
    let mut out = BezPath::new();
    kurbo::offset::offset_cubic(c, d, (d.abs() * 0.01).max(1e-3), &mut out);
    // offset_cubic 的正負方向和這裡的「左側」不一定相同，看起點落在哪一側
    let first = out.elements().first().and_then(|e| e.end_point());
    if first.is_none_or(|p| (p - expected).hypot() > d.abs() * 0.5) {
        kurbo::offset::offset_cubic(c, -d, (d.abs() * 0.01).max(1e-3), &mut out);
    }
    if out.elements().is_empty() {
        return None;
    }
    Some(Piece::Curve(out, sd, ed))
}

/// 兩條切線的交點：`a + s·da` 與 `b + u·db`。
fn intersect(a: Point, da: Vec2, b: Point, db: Vec2) -> Option<(Point, f64, f64)> {
    let det = da.cross(db);
    if det.abs() < 1e-9 {
        return None;
    }
    let s = (b - a).cross(db) / det;
    let u = (b - a).cross(da) / det;
    Some((a + da * s, s, u))
}

/// 把路徑往前進方向的左側平移 `d`（負值往右）。直線段的轉角接在平移後的交點，
/// 內外轉角都不會多出或缺一塊；曲線的外轉角以切線延伸接上。
pub fn offset_path(path: &BezPath, d: f64) -> BezPath {
    if d.abs() < 1e-9 {
        return path.clone();
    }
    let miter_limit = 4.0 * d.abs();
    let mut out = BezPath::new();
    for (segs, closed) in subpaths(path) {
        let mut pieces: Vec<Piece> = segs.into_iter().filter_map(|s| offset_segment(s, d)).collect();
        if pieces.is_empty() {
            continue;
        }
        // 相鄰兩段都是直線時，把共用的端點移到交點
        let n = pieces.len();
        let joins = if closed { n } else { n - 1 };
        for i in 0..joins {
            let j = (i + 1) % n;
            if let (Piece::Line(a0, a1), Piece::Line(b0, b1)) = (&pieces[i], &pieces[j])
                && let Some((x, _, _)) = intersect(*a1, *a1 - *a0, *b0, *b1 - *b0)
                && (x - *a1).hypot() <= miter_limit
            {
                if let Piece::Line(_, e) = &mut pieces[i] {
                    *e = x;
                }
                if let Piece::Line(s, _) = &mut pieces[j] {
                    *s = x;
                }
            }
        }
        let join = |out: &mut BezPath, prev: &Piece, next: &Piece| {
            let (e, s) = (prev.end(), next.start());
            if (e - s).hypot() < 1e-6 {
                return;
            }
            if let Some((x, sa, ub)) = intersect(e, prev.end_dir(), s, -next.start_dir())
                && sa > 0.0
                && ub > 0.0
                && (x - e).hypot() <= miter_limit
            {
                out.line_to(x);
            }
            out.line_to(s);
        };
        out.move_to(pieces[0].start());
        for i in 0..n {
            if i > 0 {
                join(&mut out, &pieces[i - 1], &pieces[i]);
            }
            match &pieces[i] {
                Piece::Line(_, p1) => out.line_to(*p1),
                Piece::Curve(c, _, _) => {
                    for el in c.elements().iter().skip(1) {
                        out.push(*el);
                    }
                }
            }
        }
        if closed {
            join(&mut out, &pieces[n - 1], &pieces[0]);
            out.close_path();
        }
    }
    out
}

/// 拆成子路徑：(各段, 是否封閉)。
fn subpaths(path: &BezPath) -> Vec<(Vec<PathSeg>, bool)> {
    let mut out = Vec::new();
    let mut segs = Vec::new();
    let (mut start, mut cur) = (Point::ZERO, Point::ZERO);
    let flush = |segs: &mut Vec<PathSeg>, closed: bool, out: &mut Vec<(Vec<PathSeg>, bool)>| {
        if !segs.is_empty() {
            out.push((std::mem::take(segs), closed));
        }
    };
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                flush(&mut segs, false, &mut out);
                start = p;
                cur = p;
            }
            PathEl::LineTo(p) => {
                segs.push(PathSeg::Line(kurbo::Line::new(cur, p)));
                cur = p;
            }
            PathEl::QuadTo(p1, p) => {
                segs.push(PathSeg::Quad(kurbo::QuadBez::new(cur, p1, p)));
                cur = p;
            }
            PathEl::CurveTo(p1, p2, p) => {
                segs.push(PathSeg::Cubic(CubicBez::new(cur, p1, p2, p)));
                cur = p;
            }
            PathEl::ClosePath => {
                if (cur - start).hypot() > 1e-9 {
                    segs.push(PathSeg::Line(kurbo::Line::new(cur, start)));
                }
                flush(&mut segs, true, &mut out);
                cur = start;
            }
        }
    }
    flush(&mut segs, false, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points(p: &BezPath) -> Vec<(f64, f64)> {
        p.elements().iter().filter_map(|e| e.end_point()).map(|p| ((p.x * 1000.0).round() / 1000.0, (p.y * 1000.0).round() / 1000.0)).collect()
    }

    #[test]
    fn offsets_a_line_to_its_left() {
        // 由左往右的水平線，左側是上方（y 較小）
        let mut p = BezPath::new();
        p.move_to((0.0, 10.0));
        p.line_to((100.0, 10.0));
        assert_eq!(points(&offset_path(&p, 2.0)), vec![(0.0, 8.0), (100.0, 8.0)]);
        assert_eq!(points(&offset_path(&p, -2.0)), vec![(0.0, 12.0), (100.0, 12.0)]);
    }

    #[test]
    fn rectangle_corners_meet() {
        // 順時針矩形，左側是外側：平移後是大一圈的矩形，轉角剛好相接
        let mut p = BezPath::new();
        p.move_to((0.0, 0.0));
        p.line_to((10.0, 0.0));
        p.line_to((10.0, 10.0));
        p.line_to((0.0, 10.0));
        p.close_path();
        let out = points(&offset_path(&p, 1.0));
        assert_eq!(out, vec![(-1.0, -1.0), (11.0, -1.0), (11.0, 11.0), (-1.0, 11.0), (-1.0, -1.0)]);
        let inner = points(&offset_path(&p, -1.0));
        assert_eq!(inner, vec![(1.0, 1.0), (9.0, 1.0), (9.0, 9.0), (1.0, 9.0), (1.0, 1.0)]);
    }

    #[test]
    fn curves_move_to_the_same_side() {
        let mut p = BezPath::new();
        p.move_to((0.0, 0.0));
        p.curve_to((30.0, 0.0), (70.0, 0.0), (100.0, 0.0001));
        p.curve_to((130.0, 40.0), (130.0, 60.0), (100.0, 100.0));
        let out = offset_path(&p, 2.0);
        let first = out.elements()[0].end_point().unwrap();
        assert!((first.y + 2.0).abs() < 1e-6, "{first:?}");
    }
}
