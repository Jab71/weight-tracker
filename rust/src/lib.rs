use jni::objects::{JObject, JString};
use jni::sys;
use jni::JNIEnv;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

mod doom;

fn to_string(env: &mut JNIEnv, value: &JString) -> Option<String> {
    env.get_string(value)
        .ok()
        .map(|s| s.to_string_lossy().into_owned())
}

fn records_path(dir: &str) -> PathBuf {
    PathBuf::from(dir).join("weights.txt")
}

fn is_valid_weight(weight: &str) -> bool {
    matches!(weight.trim().parse::<f64>(), Ok(v) if v.is_finite() && v > 0.0)
}

fn format_record(date: &str, time: &str, weight: &str, unit: &str) -> String {
    format!("{} {} {} {}\n", date, time, weight.trim(), unit)
}

/// Удаляет запись по индексу из содержимого файла (порядок без пустых строк).
/// None, если индекс вне диапазона.
fn remove_record(content: &str, index: usize) -> Option<String> {
    let mut lines: Vec<&str> = content.lines().filter(|l| !l.trim().is_empty()).collect();
    if index >= lines.len() {
        return None;
    }
    lines.remove(index);
    let mut out = lines.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    Some(out)
}

/// Заменяет запись по индексу из содержимого файла на новую строку.
/// None, если индекс вне диапазона.
fn replace_record(content: &str, index: usize, new_line: &str) -> Option<String> {
    let mut lines: Vec<String> = content
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.to_string())
        .collect();
    if index >= lines.len() {
        return None;
    }
    lines[index] = new_line.trim_end_matches(['\n', '\r']).to_string();
    let mut out = lines.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    Some(out)
}

/// Пишет файл через временный файл и rename, чтобы сбой посреди записи
/// не затирал исходные данные. На Windows rename поверх файла не работает,
/// поэтому там сначала удаляем цель.
fn write_file_atomic(path: &Path, content: &str) -> bool {
    let tmp = path.with_extension("txt.tmp");
    if std::fs::write(&tmp, content).is_err() {
        return false;
    }
    match std::fs::rename(&tmp, path) {
        Ok(()) => true,
        Err(_) => {
            let _ = std::fs::remove_file(path);
            match std::fs::rename(&tmp, path) {
                Ok(()) => true,
                Err(_) => {
                    let _ = std::fs::remove_file(&tmp);
                    false
                }
            }
        }
    }
}

/// Добавляет запись веса в файл weights.txt в каталоге приложения.
/// Возвращает JNI_TRUE при успешной записи, иначе JNI_FALSE.
///
/// # Safety
/// Вызывается только виртуальной машиной JNI с валидными ссылками на строки.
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
    if !is_valid_weight(&weight) {
        return sys::JNI_FALSE;
    }
    let line = format_record(&date, &time, &weight, &unit);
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
///
/// # Safety
/// Вызывается только виртуальной машиной JNI с валидными ссылками на строки.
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
    if index < 0 {
        return sys::JNI_FALSE;
    }
    let out = match remove_record(&content, index as usize) {
        Some(o) => o,
        None => return sys::JNI_FALSE,
    };
    if write_file_atomic(&path, &out) {
        sys::JNI_TRUE
    } else {
        sys::JNI_FALSE
    }
}

/// Заменяет запись по индексу на новую (дата и время передаются вызывающим).
/// Возвращает JNI_TRUE при успешной перезаписи файла, иначе JNI_FALSE.
///
/// # Safety
/// Вызывается только виртуальной машиной JNI с валидными ссылками на строки.
#[no_mangle]
pub unsafe extern "system" fn Java_com_example_weighttracker_MainActivity_nativeUpdateRecord(
    mut env: JNIEnv,
    _this: JObject,
    dir: JString,
    index: sys::jint,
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
    if !is_valid_weight(&weight) || index < 0 {
        return sys::JNI_FALSE;
    }
    let path = records_path(&dir);
    let content = match std::fs::read_to_string(&path) {
        Ok(c) => c,
        Err(_) => return sys::JNI_FALSE,
    };
    let new_line = format_record(&date, &time, &weight, &unit);
    let out = match replace_record(&content, index as usize, &new_line) {
        Some(o) => o,
        None => return sys::JNI_FALSE,
    };
    if write_file_atomic(&path, &out) {
        sys::JNI_TRUE
    } else {
        sys::JNI_FALSE
    }
}

