//! 统一桌面和服务端的本地时间、级别、单行限制与耗时单位。

use std::time::Duration;

/// 只接收调用方筛选过的业务信息，清除控制字符后按完整字符截断。
pub fn line(level: &str, message: &str) -> String {
    let time = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let mut text = format!("{time} {level:<5} ");
    for ch in message.chars() {
        if text.len() + ch.len_utf8() > 4096 {
            while text.len() > 4093 {
                text.pop();
            }
            text.push('…');
            break;
        }
        text.push(
            if ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}') {
                ' '
            } else {
                ch
            },
        );
    }
    text
}

/// 按持续时间选择可直接阅读的单位，避免将不足一毫秒的操作显示为零。
pub fn duration(value: Duration) -> String {
    let s = value.as_secs();
    match s {
        0 if !value.is_zero() && value.as_millis() == 0 => "<1ms".into(),
        0 => format!("{}ms", value.as_millis()),
        1..60 => format!(
            "{}s",
            format!("{:.2}", value.as_secs_f64())
                .trim_end_matches('0')
                .trim_end_matches('.')
        ),
        60..3600 => format!("{}m{:02}s", s / 60, s % 60),
        _ => format!("{}h{:02}m{:02}s", s / 3600, s / 60 % 60, s % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limits_utf8_and_removes_controls() {
        let text = line("INFO", &format!("[app] a\r\n\x1b{}", "测".repeat(2000)));
        assert!(text.contains(" INFO  [app] a   测"));
        assert!(text.len() <= 4096 && text.ends_with('…'));
    }
    #[test]
    fn readable_units() {
        assert_eq!(duration(Duration::from_nanos(1)), "<1ms");
        assert_eq!(duration(Duration::from_millis(3200)), "3.2s");
        assert_eq!(duration(Duration::from_secs(3905)), "1h05m05s");
    }
}
