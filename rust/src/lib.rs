use jni::objects::{JObject, JString};
use jni::sys;
use jni::JNIEnv;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;

fn to_string(env: &mut JNIEnv, value: &JString) -> Option<String> {
    env.get_string(value)
        .ok()
        .map(|s| s.to_string_lossy().into_owned())
}

fn records_path(dir: &str) -> PathBuf {
    PathBuf::from(dir).join("weights.txt")
}

/// Добавляет запись веса в файл weights.txt в каталоге приложения.
/// Возвращает JNI_TRUE при успешной записи, иначе JNI_FALSE.
#[no_mangle]
pub unsafe extern "system" fn Java_com_example_weighttracker_MainActivity_nativeAddRecord(
    mut env: JNIEnv,
    _this: JObject,
    dir: JString,
    date: JString,
    time: JString,
    weight: JString,
    unit: JString,
) -> sys::jboolean {
    let (dir, date, time, weight, unit) = match (
        to_string(&mut env, &dir),
        to_string(&mut env, &date),
        to_string(&mut env, &time),
        to_string(&mut env, &weight),
        to_string(&mut env, &unit),
    ) {
        (Some(d), Some(da), Some(t), Some(w), Some(u)) => (d, da, t, w, u),
        _ => return sys::JNI_FALSE,
    };
    let parsed: f64 = match weight.trim().parse::<f64>() {
        Ok(v) if v.is_finite() && v > 0.0 => v,
        _ => return sys::JNI_FALSE,
    };
    let _ = parsed;
    let line = format!("{} {} {} {}\n", date, time, weight.trim(), unit);
    let mut file = match OpenOptions::new()
        .create(true)
        .append(true)
        .open(records_path(&dir))
    {
        Ok(f) => f,
        Err(_) => return sys::JNI_FALSE,
    };
    match file.write_all(line.as_bytes()) {
        Ok(()) => sys::JNI_TRUE,
        Err(_) => sys::JNI_FALSE,
    }
}

/// Удаляет запись по индексу (порядок как в weights.txt без пустых строк).
/// Возвращает JNI_TRUE при успешной перезаписи файла, иначе JNI_FALSE.
#[no_mangle]
pub unsafe extern "system" fn Java_com_example_weighttracker_MainActivity_nativeDeleteRecord(
    mut env: JNIEnv,
    _this: JObject,
    dir: JString,
    index: sys::jint,
) -> sys::jboolean {
    let dir = match to_string(&mut env, &dir) {
        Some(d) => d,
        None => return sys::JNI_FALSE,
    };
    let path = records_path(&dir);
    let content = match std::fs::read_to_string(&path) {
        Ok(c) => c,
        Err(_) => return sys::JNI_FALSE,
    };
    let mut lines: Vec<&str> = content.lines().filter(|l| !l.trim().is_empty()).collect();
    if index < 0 || index as usize >= lines.len() {
        return sys::JNI_FALSE;
    }
    lines.remove(index as usize);
    let mut out = lines.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    match std::fs::write(&path, out) {
        Ok(()) => sys::JNI_TRUE,
        Err(_) => sys::JNI_FALSE,
    }
}

/// Читает все записи из weights.txt; если файла нет — пустую строку.
#[no_mangle]
pub unsafe extern "system" fn Java_com_example_weighttracker_MainActivity_nativeLoadRecords(
    mut env: JNIEnv,
    _this: JObject,
    dir: JString,
) -> sys::jstring {
    let dir = match to_string(&mut env, &dir) {
        Some(d) => d,
        None => return std::ptr::null_mut(),
    };
    let content = std::fs::read_to_string(records_path(&dir)).unwrap_or_default();
    match env.new_string(content) {
        Ok(s) => s.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}
