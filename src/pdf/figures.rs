// Figure geometry is independent of table review. Pixel analysis only finds
// rectangular frames and never produces text or numerical series.
use super::*;
type Rect = [f64; 4];
#[derive(Serialize, Deserialize)]
pub(super) struct Figure {
    pub(super) title: String,
    #[serde(default)]
    pub(super) caption: Option<usize>,
    pub(super) kind: String,
    #[serde(rename = "box")]
    pub(super) rect: Rect,
    pub(super) asset: usize,
    pub(super) atoms: Vec<usize>,
    pub(super) source: String,
}
fn inside([x, y, w, h]: Rect, a: f64, b: f64) -> bool {
    a >= x && a <= x + w && b >= y && b <= y + h
}
struct Shape {
    rect: Rect,
    curves: usize,
    lines: usize,
    fill: bool,
    color: String,
}
fn shape(path: roxmltree::Node) -> Option<Shape> {
    let m: Vec<f64> = path
        .attribute("transform")?
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();
    if m.len() != 6 {
        return None;
    }
    let (mut left, mut top, mut right, mut bottom) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    let (mut curves, mut lines) = (0, 0);
    for c in path.children().filter(|c| c.is_element()) {
        let (x, y) = match c.tag_name().name() {
            "curveto" => {
                curves += 1;
                (number(c, "x3"), number(c, "y3"))
            }
            "lineto" | "moveto" => {
                lines += usize::from(c.has_tag_name("lineto"));
                (number(c, "x"), number(c, "y"))
            }
            _ => continue,
        };
        let (u, v) = (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]);
        left = left.min(u);
        right = right.max(u);
        top = top.min(v);
        bottom = bottom.max(v)
    }
    (left.is_finite()).then_some(Shape {
        rect: [left, top, right - left, bottom - top],
        curves,
        lines,
        color: path.attribute("color").unwrap_or_default().to_owned(),
        fill: path.has_tag_name("fill_path"),
    })
}
// Group boxes by connectors terminating on two distinct edges. Adjacent
// table cells share borders and should not generate connector edges.
fn workflows(shapes: &[Shape]) -> Vec<Rect> {
    let mut nodes = Vec::new();
    for s in shapes
        .iter()
        .filter(|s| s.curves == 0 && s.lines >= 3 && s.rect[2] >= 18. && s.rect[3] >= 10.)
        .take(1024)
    {
        if !nodes.contains(&s.rect) {
            nodes.push(s.rect)
        }
    }
    if nodes.len() < 3 {
        return vec![];
    }
    let mut links = std::collections::HashMap::new();
    for line in shapes
        .iter()
        .filter(|s| !s.fill && s.lines == 1 && s.curves == 0)
        .take(4096)
    {
        let [x, y, w, h] = line.rect;
        let vertical = h > 4. && w < 1.;
        if !vertical && !(w > 4. && h < 1.) {
            continue;
        }
        let (pos, start, end) = if vertical {
            (x, y, y + h)
        } else {
            (y, x, x + w)
        };
        let (mut from, mut to) = (None, None);
        for (i, &[a, b, c, d]) in nodes.iter().enumerate() {
            let (l, r, u, v) = if vertical {
                (a, a + c, b, b + d)
            } else {
                (b, b + d, a, a + c)
            };
            if pos < l + 1. || pos > r - 1. {
                continue;
            }
            if (start - v).abs() <= 2. {
                from = Some(i)
            }
            if (end - u).abs() <= 2. {
                to = Some(i)
            }
        }
        if let (Some(a), Some(b)) = (from, to) {
            *links.entry((a, b)).or_insert(0) += 1;
        }
    }
    // Multiple parallel rules between the same two bands indicate columns.
    let mut edges = vec![vec![]; nodes.len()];
    for ((a, b), count) in links {
        if count == 1 {
            edges[a].push(b);
            edges[b].push(a);
        }
    }
    let mut seen = vec![false; nodes.len()];
    let mut panels = vec![];
    for i in 0..nodes.len() {
        if seen[i] || edges[i].is_empty() {
            continue;
        }
        let mut pending = vec![i];
        let mut count = 0;
        let [mut x, mut y, w, h] = nodes[i];
        let (mut r, mut bottom) = (x + w, y + h);
        while let Some(j) = pending.pop() {
            if seen[j] {
                continue;
            }
            seen[j] = true;
            count += 1;
            let [a, b, c, d] = nodes[j];
            x = x.min(a);
            y = y.min(b);
            r = r.max(a + c);
            bottom = bottom.max(b + d);
            pending.extend(edges[j].iter().copied())
        }
        if count < 3 {
            continue;
        }
        let frame = nodes
            .iter()
            .copied()
            .filter(|&rect| {
                inside(rect, x, y)
                    && inside(rect, r, bottom)
                    && rect[2] * rect[3] <= 3. * (r - x) * (bottom - y)
            })
            .min_by(|a, b| (a[2] * a[3]).total_cmp(&(b[2] * b[3])));
        panels.push(frame.unwrap_or([x, y, r - x, bottom - y]))
    }
    panels
}

