use serde_json::{Map, Value};
use std::fmt::{self, Write};
use tracing_core::field::{Field, Visit};

#[derive(Default)]
struct Fields(Map<String, Value>);

pub fn json(record: impl FnOnce(&mut dyn Visit)) -> String {
    let mut fields = Fields::default();
    record(&mut fields);
    Value::Object(fields.0).to_string()
}

impl Fields {
    fn put(&mut self, field: &Field, value: impl Into<Value>) {
        self.0.insert(field.name().to_owned(), value.into());
    }

    fn formatted(&mut self, field: &Field, args: fmt::Arguments<'_>) {
        let mut text = String::new();
        if text.write_fmt(args).is_err() {
            text = "<format error>".into();
        }
        self.put(field, text);
    }
}

impl Visit for Fields {
    fn record_str(&mut self, f: &Field, v: &str) {
        self.put(f, v);
    }
    fn record_bool(&mut self, f: &Field, v: bool) {
        self.put(f, v);
    }
    fn record_i64(&mut self, f: &Field, v: i64) {
        self.put(f, v);
    }
    fn record_u64(&mut self, f: &Field, v: u64) {
        self.put(f, v);
    }
    fn record_i128(&mut self, f: &Field, v: i128) {
        self.put(f, v.to_string());
    }
    fn record_u128(&mut self, f: &Field, v: u128) {
        self.put(f, v.to_string());
    }
    fn record_f64(&mut self, f: &Field, v: f64) {
        if v.is_finite() {
            self.put(f, v);
        } else {
            self.put(f, v.to_string());
        }
    }
    fn record_bytes(&mut self, f: &Field, v: &[u8]) {
        self.put(f, v);
    }
    fn record_error(&mut self, f: &Field, v: &(dyn std::error::Error + 'static)) {
        self.formatted(f, format_args!("{v}"));
    }
    fn record_debug(&mut self, f: &Field, v: &dyn fmt::Debug) {
        self.formatted(f, format_args!("{v:?}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Broken;
    impl fmt::Debug for Broken {
        fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
            Err(fmt::Error)
        }
    }

    #[test]
    fn field_types_and_escaping() {
        assert_eq!(json(|_| {}), "{}");
        let site = tracing::callsite!(name: "types", kind: tracing_core::metadata::Kind::EVENT,
            fields: text, b, i, u, x, big, huge, nan, inf, bytes, err, bad, message);
        use tracing_core::Callsite;
        let field = |name: &str| site.metadata().fields().field(name).unwrap();
        let encoded = json(|v| {
            v.record_str(&field("text"), "old");
            v.record_str(&field("text"), "中文\"\0");
            v.record_bool(&field("b"), true);
            v.record_i64(&field("i"), i64::MIN);
            v.record_u64(&field("u"), u64::MAX);
            v.record_f64(&field("x"), 1.25);
            v.record_i128(&field("big"), i128::MIN);
            v.record_u128(&field("huge"), u128::MAX);
            v.record_f64(&field("nan"), f64::NAN);
            v.record_f64(&field("inf"), f64::NEG_INFINITY);
            v.record_bytes(&field("bytes"), &[0, 255]);
            v.record_error(&field("err"), &std::io::Error::other("oops"));
            v.record_debug(&field("bad"), &Broken);
            v.record_debug(&field("message"), &format_args!("hello {}", 42));
        });
        assert_eq!(
            serde_json::from_str::<Value>(&encoded).unwrap(),
            serde_json::json!({
                "text":"中文\"\0", "b":true, "i":i64::MIN, "u":u64::MAX, "x":1.25,
                "big":i128::MIN.to_string(), "huge":u128::MAX.to_string(), "nan":"NaN", "inf":"-inf",
                "bytes":[0,255], "err":"oops", "bad":"<format error>", "message":"hello 42"
            })
        );
    }
}
