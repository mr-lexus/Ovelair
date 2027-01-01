//! JNI is deliberately narrow. Each View owns a renderer on the Android UI thread.
//! The network reader decodes packets separately, keeping all live readings in Rust.
use super::wire::{LiveStream, Stream, unpack};
use hud_core::mobile::Display;
use jni::{
    JNIEnv,
    objects::{JByteArray, JByteBuffer, JFloatArray, JObject, JString},
    sys::{jboolean, jbyteArray, jint, jlong, jstring},
};
use serde_json::Value;
use std::{
    cell::RefCell,
    collections::HashMap,
    ptr,
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicI64, Ordering},
    },
};

struct View {
    display: Display,
    preview: Stream,
    blend: Vec<(String, f64, f64)>,
}

static NEXT: AtomicI64 = AtomicI64::new(1);
// Only one active PC per application. The generation prevents a previously
// cancelled socket from publishing a packet into a new session.
static LIVE: LazyLock<Mutex<(i64, LiveStream)>> = LazyLock::new(Default::default);
thread_local! {
    static VIEWS: RefCell<HashMap<i64, View>> = RefCell::new(HashMap::new());
}

fn string(env: &mut JNIEnv, input: &JString) -> Option<String> {
    env.get_string(input).ok().map(Into::into)
}

fn output(env: &JNIEnv, data: &str) -> jstring {
    env.new_string(data)
        .map(|s| s.into_raw())
        .unwrap_or(ptr::null_mut())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_accoverlay_mobile_Native_begin(_: JNIEnv, _: JObject) -> jlong {
    let generation = NEXT.fetch_add(1, Ordering::Relaxed);
    *LIVE.lock().unwrap() = (generation, LiveStream::default());
    generation
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_accoverlay_mobile_Native_pack(
    mut env: JNIEnv,
    _: JObject,
    msg: JString,
) -> jbyteArray {
    let Some(value) = string(&mut env, &msg).and_then(|s| serde_json::from_str::<Value>(&s).ok())
    else {
        return ptr::null_mut();
    };
    let Ok(bytes) = rmp_serde::to_vec_named(&value) else {
        return ptr::null_mut();
    };
    env.byte_array_from_slice(&bytes)
        .map(|a| a.into_raw())
        .unwrap_or(ptr::null_mut())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_accoverlay_mobile_Native_unpack(
    env: JNIEnv,
    _: JObject,
    id: jlong,
    raw: JByteArray,
    len: jint,
    authorized: jboolean,
) -> jstring {
    // Reuse a per-reader buffer for incoming packets. JNI copies only the valid prefix.
    thread_local! { static BYTES:RefCell<Vec<i8>> = const { RefCell::new(Vec::new()) }; }
    if !(1..=1_048_576).contains(&len) {
        return ptr::null_mut();
    }
    let packet = BYTES.with_borrow_mut(|buf| {
        buf.resize(len as usize, 0);
        env.get_byte_array_region(&raw, 0, buf).ok()?;
        // SAFETY: u8 and i8 have identical layout and every bit pattern is valid.
        unpack(unsafe { std::slice::from_raw_parts(buf.as_ptr().cast(), buf.len()) }).ok()
    });
    let Some(packet) = packet else {
        return ptr::null_mut();
    };
    if matches!(packet["type"].as_str(), Some("telemetry" | "trackPath")) {
        let mut live = LIVE.lock().unwrap();
        if live.0 != id || authorized == 0 {
            return ptr::null_mut();
        }
        let mut notice = live.1.receive(packet);
        if notice.is_null() {
            return output(&env, "");
        }
        notice["nativeFrame"] = id.into();
        return output(&env, &notice.to_string());
    }
    output(&env, &packet.to_string())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_accoverlay_mobile_Native_create(
    env: JNIEnv,
    _: JObject,
    advances: JFloatArray,
) -> jlong {
    let mut widths = [0.; 32];
    if env
        .get_float_array_region(&advances, 0, &mut widths)
        .is_err()
    {
        return 0;
    }
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    VIEWS.with_borrow_mut(|views| {
        views.insert(
            id,
            View {
                display: Display::new(widths),
                preview: Stream::default(),
                blend: Vec::new(),
            },
        )
    });
    id
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_accoverlay_mobile_Native_destroy(_: JNIEnv, _: JObject, id: jlong) {
    VIEWS.with_borrow_mut(|views| views.remove(&id));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_accoverlay_mobile_Native_configure(
    mut env: JNIEnv,
    _: JObject,
    id: jlong,
    raw: JString,
    editing: jboolean,
    page: jint,
) -> jboolean {
    let Some(profile) = string(&mut env, &raw).and_then(|s| serde_json::from_str(&s).ok()) else {
        return 0;
    };
    VIEWS.with_borrow_mut(|views| {
        views
            .get_mut(&id)
            .is_some_and(|view| {
                view.display
                    .configure(&profile, editing != 0, page.rem_euclid(5) as u8)
                    .is_ok()
            })
            .into()
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_accoverlay_mobile_Native_preview(
    mut env: JNIEnv,
    _: JObject,
    id: jlong,
    raw: JString,
) {
    let Some(packet) = string(&mut env, &raw).and_then(|s| serde_json::from_str(&s).ok()) else {
        return;
    };
    VIEWS.with_borrow_mut(|views| {
        if let Some(view) = views.get_mut(&id) {
            let packet: Value = packet;
            view.blend.clear();
            if let Some(fields) = packet["blend"].as_object() {
                for (key, end) in fields {
                    if let Some((a, b)) = packet["sample"][key].as_f64().zip(end.as_f64()) {
                        view.blend.push((key.clone(), a, b));
                    }
                }
            }
            view.preview.update(packet);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_accoverlay_mobile_Native_interpolate(
    _: JNIEnv, _: JObject, id: jlong, fraction: f32,
) {
    VIEWS.with_borrow_mut(|views| {
        if let Some(view) = views.get_mut(&id) {
            for (key, start, end) in &view.blend {
                view.preview.data.sample[key] = Value::from(start + (end-start)*fraction.clamp(0.,1.) as f64);
            }
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_accoverlay_mobile_Native_frame(
    env: JNIEnv,
    _: JObject,
    id: jlong,
    source: jlong,
    width: f32,
    height: f32,
    buffer: JByteBuffer,
    sequence: jlong,
) -> jint {
    let (Ok(address), Ok(size)) = (
        env.get_direct_buffer_address(&buffer),
        env.get_direct_buffer_capacity(&buffer),
    ) else {
        return -1;
    };
    if address.is_null() || size > 16 * 1024 * 1024 {
        return -1;
    }
    // SAFETY: the Android view owns this direct buffer, and never reads it until
    // this synchronous UI-thread call returns. No Rust references escape.
    let bytes = unsafe { std::slice::from_raw_parts_mut(address, size) };
    VIEWS.with_borrow_mut(|views| {
        let Some(view) = views.get_mut(&id) else {
            return -1;
        };
        if source == 0 {
            view.display
                .render(&view.preview.data, width, height, bytes) as jint
        } else {
            let mut live = LIVE.lock().unwrap();
            if live.0 != source {
                return 0;
            }
            view.display
                .render(live.1.sample(sequence), width, height, bytes) as jint
        }
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_accoverlay_mobile_Native_regions(
    env: JNIEnv,
    _: JObject,
    id: jlong,
) -> jstring {
    VIEWS.with_borrow(|views| {
        let Some(view) = views.get(&id) else {
            return output(&env, "[]");
        };
        output(
            &env,
            &serde_json::to_string(view.display.regions()).unwrap_or_default(),
        )
    })
}