pub(super) fn vectors(page: roxmltree::Node, p: &mut Page) {
    let shapes: Vec<_> = page
        .children()
        .filter(|n| n.has_tag_name("fill_path") || n.has_tag_name("stroke_path"))
        .filter_map(shape)
        .collect();
    let diagrams = workflows(&shapes);
    let panels = shapes
        .iter()
        .filter(|s| s.lines >= 3 && s.curves == 0 && s.rect[2] > 65. && s.rect[3] > 40.)
        .take(512)
        .map(|s| s.rect);
    for panel in diagrams.iter().copied().chain(panels) {
        let [x, y, w, h] = panel;
        if x < -1.
            || y < -1.
            || x + w > p.width + 2.
            || y + h > p.height + 2.
            || w * h > 0.92 * p.width * p.height
        {
            continue;
        }
        if p.figures
            .iter()
            .any(|f| inside(f.rect, x + w / 2., y + h / 2.))
        {
            continue;
        }
        let mut fills = std::collections::HashSet::new();
        let (mut sectors, mut dots, mut bars, mut tiles, mut slants) = (0, 0, 0, 0, 0);
        for s in &shapes {
            let [a, b, c, d] = s.rect;
            if !inside(panel, a + c / 2., b + d / 2.) || c >= w - 1. || d >= h - 1. {
                continue;
            }
            if s.curves > 0 && s.lines > 0 {
                sectors += 1
            } else if s.curves >= 2 && s.fill {
                dots += 1
            } else if s.fill && s.lines >= 3 && c > 2. && d > 2. {
                if d > c * 1.35 {
                    bars += 1
                } else {
                    tiles += 1;
                    fills.insert(&s.color);
                }
            } else if !s.fill && s.lines > 0 && c > 1. && d > 0.5 {
                slants += 1
            }
        }
        let kind = if diagrams.contains(&panel) {
            "Diagram"
        } else if sectors >= 2 {
            "Pie / donut chart"
        } else if dots >= 3 && slants >= 2 {
            "Line chart"
        } else if dots >= 3 {
            "Scatter plot"
        } else if bars >= 3 {
            "Bar chart"
        } else if tiles >= 9 && fills.len() >= 3 {
            "Heatmap"
        } else {
            continue;
        };
        // Only attach a title after classifying the visual independently.
        let caption = p
            .atoms
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                let txt = a.text.trim().to_ascii_lowercase();
                (txt.starts_with("figure ")
                    || txt.starts_with("fig.")
                    || txt.starts_with("chart ")
                    || txt.starts_with("graph "))
                    && a.x >= x - 8.
                    && a.x < x + w
                    && ((a.y + a.h - y).abs() < 22. || (a.y - y - h).abs() < 16.)
            })
            .min_by_key(|(_, a)| (a.x - x).abs() as i32);
        let mut atoms: Vec<_> = p
            .atoms
            .iter()
            .enumerate()
            .filter(|(_, a)| inside(panel, a.x + a.w / 2., a.y + a.h / 2.))
            .map(|(i, _)| i)
            .collect();
        let title = if let Some((i, a)) = caption {
            if !atoms.contains(&i) {
                atoms.push(i)
            }
            a.text
                .split_whitespace()
                .skip(1)
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            kind.to_owned()
        };
        p.figures.push(Figure {
            title,
            caption: caption.map(|(i, _)| i),
            kind: kind.to_owned(),
            rect: panel,
            asset: 0,
            atoms,
            source: "vector".into(),
        });
    }
}
// Find light, closed borders with long matching top and bottom edges.
// Ignore table rules with no matching verticals, and nested frames.
fn frames(data: &[u8], w: usize, h: usize) -> Vec<Rect> {
    let light = |v: u8| (200..=249).contains(&v);
    let mut runs = vec![];
    let mut out = vec![];
    for y in 0..h {
        let mut x = 0;
        while x < w {
            if !light(data[y * w + x]) {
                x += 1;
                continue;
            }
            let start = x;
            while x < w && light(data[y * w + x]) {
                x += 1
            }
            if x - start < 100 {
                continue;
            }
            let right = x - 1;
            for &(a, b, top) in &runs {
                if y - top < 75 || start.abs_diff(a) > 2 || right.abs_diff(b) > 2 {
                    continue;
                }
                let vertical = |col: usize| {
                    (col.saturating_sub(1)..=(col + 1).min(w - 1)).any(|j| {
                        (top..y).filter(|&i| light(data[i * w + j])).count() * 10 > (y - top) * 8
                    })
                };
                if !vertical(start) || !vertical(right) {
                    continue;
                }
                if out
                    .iter()
                    .any(|&r| inside(r, (start + right) as f64 / 2., (top + y) as f64 / 2.))
                {
                    continue;
                }
                // A plot has marks spanning both axes. Text rows and aligned
                // table columns leave substantial gutters in at least one direction.
                let rows = top + 3..y - 2;
                let cols = start + 3..x - 3;
                let occupied = |i: usize, j: usize| data[i * w + j] < 180;
                if rows
                    .clone()
                    .filter(|&i| cols.clone().any(|j| occupied(i, j)))
                    .count()
                    * 10
                    < rows.len() * 7
                    || cols
                        .clone()
                        .filter(|&j| rows.clone().any(|i| occupied(i, j)))
                        .count()
                        * 10
                        < cols.len() * 7
                {
                    continue;
                }
                out.push([
                    start as f64,
                    top as f64,
                    (x - start) as f64,
                    (y - top + 1) as f64,
                ]);
            }
            runs.push((start, right, y));
        }
    }
    out
}
pub(super) fn render(
    t: &Temp,
    p: &mut Page,
    index: usize,
    assets: &mut Vec<String>,
    total: &mut usize,
) -> R<()> {
    let n = (index + 1).to_string();
    if p.unsupported {
        t.run(&[
            "pdftoppm",
            "-f",
            &n,
            "-singlefile",
            "-scale-to",
            "1250",
            "-gray",
            "in.pdf",
            "gray",
        ])?;
        let bytes = t.bytes("gray.pgm")?;
        let mut parts = bytes.splitn(4, |&v| v == b'\n');
        if parts.next() != Some(b"P5") {
            return Err("Invalid page raster".into());
        }
        let dims = std::str::from_utf8(parts.next().ok_or("Missing raster dimensions")?)?;
        let (w, h) = dims.split_once(' ').ok_or("Bad raster dimensions")?;
        let (w, h) = (w.parse::<usize>()?, h.parse::<usize>()?);
        let data = parts.nth(1).ok_or("No raster pixels")?;
        require(data.len() == w * h, "Unexpected pixel count")?;
        for [x, y, u, v] in frames(data, w, h) {
            let (sx, sy) = (p.width / w as f64, p.height / h as f64);
            p.figures.push(Figure {
                caption: None,
                title: format!("Image panel on page {n}"),
                kind: "Possible chart".into(),
                source: "raster".into(),
                atoms: vec![],
                asset: 0,
                rect: [x * sx, y * sy, u * sx, v * sy],
            })
        }
    }
    for f in &mut p.figures {
        let [x, y, w, h] = f.rect.map(|v| (v * 2.).round().max(0.).to_string());
        t.run(&[
            "pdftoppm",
            "-f",
            &n,
            "-singlefile",
            "-r",
            "144",
            "-x",
            &x,
            "-y",
            &y,
            "-W",
            &w,
            "-H",
            &h,
            "-png",
            "in.pdf",
            "figure",
        ])?;
        let crop = B64.encode(t.bytes("figure.png")?);
        *total += crop.len();
        require(*total < 135_000_000, "Figures exceed visual storage budget")?;
        f.asset = assets.len();
        assets.push(crop)
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chart_with_native_labels_and_adjacent_text() -> R<()> {
        let mut p = Page {
            width: 400.,
            height: 400.,
            atoms: vec![
                Atom {
                    x: 10.,
                    y: 5.,
                    text: "FIGURE  Regional sales".into(),
                    ..Default::default()
                },
                Atom {
                    x: 45.,
                    y: 104.,
                    text: "May".into(),
                    ..Default::default()
                },
                Atom {
                    x: 180.,
                    y: 50.,
                    text: "Other column".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let mut xml = "<page>".to_string();
        for (x, y, w, h) in [
            (10, 20, 150, 100),
            (20, 30, 5, 65),
            (40, 35, 5, 60),
            (60, 45, 5, 50),
        ] {
            xml += &format!(
                r#"<fill_path transform="1 0 0 1 {x} {y}"><moveto x="0" y="0"/><lineto x="{w}" y="0"/><lineto x="{w}" y="{h}"/><lineto x="0" y="{h}"/><closepath/></fill_path>"#
            )
        }
        xml += "</page>";
        vectors(roxmltree::Document::parse(&xml)?.root_element(), &mut p);
        assert_eq!(p.figures.len(), 1);
        assert_eq!(p.figures[0].kind, "Bar chart");
        assert_eq!(p.figures[0].title, "Regional sales");
        assert_eq!(p.figures[0].atoms, [1, 0]);
        Ok(())
    }
    #[test]
    fn raster_frame_requires_plot_marks() {
        let mut pixels = vec![255; 200 * 200];
        for i in 10..190 {
            for j in [10, 189] {
                pixels[i * 200 + j] = 225;
                pixels[j * 200 + i] = 225
            }
        }
        assert!(frames(&pixels, 200, 200).is_empty());
        for i in 25..175 {
            pixels[i * 200 + i] = 40
        }
        assert_eq!(frames(&pixels, 200, 200), [[10., 10., 180., 180.]]);
    }
}

#[cfg(test)]
mod ownership_tests {
    use super::*;
    fn rect(rect: Rect, fill: bool) -> Shape {
        Shape {
            rect,
            fill,
            curves: 0,
            lines: if fill { 3 } else { 1 },
            color: String::new(),
        }
    }

    #[test]
    fn uncaptioned_workflow_and_table_rules() {
        let mut s = vec![];
        for y in [5., 45., 85.] {
            s.push(rect([5., y, 100., 20.], true))
        }
        for y in [25., 65.] {
            s.push(rect([55., y, 0., 20.], false))
        }
        assert_eq!(workflows(&s), vec![[5., 5., 100., 100.]]);
        for y in [25., 65.] {
            s.push(rect([35., y, 0., 20.], false))
        }
        assert!(workflows(&s).is_empty());
    }

    #[test]
    fn heatmap_owns_only_its_own_data() -> R<()> {
        let mut p = Page {
            width: 300.,
            height: 300.,
            ..Default::default()
        };
        for i in 0..4 {
            p.atoms.push(Atom {
                x: 10. + 50. * (i % 2) as f64,
                y: 10. + 20. * (i / 2) as f64,
                line: 1 + i / 2,
                text: i.to_string(),
                ..Default::default()
            });
        }
        p.figures.push(Figure {
            title: "Heatmap".into(),
            caption: None,
            kind: "Heatmap".into(),
            rect: [5., 5., 100., 60.],
            asset: 0,
            source: "vector".into(),
            atoms: vec![0, 1, 2, 3],
        });
        assert!(!figure_owns(&p.figures[0], &[0, 1, 2, 3, 4]));
        let table = Fragment {
            page: 1,
            title: "Matrix".into(),
            first: 1,
            last: 2,
            headers: 0,
            starts: vec![10., 60.],
            columns: vec!["a".into(), "b".into()],
            join: false,
            notes: vec![],
            wrap: vec![],
        };
        let items = regions(&[p], &[table])?;
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["kind"], "figure");
        assert_eq!(items[0]["dataRows"][1]["values"], json!(["2", "3"]));
        Ok(())
    }
}
