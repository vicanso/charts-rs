use super::{
    Arrow, Axis, Bubble, Circle, Grid, Legend, LegendCategory, Line, Pie, Polygon, Polyline,
    RawPath, Rect, Ribbon, Sector, SmoothBand, SmoothLine, SmoothLineFill, StraightLine,
    StraightLineFill, Text, TextSpan, TreeSink, wrap_legends_to_rows, write_svg_open_with_view_box,
};
use crate::{Align, Color, DEFAULT_FONT_FAMILY, Fill, Position, Symbol};
use pretty_assertions::assert_eq;
#[test]
fn test_ribbon() {
    let ribbon = |source: (f32, f32), target: (f32, f32)| Ribbon {
        fill: Fill::Solid((0, 0, 0).into()),
        cx: 100.0,
        cy: 100.0,
        r: 50.0,
        source,
        target,
        ..Default::default()
    };
    // Along the first arc, through the center to the second one, along
    // it, and back through the center.
    let band = "M100 50a50 50 0 0 1 50 50q-50 0-50 50a50 50 0 0 1-50-50q50 0 50-50z";
    assert_eq!(band, ribbon((0.0, 90.0), (180.0, 270.0)).path());
    assert_eq!(
        format!(r###"<path d="{band}" fill="#000"/>"###),
        ribbon((0.0, 90.0), (180.0, 270.0)).svg()
    );
    // The angles of an arc may come in either order.
    assert_eq!(band, ribbon((90.0, 0.0), (270.0, 180.0)).path());
    // An arc of more than half a turn takes the long way round.
    assert_eq!(
        "M100 50a50 50 0 1 1-50 50q50 0 0 0a50 50 0 0 1 50-50q0 50 0 0z",
        ribbon((0.0, 270.0), (270.0, 360.0)).path()
    );
    // From an arc back to itself.
    assert_eq!(
        "M100 50a50 50 0 0 1 50 50q-50 0-50-50z",
        ribbon((0.0, 90.0), (0.0, 90.0)).path()
    );
    // A full turn stops just short of its start, to stay an arc.
    let whole = ribbon((0.0, 360.0), (0.0, 360.0)).path();
    assert!(whole.starts_with("M100 50a50 50 0 1 1-.1 0q"), "{whole}");

    // Class, style, title and data attributes; a gradient brings its
    // definition along.
    let mut titled = ribbon((0.0, 90.0), (180.0, 270.0));
    titled.class = Some("ct-trigger".to_string());
    titled.style = Some("animation-delay:10ms".to_string());
    titled.title = Some("A → B: 1".to_string());
    titled.dataset = vec![("source".to_string(), "A".to_string())];
    titled.fill = Fill::LinearGradient {
        start_color: (255, 0, 0).into(),
        end_color: (0, 0, 255).into(),
        angle: 90.0,
    };
    let svg = titled.svg();
    assert!(svg.starts_with("<defs><linearGradient id=\"grad_FF0000FF_0000FFFF_90\""));
    assert!(svg.contains(r#"fill="url(#grad_FF0000FF_0000FFFF_90)""#));
    assert!(svg.contains(r#"class="ct-trigger" style="animation-delay:10ms" data-source="A""#));
    assert!(svg.contains("<title>A → B: 1</title>"));
}

#[test]
fn test_sector() {
    let sector = |start_angle: f32, delta: f32| Sector {
        fill: Fill::Solid((0, 0, 0).into()),
        cx: 100.0,
        cy: 100.0,
        r: 50.0,
        ir: 20.0,
        start_angle,
        delta,
        ..Default::default()
    };
    // A quarter of a ring, clockwise from 12 o'clock: out along the
    // outer edge, back along the inner one.
    let quarter = "M100 50a50 50 0 0 1 50 50h-30a20 20 0 0 0-20-20z";
    assert_eq!(quarter, sector(0.0, 90.0).path());
    assert_eq!(
        format!(r###"<path d="{quarter}" fill="#000"/>"###),
        sector(0.0, 90.0).svg()
    );
    // A backwards sweep is the same shape.
    assert_eq!(quarter, sector(90.0, -90.0).path());
    // More than half a turn takes the long way round on both edges.
    assert_eq!(
        "M100 50a50 50 0 1 1-50 50h30a20 20 0 1 0 20-20z",
        sector(0.0, 270.0).path()
    );
    // However thin, a sector keeps its angles.
    assert_eq!(
        "M100 50a50 50 0 0 1 .9 0l-.6 30a20 20 0 0 0-.3 0z",
        sector(0.0, 1.0).path()
    );
    // Without an inner radius it is a wedge from the center.
    let mut wedge = sector(0.0, 90.0);
    wedge.ir = 0.0;
    assert_eq!("M100 50a50 50 0 0 1 50 50h-50z", wedge.path());
    // A full turn is two outlines of two halves each: the ring, and
    // the hole the other way round.
    let ring =
        "M100 50a50 50 0 1 1 0 100 50 50 0 1 1 0-100zm0 30a20 20 0 1 0 0 40 20 20 0 1 0 0-40z";
    assert_eq!(ring, sector(0.0, 360.0).path());
    assert_eq!(ring, sector(0.0, 720.0).path());
    // Round caps: half circles as wide as the ring, at both ends.
    let mut round = sector(0.0, 90.0);
    round.round_cap = true;
    assert_eq!(
        "M100 50a50 50 0 0 1 50 50 15 15 0 0 1-30 0 20 20 0 0 0-20-20 15 15 0 0 1 0-30z",
        round.path()
    );
    // An inner radius beyond the outer one leaves nothing, not a mess.
    let mut inverted = sector(0.0, 90.0);
    inverted.ir = 80.0;
    assert_eq!(
        "M100 50a50 50 0 0 1 50 50h0a50 50 0 0 0-50-50z",
        inverted.path()
    );

    // Class, style, title and data attributes are written like a pie's.
    let mut titled = sector(0.0, 90.0);
    titled.class = Some("ct-trigger".to_string());
    titled.style = Some("animation-delay:10ms".to_string());
    titled.title = Some("A: 1".to_string());
    titled.dataset = vec![("series".to_string(), "A".to_string())];
    let svg = titled.svg();
    assert!(svg.contains(r#"class="ct-trigger" style="animation-delay:10ms" data-series="A""#));
    assert!(svg.contains("<title>A: 1</title>"));
}
#[test]
fn test_line() {
    let line = Line::default();
    assert_eq!(1.0, line.stroke_width);
    assert_eq!(None, line.color);

    assert_eq!(
        r###"<line x1="0" y1="1" x2="30" y2="5" stroke="#000"/>"###,
        Line {
            color: Some((0, 0, 0).into()),
            stroke_width: 1.0,
            left: 0.0,
            top: 1.0,
            right: 30.0,
            bottom: 5.0,
            ..Default::default()
        }
        .svg()
    );

    assert_eq!(
        r###"<line x1="0" y1="1" x2="30" y2="5" stroke="#000" stroke-opacity=".5"/>"###,
        Line {
            color: Some((0, 0, 0, 128).into()),
            stroke_width: 1.0,
            left: 0.0,
            top: 1.0,
            right: 30.0,
            bottom: 5.0,
            ..Default::default()
        }
        .svg()
    );

    assert_eq!(
        r###"<line x1="0" y1="1" x2="30" y2="5"/>"###,
        Line {
            color: None,
            stroke_width: 1.0,
            left: 0.0,
            top: 1.0,
            right: 30.0,
            bottom: 5.0,
            ..Default::default()
        }
        .svg()
    );

    assert_eq!(
        r###"<line x1="30" y1="10" x2="300" y2="10" stroke="#000" stroke-opacity=".5" stroke-dasharray="4,2"/>"###,
        Line {
            color: Some((0, 0, 0, 128).into()),
            stroke_width: 1.0,
            left: 30.0,
            top: 10.0,
            right: 300.0,
            bottom: 10.0,
            stroke_dash_array: Some("4,2".to_string()),
            ..Default::default()
        }
        .svg()
    );
}

#[test]
fn test_rect_dataset() {
    assert_eq!(
        r###"<rect width="10" height="10" data-date="2026-01-05" data-value="2" data-note="a&quot;b&amp;c"/>"###,
        Rect {
            left: 0.0,
            top: 0.0,
            width: 10.0,
            height: 10.0,
            dataset: vec![
                ("date".to_string(), "2026-01-05".to_string()),
                ("value".to_string(), "2".to_string()),
                // dropped: empty key, key that is not a valid attribute
                // name, and empty value
                ("".to_string(), "x".to_string()),
                ("bad key".to_string(), "x".to_string()),
                ("empty".to_string(), "".to_string()),
                // values are escaped like any other attribute
                ("note".to_string(), r#"a"b&c"#.to_string()),
            ],
            ..Default::default()
        }
        .svg()
    );
}

#[test]
fn test_rect() {
    assert_eq!(
        r###"<rect width="50" height="20" rx="3" ry="4" stroke="#000" fill="#FFF"/>"###,
        Rect {
            color: Some((0, 0, 0).into()),
            fill: Some(Fill::Solid((255, 255, 255).into())),
            left: 0.0,
            top: 0.0,
            width: 50.0,
            height: 20.0,
            rx: Some(3.0),
            ry: Some(4.0),
            ..Default::default()
        }
        .svg()
    );

    assert_eq!(
        r###"<rect width="50" height="20" rx="3" ry="4" stroke="#000" stroke-opacity=".5" fill="#FFF" fill-opacity=".2"/>"###,
        Rect {
            color: Some((0, 0, 0, 128).into()),
            fill: Some(Fill::Solid((255, 255, 255, 50).into())),
            left: 0.0,
            top: 0.0,
            width: 50.0,
            height: 20.0,
            rx: Some(3.0),
            ry: Some(4.0),
            ..Default::default()
        }
        .svg()
    );

    assert_eq!(
        r###"<rect width="50" height="20"/>"###,
        Rect {
            left: 0.0,
            top: 0.0,
            width: 50.0,
            height: 20.0,
            ..Default::default()
        }
        .svg()
    );

    // Linear gradient fill
    assert_eq!(
        r###"<defs><linearGradient id="grad_FF0000FF_0000FFFF_90" y1=".5" y2=".5"><stop offset="0" stop-color="#F00"/><stop offset="1" stop-color="#00F"/></linearGradient></defs><rect width="100" height="50" fill="url(#grad_FF0000FF_0000FFFF_90)"/>"###,
        Rect {
            fill: Some(Fill::LinearGradient {
                start_color: (255, 0, 0).into(),
                end_color: (0, 0, 255).into(),
                angle: 90.0,
            }),
            left: 0.0,
            top: 0.0,
            width: 100.0,
            height: 50.0,
            ..Default::default()
        }
        .svg()
    );
}

#[test]
fn test_bubble() {
    let c = Bubble {
        r: 15.0,
        x: 50.0,
        y: 50.0,
        fill: "#7EB26D".into(),
    };

    assert_eq!(
        r###"<path d="M40.4 61.5A15 15 0 0 1 35 50a15 15 0 0 1 30 0 15 15 0 0 1-5.4 11.5l-9.6 11z" fill="#7EB26D"/>"###,
        c.svg()
    );
}

#[test]
fn test_polyline() {
    let polyline = Polyline::default();
    assert_eq!(1.0, polyline.stroke_width);
    assert_eq!(None, polyline.color);

    assert_eq!(
        r###"<polyline fill="none" points="0,0 10,30 20,60 30,120" stroke="#000"/>"###,
        Polyline {
            color: Some((0, 0, 0).into()),
            stroke_width: 1.0,
            points: vec![
                (0.0, 0.0).into(),
                (10.0, 30.0).into(),
                (20.0, 60.0).into(),
                (30.0, 120.0).into(),
            ],
            ..Default::default()
        }
        .svg()
    );

    assert_eq!(
        r###"<polyline fill="none" points="0,0 10,30 20,60 30,120" stroke="#000" stroke-opacity=".5"/>"###,
        Polyline {
            color: Some((0, 0, 0, 128).into()),
            stroke_width: 1.0,
            points: vec![
                (0.0, 0.0).into(),
                (10.0, 30.0).into(),
                (20.0, 60.0).into(),
                (30.0, 120.0).into(),
            ],
            ..Default::default()
        }
        .svg()
    );

    assert_eq!(
        r###"<polyline fill="none" points="0,0 10,30 20,60 30,120"/>"###,
        Polyline {
            color: None,
            stroke_width: 1.0,
            points: vec![
                (0.0, 0.0).into(),
                (10.0, 30.0).into(),
                (20.0, 60.0).into(),
                (30.0, 120.0).into(),
            ],
            ..Default::default()
        }
        .svg()
    );
}

#[test]
fn test_circle() {
    let c = Circle::default();
    assert_eq!(None, c.stroke_color);
    assert_eq!(None, c.fill);
    assert_eq!(1.0, c.stroke_width);
    assert_eq!(3.0, c.r);

    assert_eq!(
        r###"<circle cx="10" cy="10" r="3" stroke="#000" fill="#FFF"/>"###,
        Circle {
            stroke_color: Some((0, 0, 0).into()),
            fill: Some((255, 255, 255).into()),
            stroke_width: 1.0,
            cx: 10.0,
            cy: 10.0,
            r: 3.0,
            ..Default::default()
        }
        .svg()
    );

    assert_eq!(
        r###"<circle cx="10" cy="10" r="3" stroke="#000" stroke-opacity=".5" fill-opacity=".08" fill="#FFF"/>"###,
        Circle {
            stroke_color: Some((0, 0, 0, 128).into()),
            fill: Some((255, 255, 255, 20).into()),
            stroke_width: 1.0,
            cx: 10.0,
            cy: 10.0,
            r: 3.0,
            ..Default::default()
        }
        .svg()
    );

    assert_eq!(
        r###"<circle cx="10" cy="10" r="3" fill="none"/>"###,
        Circle {
            stroke_color: None,
            fill: None,
            stroke_width: 1.0,
            cx: 10.0,
            cy: 10.0,
            r: 3.0,
            ..Default::default()
        }
        .svg()
    );
}

#[test]
fn test_arrow() {
    assert_eq!(
        r###"<path d="M30 30l-5-5 15 5-15 5z" fill="#7EB26D" stroke="#7EB26D"/>"###,
        Arrow {
            x: 30.0,
            y: 30.0,
            stroke_color: (126, 178, 109).into(),
            ..Arrow::default()
        }
        .svg()
    );
}

#[test]
fn test_polygon() {
    assert_eq!(
        r###"<polygon points="0,0 10,30 20,60 30,20" stroke="#000" fill="#FFF"/>"###,
        Polygon {
            color: Some((0, 0, 0).into()),
            fill: Some((255, 255, 255).into()),
            points: vec![
                (0.0, 0.0).into(),
                (10.0, 30.0).into(),
                (20.0, 60.0).into(),
                (30.0, 20.0).into(),
            ],
            ..Default::default()
        }
        .svg()
    );
    assert_eq!(
        r###"<polygon points="0,0 10,30 20,60 30,20" stroke="#000" stroke-opacity=".5" fill="#FFF" fill-opacity=".08"/>"###,
        Polygon {
            color: Some((0, 0, 0, 128).into()),
            fill: Some((255, 255, 255, 20).into()),
            points: vec![
                (0.0, 0.0).into(),
                (10.0, 30.0).into(),
                (20.0, 60.0).into(),
                (30.0, 20.0).into(),
            ],
            ..Default::default()
        }
        .svg()
    );
    assert_eq!(
        r###"<polygon points="0,0 10,30 20,60 30,20"/>"###,
        Polygon {
            color: None,
            fill: None,
            points: vec![
                (0.0, 0.0).into(),
                (10.0, 30.0).into(),
                (20.0, 60.0).into(),
                (30.0, 20.0).into(),
            ],
            ..Default::default()
        }
        .svg()
    );
}

#[test]
fn test_text() {
    assert_eq!(
        r###"<text font-size="14" x="0" y="0" dx="5" dy="5" font-weight="bold" transform="translate(-36 45.5)" font-family="Roboto" fill="#000">Hello World!</text>"###,
        Text {
            text: "Hello World!".to_string(),
            font_family: Some(DEFAULT_FONT_FAMILY.to_string()),
            font_size: Some(14.0),
            font_color: Some((0, 0, 0).into()),
            x: Some(0.0),
            y: Some(0.0),
            dy: Some(5.0),
            dx: Some(5.0),
            font_weight: Some("bold".to_string()),
            transform: Some("translate(-36 45.5)".to_string()),
            ..Default::default()
        }
        .svg()
    );

    assert_eq!(
        r###"<text>Hello World!</text>"###,
        Text {
            text: "Hello World!".to_string(),
            ..Default::default()
        }
        .svg()
    );
}

#[test]
fn test_pie() {
    let p = Pie {
        fill: Fill::Solid((0, 0, 0, 128).into()),
        stroke_color: Some((0, 0, 0).into()),
        cx: 250.0,
        cy: 250.0,
        r: 250.0,
        ir: 60.0,
        start_angle: 45.0,
        delta: 45.0,
        ..Default::default()
    };
    assert_eq!(
        r###"<path d="M298.1 201.9l123-123a8 8 0 0 1 11.7.6 250 250 0 0 1 67 161.8 8 8 0 0 1-7.8 8.7H318a8 8 0 0 1-8-2.1 60 60 0 0 0-16.1-38.8 8 8 0 0 1 4.2-7.2z" fill="#000" fill-opacity=".5" stroke="#000"/>"###,
        p.svg()
    );

    let p = Pie {
        fill: Fill::Solid((0, 0, 0, 128).into()),
        stroke_color: Some((0, 0, 0).into()),
        cx: 250.0,
        cy: 250.0,
        r: 250.0,
        ir: 0.0,
        start_angle: 45.0,
        delta: 45.0,
        border_radius: 0.0,
        ..Default::default()
    };
    assert_eq!(
        r###"<path d="M250 250L426.8 73.2l6 6.3a250 250 0 0 1 67 161.8l.2 8.7H250z" fill="#000" fill-opacity=".5" stroke="#000"/>"###,
        p.svg()
    );

    let p = Pie {
        fill: Fill::Solid((0, 0, 0, 128).into()),
        stroke_color: Some((0, 0, 0).into()),
        cx: 250.0,
        cy: 250.0,
        r: 250.0,
        ir: 0.0,
        start_angle: 45.0,
        delta: 45.0,
        ..Default::default()
    };
    assert_eq!(
        r###"<path d="M250 250L421.1 78.9a8 8 0 0 1 11.7.6 250 250 0 0 1 67 161.8 8 8 0 0 1-7.8 8.7H258z" fill="#000" fill-opacity=".5" stroke="#000"/>"###,
        p.svg()
    );

    let p = Pie {
        fill: Fill::Solid((0, 0, 0, 128).into()),
        stroke_color: Some((0, 0, 0).into()),
        cx: 150.0,
        cy: 150.0,
        r: 50.0,
        ir: 25.0,
        start_angle: 45.0,
        delta: 230.0,
        ..Default::default()
    };
    assert_eq!(
        r###"<path d="M173.3 126.7l6.4-6.4a8 8 0 0 1 6.9-4.4 50 50 0 0 1-70.7 70.7 50 50 0 0 1-15.8-39.2 8 8 0 0 1 8.1-1.1l8.9.8a8 8 0 0 1 7.9 1.6 25 25 0 0 0 49.9 3.5 25 25 0 0 0-6.6-19.2 8 8 0 0 1 5-6.3z" fill="#000" fill-opacity=".5" stroke="#000"/>"###,
        p.svg()
    );
}

#[test]
fn test_smooth_line() {
    let line = SmoothLine::default();
    assert_eq!(None, line.color);
    assert_eq!(1.0, line.stroke_width);
    assert_eq!(Some(Symbol::Circle(2.0, None)), line.symbol);

    assert_eq!(
        r###"<g stroke="#000"><path d="M0 0c2.5 7.5 8.1 22.3 10 30 3.1 12.3 7.7 51.1 10 50 2.7-1.4 6.7-55.1 10-60 1.7-2.6 7.5 22.5 10 30" fill="none"/><g fill="#FFF"><circle cx="0" cy="0" r="3"/><circle cx="10" cy="30" r="3"/><circle cx="20" cy="80" r="3"/><circle cx="30" cy="20" r="3"/><circle cx="40" cy="50" r="3"/></g></g>"###,
        SmoothLine {
            color: Some((0, 0, 0).into()),
            points: vec![
                (0.0, 0.0).into(),
                (10.0, 30.0).into(),
                (20.0, 80.0).into(),
                (30.0, 20.0).into(),
                (40.0, 50.0).into(),
            ],
            stroke_width: 1.0,
            symbol: Some(Symbol::Circle(3.0, Some((255, 255, 255).into()))),
            ..Default::default()
        }
        .svg()
    );

    assert_eq!(
        r###"<path d="M0 0c2.5 7.5 8.1 22.3 10 30 3.1 12.3 7.7 51.1 10 50 2.7-1.4 6.7-55.1 10-60 1.7-2.6 7.5 22.5 10 30" fill="none"/>"###,
        SmoothLine {
            color: None,
            points: vec![
                (0.0, 0.0).into(),
                (10.0, 30.0).into(),
                (20.0, 80.0).into(),
                (30.0, 20.0).into(),
                (40.0, 50.0).into(),
            ],
            stroke_width: 1.0,
            symbol: None,
            ..Default::default()
        }
        .svg()
    );
}

#[test]
fn test_straight_line() {
    let line = StraightLine::default();
    assert_eq!(None, line.color);
    assert_eq!(1.0, line.stroke_width);
    assert_eq!(Some(Symbol::Circle(2.0, None)), line.symbol);

    assert_eq!(
        r###"<g stroke="#000" fill="none"><path d="M0 0l10 30 10 50 10-60 10 30"/><circle cx="0" cy="0" r="3"/><circle cx="10" cy="30" r="3"/><circle cx="20" cy="80" r="3"/><circle cx="30" cy="20" r="3"/><circle cx="40" cy="50" r="3"/></g>"###,
        StraightLine {
            color: Some((0, 0, 0).into()),
            points: vec![
                (0.0, 0.0).into(),
                (10.0, 30.0).into(),
                (20.0, 80.0).into(),
                (30.0, 20.0).into(),
                (40.0, 50.0).into(),
            ],
            stroke_width: 1.0,
            symbol: Some(Symbol::Circle(3.0, None)),
            ..Default::default()
        }
        .svg()
    );

    assert_eq!(
        r###"<path d="M0 0l10 30 10 50 10-60 10 30" fill="none"/>"###,
        StraightLine {
            color: None,
            points: vec![
                (0.0, 0.0).into(),
                (10.0, 30.0).into(),
                (20.0, 80.0).into(),
                (30.0, 20.0).into(),
                (40.0, 50.0).into(),
            ],
            stroke_width: 1.0,
            symbol: None,
            ..Default::default()
        }
        .svg()
    );
}

#[test]
fn test_smooth_line_fill() {
    let fill = SmoothLineFill::default();
    assert_eq!(0.0, fill.bottom);
    assert_eq!(Fill::Solid((255, 255, 255, 255).into()), fill.fill);

    assert_eq!(
        r###"<path d="M0 0c2.5 7.5 8.1 22.3 10 30 3.1 12.3 7.7 51.1 10 50 2.7-1.4 6.7-55.1 10-60 1.7-2.6 7.5 22.5 10 30v50H0z" fill="#000" fill-opacity=".5"/>"###,
        SmoothLineFill {
            fill: Fill::Solid((0, 0, 0, 128).into()),
            points: vec![
                (0.0, 0.0).into(),
                (10.0, 30.0).into(),
                (20.0, 80.0).into(),
                (30.0, 20.0).into(),
                (40.0, 50.0).into(),
            ],
            bottom: 100.0,
        }
        .svg()
    );
}
#[test]
fn test_straight_line_fill() {
    let fill = StraightLineFill::default();
    assert_eq!(Fill::Solid(Color::default()), fill.fill);
    assert_eq!(0.0, fill.bottom);

    assert_eq!(
        r###"<path d="M0 0l10 30 10 50 10-60 10 30v50H0z" fill="#000" fill-opacity=".5"/>"###,
        StraightLineFill {
            fill: Fill::Solid((0, 0, 0, 128).into()),
            points: vec![
                (0.0, 0.0).into(),
                (10.0, 30.0).into(),
                (20.0, 80.0).into(),
                (30.0, 20.0).into(),
                (40.0, 50.0).into(),
            ],
            bottom: 100.0,
            ..Default::default()
        }
        .svg()
    );
}

#[test]
fn test_grid() {
    assert_eq!(
        r###"<path d="M58.3 10v290M106.7 10v290M155 10v290M203.3 10v290M251.7 10v290M10 68h290M10 126h290M10 184h290M10 242h290" stroke="#000"/>"###,
        Grid {
            left: 10.0,
            top: 10.0,
            right: 300.0,
            bottom: 300.0,
            color: Some((0, 0, 0).into()),
            stroke_width: 1.0,
            verticals: 6,
            hidden_verticals: vec![0, 6],
            horizontals: 5,
            hidden_horizontals: vec![0, 5],
            ..Default::default()
        }
        .svg()
    );
}
#[test]
fn test_axis() {
    let a = Axis::default();
    assert_eq!(Position::Bottom, a.position);
    assert_eq!(14.0, a.font_size);
    assert_eq!(DEFAULT_FONT_FAMILY, a.font_family);
    assert_eq!(None, a.font_color);
    assert_eq!(None, a.stroke_color);
    assert_eq!(5.0, a.name_gap);
    assert_eq!(Align::Center, a.name_align);
    assert_eq!(5.0, a.tick_length);

    assert_eq!(
        r###"<path d="M0 50h300M0 50v5m42.9-5v5m42.8-5v5m42.9-5v5m42.8-5v5m42.9-5v5m42.8-5v5M300 50v5" stroke="#000"/><g font-size="14" font-family="Roboto" fill="#000"><text x="7.4" y="69">Mon</text><text x="52.3" y="69">Tue</text><text x="93.1" y="69">Wed</text><text x="138" y="69">Thu</text><text x="184.9" y="69">Fri</text><text x="224.7" y="69">Sat</text><text x="266.6" y="69">Sun</text></g>"###,
        Axis {
            position: Position::Bottom,
            split_number: 7,
            font_color: Some((0, 0, 0).into()),
            data: vec![
                "Mon".to_string(),
                "Tue".to_string(),
                "Wed".to_string(),
                "Thu".to_string(),
                "Fri".to_string(),
                "Sat".to_string(),
                "Sun".to_string(),
            ],
            stroke_color: Some((0, 0, 0).into()),
            left: 0.0,
            top: 50.0,
            width: 300.0,
            height: 30.0,
            ..Default::default()
        }
        .svg()
        .unwrap()
    );
}

#[test]
fn test_legend() {
    assert_eq!(
        r###"<g stroke="#000" stroke-width="2"><line x1="10" y1="40" x2="35" y2="40"/><circle cx="22.5" cy="40" r="5.5" fill="#000"/></g><text font-size="14" x="38" y="44" font-family="Roboto" fill="#000">Line</text>"###,
        Legend {
            text: "Line".to_string(),
            font_size: 14.0,
            font_family: DEFAULT_FONT_FAMILY.to_string(),
            font_color: Some((0, 0, 0).into()),
            stroke_color: Some((0, 0, 0).into()),
            fill: Some((0, 0, 0).into()),
            left: 10.0,
            top: 30.0,
            ..Default::default()
        }
        .svg()
    );

    assert_eq!(
        r###"<rect x="10" y="35" width="25" height="10" stroke="#000" fill="#000"/><text font-size="14" x="38" y="44" font-family="Roboto" fill="#000">Line</text>"###,
        Legend {
            text: "Line".to_string(),
            font_size: 14.0,
            font_family: DEFAULT_FONT_FAMILY.to_string(),
            font_color: Some((0, 0, 0).into()),
            stroke_color: Some((0, 0, 0).into()),
            fill: Some((0, 0, 0).into()),
            left: 10.0,
            top: 30.0,
            category: LegendCategory::Rect,
            ..Default::default()
        }
        .svg()
    );
}

#[test]
fn test_wrap_legends_to_rows() {
    let rows = wrap_legends_to_rows(
        DEFAULT_FONT_FAMILY,
        14.0,
        &[
            "M1 - End of Inception",
            "M2 - End of Elaboration",
            "M3 - End of Construction",
            "M4 - End of Completion",
        ],
        600.0,
    );
    assert_eq!(
        rows,
        vec![
            (
                551.0,
                vec![
                    "M1 - End of Inception",
                    "M2 - End of Elaboration",
                    "M3 - End of Construction"
                ]
            ),
            (181.0, vec!["M4 - End of Completion"])
        ]
    );
}

#[test]
fn test_streaming_edge_cases() {
    // Text escaping and spans streaming.
    let t = Text {
        text: "A & B < C > D".to_string(),
        ..Default::default()
    };
    assert_eq!("<text>A &amp; B &lt; C &gt; D</text>", t.svg());

    let spanned = Text {
        spans: vec![
            TextSpan {
                text: "plain ".to_string(),
                bold: false,
                italic: false,
            },
            TextSpan {
                text: "b&i".to_string(),
                bold: true,
                italic: true,
            },
            TextSpan {
                text: "".to_string(),
                bold: true,
                italic: false,
            },
        ],
        ..Default::default()
    };
    assert_eq!(
        "<text>plain <tspan font-weight=\"bold\" font-style=\"italic\">b&amp;i</tspan></text>",
        spanned.svg()
    );

    // Title escaping via TagWriter::close_with_title.
    let r = Rect {
        width: 10.0,
        height: 20.0,
        title: Some("x < y & z > 0".to_string()),
        ..Default::default()
    };
    assert_eq!(
        "<rect width=\"10\" height=\"20\"><title>x &lt; y &amp; z &gt; 0</title></rect>",
        r.svg()
    );

    // SmoothBand streaming (standard & monotone) + short guard.
    let empty_band = SmoothBand {
        top: vec![(0.0, 10.0).into()],
        bottom: vec![(0.0, 20.0).into()],
        ..Default::default()
    };
    assert_eq!("", empty_band.svg());

    let band = SmoothBand {
        top: vec![(0.0, 10.0).into(), (50.0, 20.0).into(), (100.0, 5.0).into()],
        bottom: vec![
            (0.0, 40.0).into(),
            (50.0, 50.0).into(),
            (100.0, 35.0).into(),
        ],
        fill: Some((10, 20, 30, 128).into()),
        class: Some("band".to_string()),
        title: Some("A & B".to_string()),
        dataset: vec![("k".to_string(), "v".to_string())],
        ..Default::default()
    };
    let mut streamed_band = String::new();
    band.write_svg(&mut streamed_band);
    assert_eq!(band.svg(), streamed_band);
    assert!(
        streamed_band.starts_with("<path d=\"M0 10c"),
        "{streamed_band}"
    );
    assert!(
        streamed_band.contains("fill=\"#0A141E\" fill-opacity=\".5\" class=\"band\" data-k=\"v\"")
    );
    assert!(streamed_band.contains("<title>A &amp; B</title>"));

    let mut streamed_monotone = String::new();
    band.write_svg_monotone(&mut streamed_monotone);
    assert_eq!(band.svg_monotone(), streamed_monotone);

    // Grid with all lines hidden renders empty.
    let hidden_grid = Grid {
        left: 0.0,
        top: 0.0,
        right: 100.0,
        bottom: 100.0,
        stroke_width: 1.0,
        verticals: 1,
        hidden_verticals: vec![0, 1],
        horizontals: 0,
        ..Default::default()
    };
    assert_eq!("", hidden_grid.svg());

    // Axis with transparent stroke_color and empty label preserves framing.
    let transparent_axis = Axis {
        stroke_color: Some((0, 0, 0, 0).into()),
        data: vec!["".to_string(), "X".to_string()],
        width: 100.0,
        height: 20.0,
        ..Default::default()
    };
    let axis_svg = transparent_axis.svg().unwrap();
    assert!(axis_svg.starts_with("<text "), "{axis_svg}");
    assert!(axis_svg.ends_with("</text>"), "{axis_svg}");

    // write_svg_open_with_view_box with offset and viewBox.
    let mut svg_open = String::new();
    write_svg_open_with_view_box(&mut svg_open, 100.0, 50.0, 10.5, 20.0, Some((200.0, 100.0)));
    assert_eq!(
        "<svg width=\"100\" height=\"50\" viewBox=\"0 0 200 100\" xmlns=\"http://www.w3.org/2000/svg\" x=\"10.5\" y=\"20\">",
        svg_open
    );
}

#[test]
fn primitives_edge_cases_and_text_span_export() {
    use crate::{Component, TextSpan};

    // TextSpan is exported at the crate root alongside Text.
    let spanned = crate::Text {
        spans: vec![TextSpan {
            text: "ok".to_string(),
            bold: true,
            italic: false,
        }],
        ..Default::default()
    };
    assert_eq!(
        "<text><tspan font-weight=\"bold\">ok</tspan></text>",
        spanned.svg()
    );

    // Axis::primitives omits hidden strokes (zero/negative width, None, or transparent color)
    // while still emitting non-empty labels.
    let base_axis = |stroke_width: f32, stroke_color: Option<Color>| Axis {
        data: vec!["A".to_string(), "B".to_string()],
        width: 100.0,
        stroke_width,
        stroke_color,
        ..Default::default()
    };
    for hidden in [
        base_axis(0.0, Some((0, 0, 0).into())),
        base_axis(-1.0, Some((0, 0, 0).into())),
        base_axis(1.0, None),
        base_axis(1.0, Some((0, 0, 0, 0).into())),
    ] {
        let primitives = hidden.primitives().unwrap();
        assert!(
            !primitives.iter().any(|c| matches!(c, Component::Line(_))),
            "hidden axis should not emit Line primitives: {primitives:?}"
        );
        assert_eq!(
            2,
            primitives
                .iter()
                .filter(|c| matches!(c, Component::Text(_)))
                .count()
        );
    }

    let visible_axis = base_axis(1.0, Some((0, 0, 0).into())).primitives().unwrap();
    assert!(visible_axis.iter().any(|c| matches!(c, Component::Line(_))));
    assert!(visible_axis.iter().any(|c| matches!(c, Component::Text(_))));

    // Grid::primitives normalizes empty dash arrays and skips invisible grids.
    let base_grid = |color: Option<Color>, stroke_width: f32, dash: Option<&str>| Grid {
        left: 0.0,
        top: 0.0,
        right: 100.0,
        bottom: 100.0,
        color,
        stroke_width,
        stroke_dash_array: dash.map(str::to_string),
        verticals: 2,
        horizontals: 2,
        ..Default::default()
    };
    let solid_from_empty_dash = base_grid(Some((0, 0, 0).into()), 1.0, Some("")).primitives();
    assert!(!solid_from_empty_dash.is_empty());
    assert!(
        solid_from_empty_dash
            .iter()
            .all(|c| { matches!(c, Component::Line(line) if line.stroke_dash_array.is_none()) })
    );

    let dashed = base_grid(Some((0, 0, 0).into()), 1.0, Some("4,2")).primitives();
    assert!(!dashed.is_empty());
    assert!(dashed.iter().all(|c| {
        matches!(c, Component::Line(line) if line.stroke_dash_array.as_deref() == Some("4,2"))
    }));

    for hidden in [
        base_grid(Some((0, 0, 0).into()), 0.0, None),
        base_grid(None, 1.0, None),
        base_grid(Some((0, 0, 0, 0).into()), 1.0, None),
    ] {
        assert!(hidden.primitives().is_empty());
    }
}

#[test]
fn raw_path_escapes_unsafe_attributes_in_string_and_tree_sinks() {
    let rp = RawPath {
        d: r#"M0 0" onclick="alert(1)&<>"#.to_string(),
        stroke: Some((0, 0, 0).into()),
        stroke_width: 1.0,
        stroke_linecap: Some(r#"round" data-x="1"#),
        stroke_linejoin: Some(r#"bevel" data-y="2"#),
        ..Default::default()
    };

    let mut streamed = String::new();
    rp.write_svg(&mut streamed);
    assert!(
        streamed.contains(r#"d="M0 0&quot; onclick=&quot;alert(1)&amp;&lt;&gt;""#),
        "{streamed}"
    );
    assert!(
        streamed.contains(r#"stroke-linecap="round&quot; data-x=&quot;1""#),
        "{streamed}"
    );
    assert!(
        streamed.contains(r#"stroke-linejoin="bevel&quot; data-y=&quot;2""#),
        "{streamed}"
    );
    assert!(!streamed.contains("\" onclick="), "{streamed}");
    let parsed = crate::charts::compact::parse(&streamed).expect("valid escaped XML");
    assert_eq!(
        parsed.attr("d"),
        Some(r#"M0 0&quot; onclick=&quot;alert(1)&amp;&lt;&gt;"#)
    );
    assert_eq!(
        parsed.attr("stroke-linecap"),
        Some(r#"round&quot; data-x=&quot;1"#)
    );
    assert_eq!(
        parsed.attr("stroke-linejoin"),
        Some(r#"bevel&quot; data-y=&quot;2"#)
    );

    let mut tree_sink = TreeSink::new();
    rp.emit_svg(&mut tree_sink);
    let el = tree_sink.finish().unwrap();
    let mut tree_out = String::new();
    crate::charts::compact::serialize(&el, &mut tree_out);
    assert_eq!(streamed, tree_out);

    // Safe paths keep the fast path cleanly.
    let plain = RawPath {
        d: "M0 0L10 10".to_string(),
        stroke: Some((0, 0, 0).into()),
        stroke_width: 2.0,
        stroke_linecap: Some("round"),
        stroke_linejoin: Some("round"),
        ..Default::default()
    };
    let mut plain_out = String::new();
    plain.write_svg(&mut plain_out);
    assert_eq!(
        r##"<path d="M0 0L10 10" fill="none" stroke-width="2" stroke="#000" stroke-linecap="round" stroke-linejoin="round"/>"##,
        plain_out
    );
}
