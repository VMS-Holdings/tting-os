//! 노드 트리를 읽을 만한 크기로: 이름 · 글 · 자리 · 배치 · 색 · 글꼴만 남기고, 숨은 것과 기본값은 뺀다.
//! <https://developers.figma.com/docs/rest-api/file-node-types/>

use serde_json::{Map, Value, json};

const TEXT_CHARS: usize = 2_000;

/// 이름표: 노드에는 id 만 있고 이름은 응답의 `components` · `styles` 에 있다.
pub(crate) struct Names<'a> {
    pub components: &'a Value,
    pub sets: &'a Value,
    pub styles: &'a Value,
}

fn shown(v: &Value) -> bool {
    v["visible"] != false
}

fn kids(v: &Value) -> impl Iterator<Item = &Value> {
    v["children"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| shown(c))
}

/// `depth` 까지 보일 노드 수.
fn count(v: &Value, depth: usize) -> usize {
    match depth {
        0 => 1,
        _ => 1 + kids(v).map(|c| count(c, depth - 1)).sum::<usize>(),
    }
}

/// `max` 개를 넘지 않는 가장 깊은 깊이. 한쪽 가지만 깊이 보이지 않게 모두 같은 깊이에서 끊는다.
pub(crate) fn fitting(v: &Value, depth: usize, max: usize) -> usize {
    (1..=depth).rev().find(|d| count(v, *d) <= max).unwrap_or(1)
}

fn number(v: &Value) -> Option<Value> {
    let n = (v.as_f64()? * 100.0).round() / 100.0;
    Some(if n.fract() == 0.0 {
        json!(n as i64)
    } else {
        json!(n)
    })
}

fn nonzero(v: &Value) -> Option<Value> {
    number(v).filter(|n| *n != 0)
}

