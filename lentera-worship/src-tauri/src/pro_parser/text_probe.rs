use super::reflect::{field, flag, list, msg, num, pool, string};
use prost_reflect::{DynamicMessage, Value};
use std::path::Path;

fn int(m: &DynamicMessage, name: &str) -> i64 {
    match field(m, name) {
        Some(Value::I32(v)) => v as i64,
        Some(Value::I64(v)) => v,
        Some(Value::U32(v)) => v as i64,
        Some(Value::U64(v)) => v as i64,
        Some(Value::EnumNumber(v)) => v as i64,
        _ => 0,
    }
}

fn describe(t: &DynamicMessage) -> String {
    let attrs = msg(t, "attributes");
    let font = attrs.as_ref().and_then(|a| msg(a, "font"));
    let stroke = attrs
        .as_ref()
        .and_then(|a| msg(a, "stroke_color"))
        .map(|c| {
            (
                num(&c, "red"),
                num(&c, "green"),
                num(&c, "blue"),
                num(&c, "alpha"),
            )
        });
    let shadow = msg(t, "shadow").map(|s| {
        (
            flag(&s, "enable"),
            num(&s, "angle"),
            num(&s, "offset"),
            num(&s, "radius"),
            num(&s, "opacity"),
        )
    });
    format!(
        "font={} size={} kerning={} stroke_w={} stroke_c={:?} shadow={:?}",
        font.as_ref().map(|f| string(f, "name")).unwrap_or_default(),
        font.as_ref().map(|f| num(f, "size")).unwrap_or(0.0),
        attrs.as_ref().map(|a| num(a, "kerning")).unwrap_or(0.0),
        attrs
            .as_ref()
            .map(|a| num(a, "stroke_width"))
            .unwrap_or(0.0),
        stroke,
        shadow,
    )
}

#[test]
fn print_text_styles() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()) != Some("pro") {
            continue;
        }
        let bytes = std::fs::read(&p).unwrap();
        let desc = pool().get_message_by_name("rv.data.Presentation").unwrap();
        let pres = DynamicMessage::decode(desc, bytes.as_slice()).unwrap();
        for cue in list(&pres, "cues") {
            for action in list(&cue, "actions") {
                let Some(base) = msg(&action, "slide")
                    .and_then(|s| msg(&s, "presentation"))
                    .and_then(|p| msg(&p, "base_slide"))
                else {
                    continue;
                };
                println!(
                    "background={:?}",
                    msg(&base, "background_color").map(|c| (
                        num(&c, "red"),
                        num(&c, "green"),
                        num(&c, "blue"),
                        num(&c, "alpha")
                    ))
                );
                for el in list(&base, "elements") {
                    let Some(t) = msg(&el, "element").and_then(|e| msg(&e, "text")) else {
                        continue;
                    };
                    println!("{}", describe(&t));
                }
            }
        }
    }
}