/// Читает все записи из weights.txt; если файла нет — пустую строку.
/// Битый UTF-8 читается с заменой символов, а не как пустой файл.
///
/// # Safety
/// Вызывается только виртуальной машиной JNI с валидными ссылками на строки.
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
    let content = match std::fs::read(records_path(&dir)) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(_) => String::new(),
    };
    match env.new_string(content) {
        Ok(s) => s.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_weight_accepts_positive_numbers() {
        assert!(is_valid_weight("90"));
        assert!(is_valid_weight("82.5"));
        assert!(is_valid_weight(" 90 "));
        assert!(is_valid_weight("1e2"));
    }

    #[test]
    fn valid_weight_rejects_bad_values() {
        assert!(!is_valid_weight("0"));
        assert!(!is_valid_weight("-1"));
        assert!(!is_valid_weight("NaN"));
        assert!(!is_valid_weight("inf"));
        assert!(!is_valid_weight("abc"));
        assert!(!is_valid_weight(""));
        assert!(!is_valid_weight("5,5"));
    }

    #[test]
    fn format_record_matches_storage_format() {
        assert_eq!(
            format_record("29.12.2026", "14:05:09", " 90 ", "kg"),
            "29.12.2026 14:05:09 90 kg\n"
        );
    }

    #[test]
    fn remove_record_middle_first_and_last() {
        let content = "a\nb\nc\n";
        assert_eq!(remove_record(content, 1), Some("a\nc\n".to_string()));
        assert_eq!(remove_record(content, 0), Some("b\nc\n".to_string()));
        assert_eq!(remove_record(content, 2), Some("a\nb\n".to_string()));
    }

    #[test]
    fn remove_record_only_line_gives_empty() {
        assert_eq!(remove_record("a\n", 0), Some(String::new()));
    }

    #[test]
    fn remove_record_out_of_range_is_none() {
        assert_eq!(remove_record("a\n", 1), None);
        assert_eq!(remove_record("", 0), None);
    }

    #[test]
    fn remove_record_ignores_blank_lines_in_indexing() {
        assert_eq!(remove_record("a\n\n  \nb\n", 1), Some("a\n".to_string()));
    }

    #[test]
    fn remove_record_whitespace_only_file_has_no_records() {
        assert_eq!(remove_record("  \n\t\n", 0), None);
    }

    #[test]
    fn remove_record_keeps_other_lines_verbatim() {
        let content = "29.12.2026 14:05:09 90 kg\n01.01.2026 08:00:00 82.5 lb\n";
        assert_eq!(
            remove_record(content, 0),
            Some("01.01.2026 08:00:00 82.5 lb\n".to_string())
        );
    }

    #[test]
    fn format_record_pounds_roundtrip_through_remove() {
        let first = format_record("01.01.2026", "08:00:00", "82.5", "lb");
        let second = format_record("02.01.2026", "09:00:00", "83", "lb");
        let two = format!("{}{}", first, second);
        assert_eq!(remove_record(&two, 0), Some(second));
    }

    #[test]
    fn weight_never_injects_extra_fields() {
        assert!(!is_valid_weight("90 kg\nfake"));
        assert!(is_valid_weight("90\n"));
        let line = format_record("01.01.2026", "08:00:00", "90\n", "kg");
        assert_eq!(line, "01.01.2026 08:00:00 90 kg\n");
    }

    #[test]
    fn replace_record_middle_keeps_others() {
        let content = "a\nb\nc\n";
        assert_eq!(
            replace_record(content, 1, "B\n"),
            Some("a\nB\nc\n".to_string())
        );
        assert_eq!(
            replace_record(content, 0, "A"),
            Some("A\nb\nc\n".to_string())
        );
    }

    #[test]
    fn replace_record_out_of_range_is_none() {
        assert_eq!(replace_record("a\n", 1, "x\n"), None);
        assert_eq!(replace_record("", 0, "x\n"), None);
    }

    #[test]
    fn replace_record_ignores_blank_lines_in_indexing() {
        assert_eq!(
            replace_record("a\n\nb\n", 1, "B\n"),
            Some("a\nB\n".to_string())
        );
    }

    #[test]
    fn atomic_write_creates_and_overwrites() {
        let path = std::env::temp_dir().join(format!(
            "weighttracker-test-{}-{}.txt",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        assert!(write_file_atomic(&path, "one\n"));
        assert_eq!(
            std::fs::read_to_string(&path).ok(),
            Some("one\n".to_string())
        );
        assert!(write_file_atomic(&path, "two\n"));
        assert_eq!(
            std::fs::read_to_string(&path).ok(),
            Some("two\n".to_string())
        );
        let _ = std::fs::remove_file(&path);
    }
}
