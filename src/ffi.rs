use std::ffi::{c_char, c_int, CString};
use tracing_core::Metadata;

fn text(value: &str) -> CString {
    CString::new(value).unwrap_or_else(|_| CString::new(value.replace('\0', "\\0")).unwrap())
}

macro_rules! probe {
    ($event:ident $(, $json:ident)?) => {
        pub mod $event {
            use super::*;
            extern "C" {
                #[link_name = concat!("rust_tracing_", stringify!($event), "_enabled")]
                fn native_enabled() -> c_int;
                #[link_name = concat!("rust_tracing_", stringify!($event), "_emit")]
                fn native_emit(span: u64, parent: u64, name: *const c_char,
                               target: *const c_char, level: *const c_char $(, $json: *const c_char)?);
            }

            pub fn enabled() -> bool {
                unsafe { native_enabled() != 0 }
            }

            pub fn emit(ids: (u64, u64), meta: &Metadata<'_> $(, $json: String)?) {
                let name = text(meta.name());
                let target = text(meta.target());
                let level = text(meta.level().as_str());
                $(let $json = CString::new($json).expect("JSON escapes NUL");)?
                // UST copies the strings synchronously and retains no pointers.
                unsafe {
                    native_emit(ids.0, ids.1, name.as_ptr(), target.as_ptr(), level.as_ptr()
                                $(, $json.as_ptr())?);
                }
            }
        }
    };
}
probe!(event, json);
probe!(span_new, json);
probe!(span_record, json);
probe!(span_enter);
probe!(span_exit);
probe!(span_close);