fn color(c: &Value, opacity: f64) -> String {
    let part = |k: &str| (c[k].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8;
    let alpha = (c["a"].as_f64().unwrap_or(1.0) * opacity * 255.0).round() as u8;
    let mut out = format!("#{:02X}{:02X}{:02X}", part("r"), part("g"), part("b"));
    if alpha < 255 {
        out.push_str(&format!("{alpha:02X}"));
    }
    out
}

fn paint(p: &Value) -> String {
    let opacity = p["opacity"].as_f64().unwrap_or(1.0);
    let kind = p["type"].as_str().unwrap_or_default();
    if kind == "SOLID" {
        return color(&p["color"], opacity);
    }
    let name = kind.to_lowercase().replace('_', "-");
    let stops: Vec<String> = p["gradientStops"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| {
            let at = s["position"].as_f64().unwrap_or(0.0) * 100.0;
            format!("{} {}%", color(&s["color"], opacity), at.round())
        })
        .collect();
    match stops.is_empty() {
        true => name,
        false => format!("{name}({})", stops.join(", ")),
    }
}

fn paints(v: &Value) -> Vec<String> {
    let all = v.as_array().into_iter().flatten();
    all.filter(|p| shown(p)).map(paint).collect()
}

fn effect(e: &Value) -> String {
    let n = |v: &Value| number(v).unwrap_or(json!(0));
    let kind = e["type"].as_str().unwrap_or_default().to_lowercase();
    let kind = kind.replace('_', "-");
    match e["offset"].is_object() {
        true => format!(
            "{kind} {} {} {} {} {}",
            n(&e["offset"]["x"]),
            n(&e["offset"]["y"]),
            n(&e["radius"]),
            n(&e["spread"]),
            color(&e["color"], 1.0)
        ),
        false => format!("{kind} {}", n(&e["radius"])),
    }
}

fn word(v: &Value) -> Option<Value> {
    let s = v.as_str()?.to_lowercase().replace('_', "-");
    Some(json!(s))
}

fn layout(v: &Value) -> Option<Value> {
    let mode = match v["layoutMode"].as_str()? {
        "HORIZONTAL" => "row",
        "VERTICAL" => "column",
        "GRID" => "grid",
        _ => return None,
    };
    let mut m = Map::new();
    m.insert("mode".into(), json!(mode));
    let mut put = |k: &str, x: Option<Value>| {
        if let Some(x) = x {
            m.insert(k.into(), x);
        }
    };
    put("wrap", (v["layoutWrap"] == "WRAP").then(|| json!(true)));
    put("gap", nonzero(&v["itemSpacing"]));
    let side = |k: &str| nonzero(&v[k]).unwrap_or(json!(0));
    let pad = ["paddingTop", "paddingRight", "paddingBottom", "paddingLeft"].map(side);
    put("padding", pad.iter().any(|p| *p != 0).then(|| json!(pad)));
    put("main", word(&v["primaryAxisAlignItems"]));
    put("cross", word(&v["counterAxisAlignItems"]));
    Some(Value::Object(m))
}

fn font(v: &Value) -> Value {
    let s = &v["style"];
    let mut m = Map::new();
    for (k, x) in [
        ("family", s.get("fontFamily").cloned()),
        ("size", number(&s["fontSize"])),
        ("weight", number(&s["fontWeight"])),
        ("line_height", number(&s["lineHeightPx"])),
        ("letter_spacing", nonzero(&s["letterSpacing"])),
        (
            "align",
            word(&s["textAlignHorizontal"]).filter(|a| a != "left"),
        ),
    ] {
        if let Some(x) = x {
            m.insert(k.into(), x);
        }
    }
    Value::Object(m)
}

fn clipped(s: &str) -> String {
    tting_task_manager_base::text::clip(s, TEXT_CHARS)
}

fn component(v: &Value, n: &Names<'_>) -> Option<String> {
    let c = &n.components[v["componentId"].as_str()?];
    let name = c["name"].as_str()?;
    let set = c["componentSetId"].as_str().map(|s| &n.sets[s]["name"]);
    Some(match set.and_then(Value::as_str) {
        Some(set) => format!("{set} / {name}"),
        None => name.into(),
    })
}

/// `at` 은 부모의 왼쪽 위. 맨 위 노드는 자리를 적지 않는다.
pub(crate) fn outline(v: &Value, at: Option<(f64, f64)>, depth: usize, n: &Names<'_>) -> Value {
    let mut m = Map::new();
    for k in ["id", "name", "type"] {
        m.insert(k.into(), v[k].clone());
    }
    let mut put = |k: &str, x: Option<Value>| {
        if let Some(x) = x {
            m.insert(k.into(), x);
        }
    };
    let b = &v["absoluteBoundingBox"];
    let here = b["x"].as_f64().zip(b["y"].as_f64());
    if let (Some((x, y)), Some((px, py))) = (here, at) {
        put("x", number(&json!(x - px)));
        put("y", number(&json!(y - py)));
    }
    put("width", number(&b["width"]));
    put("height", number(&b["height"]));
    let size = |k: &str| word(&v[k]).filter(|s| s != "fixed");
    put("width_mode", size("layoutSizingHorizontal"));
    put("height_mode", size("layoutSizingVertical"));
    put("layout", layout(v));
    let list = |x: Vec<String>| (!x.is_empty()).then(|| json!(x));
    put("fill", list(paints(&v["fills"])));
    let stroke = paints(&v["strokes"]);
    if !stroke.is_empty() {
        put("stroke", list(stroke));
        put("stroke_width", number(&v["strokeWeight"]));
    }
    let corners = v["rectangleCornerRadii"].as_array().map(|r| {
        let each: Vec<Value> = r.iter().filter_map(number).collect();
        json!(each)
    });
    put("radius", corners.or_else(|| nonzero(&v["cornerRadius"])));
    let effects = v["effects"].as_array().into_iter().flatten();
    put(
        "effects",
        list(effects.filter(|e| shown(e)).map(effect).collect()),
    );
    put("opacity", number(&v["opacity"]).filter(|o| *o != 1));
    if v["type"] == "TEXT" {
        put("text", v["characters"].as_str().map(|t| json!(clipped(t))));
        put("font", Some(font(v)));
    }
    put("component", component(v, n).map(Value::String));
    let styles: Map<String, Value> = v["styles"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(k, id)| Some((k.clone(), n.styles[id.as_str()?].get("name")?.clone())))
        .collect();
    put(
        "styles",
        (!styles.is_empty()).then(|| Value::Object(styles)),
    );
    let inside: Vec<&Value> = kids(v).collect();
    if !inside.is_empty() {
        match depth {
            0 => put("more_inside", Some(json!(inside.len()))),
            _ => {
                let all = inside.into_iter().map(|c| outline(c, here, depth - 1, n));
                put("children", Some(all.collect()));
            }
        }
    }
    Value::Object(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card() -> Value {
        json!({"id": "1:1", "name": "Card", "type": "FRAME", "absoluteBoundingBox": {"x": 100.0, "y": 50.0, "width": 320.0, "height": 120.5},
        "layoutMode": "VERTICAL", "itemSpacing": 8.0, "paddingTop": 16.0, "paddingRight": 16.0, "paddingBottom": 16.0, "paddingLeft": 16.0,
        "counterAxisAlignItems": "CENTER", "layoutSizingHorizontal": "FILL", "layoutSizingVertical": "FIXED",
        "fills": [{"type": "SOLID", "color": {"r": 1.0, "g": 1.0, "b": 1.0, "a": 1.0}}, {"type": "SOLID", "visible": false, "color": {"r": 0, "g": 0, "b": 0, "a": 1}}],
        "strokes": [{"type": "SOLID", "opacity": 0.5, "color": {"r": 0.0, "g": 0.0, "b": 0.0, "a": 1.0}}], "strokeWeight": 1.0, "cornerRadius": 12.0,
        "effects": [{"type": "DROP_SHADOW", "visible": true, "radius": 8.0, "offset": {"x": 0.0, "y": 4.0}, "color": {"r": 0.0, "g": 0.0, "b": 0.0, "a": 0.25}}],
        "styles": {"fill": "9:1"},
        "children": [
            {"id": "1:2", "name": "Title", "type": "TEXT", "characters": "안녕", "absoluteBoundingBox": {"x": 116.0, "y": 66.0, "width": 40.0, "height": 20.0},
                "style": {"fontFamily": "Pretendard", "fontSize": 16.0, "fontWeight": 600, "lineHeightPx": 24.0, "letterSpacing": 0.0, "textAlignHorizontal": "LEFT"}},
            {"id": "1:3", "name": "Hidden", "type": "TEXT", "visible": false, "characters": "숨김"},
            {"id": "1:4", "name": "Button", "type": "INSTANCE", "componentId": "7:1", "absoluteBoundingBox": {"x": 116.0, "y": 94.0, "width": 80.0, "height": 32.0},
                "fills": [{"type": "GRADIENT_LINEAR", "gradientStops": [{"position": 0.0, "color": {"r": 1.0, "g": 0.0, "b": 0.0, "a": 1.0}}, {"position": 1.0, "color": {"r": 0.0, "g": 0.0, "b": 1.0, "a": 1.0}}]}],
                "children": [{"id": "1:5", "name": "Label", "type": "TEXT", "characters": "확인"}]}
        ]})
    }

    #[test]
    fn a_frame_reads_like_a_spec() {
        let (components, sets, styles) = (
            json!({"7:1": {"name": "size=md", "componentSetId": "7:0"}}),
            json!({"7:0": {"name": "Button"}}),
            json!({"9:1": {"name": "surface/default"}}),
        );
        let n = Names {
            components: &components,
            sets: &sets,
            styles: &styles,
        };
        let v = outline(&card(), None, 1, &n);
        assert_eq!(
            (&v["x"], &v["width"], &v["height"]),
            (&Value::Null, &json!(320), &json!(120.5))
        );
        assert_eq!(
            v["layout"],
            json!({"mode": "column", "gap": 8, "padding": [16, 16, 16, 16], "cross": "center"})
        );
        assert_eq!(
            (&v["width_mode"], v.get("height_mode")),
            (&json!("fill"), None)
        );
        assert_eq!(
            (&v["fill"], &v["stroke"], &v["radius"]),
            (&json!(["#FFFFFF"]), &json!(["#00000080"]), &json!(12))
        );
        assert_eq!(v["effects"], json!(["drop-shadow 0 4 8 0 #00000040"]));
        assert_eq!(v["styles"], json!({"fill": "surface/default"}));
        let kids = v["children"].as_array().unwrap();
        assert_eq!(kids.len(), 2, "숨은 것은 뺀다");
        assert_eq!(
            (&kids[0]["x"], &kids[0]["text"]),
            (&json!(16), &json!("안녕"))
        );
        assert_eq!(
            kids[0]["font"],
            json!({"family": "Pretendard", "size": 16, "weight": 600, "line_height": 24})
        );
        assert_eq!(kids[1]["component"], "Button / size=md");
        assert_eq!(
            kids[1]["fill"],
            json!(["gradient-linear(#FF0000 0%, #0000FF 100%)"])
        );
        assert_eq!(
            (&kids[1]["more_inside"], kids[1].get("children")),
            (&json!(1), None)
        );
    }

    #[test]
    fn too_many_nodes_make_it_shallower() {
        assert_eq!(count(&card(), 9), 4);
        assert_eq!(fitting(&card(), 5, 4), 5);
        assert_eq!(fitting(&card(), 5, 3), 1);
        assert_eq!(fitting(&card(), 5, 1), 1, "아이들은 늘 보인다");
    }
}
