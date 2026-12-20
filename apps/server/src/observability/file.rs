//! 仅用于开发环境的文件输出。每次写入接收一条已格式化的日志。

use std::{
    fs::{self, File},
    io::{self, Write},
    path::PathBuf,
};

const ARCHIVES: usize = 5;

/// 首次写入及故障恢复时重新读取文件大小，进程重启后继续累计。
pub(super) struct RollingFile {
    dir: PathBuf,
    limit: u64,
    active: Option<(File, u64)>,
    failed: bool,
}

impl RollingFile {
    /// 延迟创建目录，确保文件系统异常不会阻断服务初始化。
    pub(super) fn new(dir: PathBuf, limit: u64) -> Self {
        Self {
            dir,
            limit,
            active: None,
            failed: false,
        }
    }

    /// 倒序替换归档，最新归档为 navix-server.log.1。
    fn rotate(&self) -> io::Result<()> {
        for index in (1..ARCHIVES).rev() {
            let from = self.dir.join(format!("navix-server.log.{index}"));
            let to = self.dir.join(format!("navix-server.log.{}", index + 1));
            match fs::rename(from, to) {
                Ok(()) => (),
                Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                Err(e) => return Err(e),
            }
        }
        fs::rename(
            self.dir.join("navix-server.log"),
            self.dir.join("navix-server.log.1"),
        )
    }

    /// 在写入前按字节判断是否轮转，避免把同一条记录拆到两个文件。
    fn append(&mut self, bytes: &[u8]) -> io::Result<()> {
        let path = self.dir.join("navix-server.log");
        let open = || File::options().create(true).append(true).open(&path);
        let (mut file, mut size) = if let Some(active) = self.active.take() {
            active
        } else {
            fs::create_dir_all(&self.dir)?;
            let file = open()?;
            let size = file.metadata()?.len();
            (file, size)
        };
        if size > 0 && size + bytes.len() as u64 > self.limit {
            drop(file);
            self.rotate()?;
            file = open()?;
            size = 0;
        }
        file.write_all(bytes)?;
        self.active = Some((file, size + bytes.len() as u64));
        Ok(())
    }
}

impl Write for RollingFile {
    /// 文件故障时保留控制台输出，仅在状态变化时直接提示，避免递归调用 tracing。
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let failed = self.append(bytes).is_err();
        if failed != self.failed {
            self.failed = failed;
            let (level, message) = if failed {
                (
                    "WARN",
                    "[logging] Cannot write development log, using console only",
                )
            } else {
                ("INFO", "[logging] Development log file available again")
            };
            let _ = writeln!(io::stderr(), "{}", shared_rs::logging::line(level, message));
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some((file, _)) = &mut self.active {
            file.flush()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_after_restart_and_keeps_five_archives() -> io::Result<()> {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        for n in 0..14 {
            let mut writer = RollingFile::new(dir.clone(), 6);
            writer.append(format!("{n:02}\n").as_bytes())?;
        }
        assert_eq!(fs::read_dir(&dir)?.count(), 6);
        let active = dir.join("navix-server.log");
        assert_eq!(fs::read_to_string(&active)?, "12\n13\n");
        fs::remove_file(active)?;
        for index in 1..=5 {
            let path = dir.join(format!("navix-server.log.{index}"));
            let n = 12 - index * 2;
            assert_eq!(
                fs::read_to_string(&path)?,
                format!("{n:02}\n{:02}\n", n + 1)
            );
            fs::remove_file(path)?;
        }
        fs::remove_dir(dir)
    }

    #[test]
    fn file_error_does_not_break_output_and_can_recover() -> io::Result<()> {
        let path = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        File::create_new(&path)?;
        let mut writer = RollingFile::new(path.clone(), 1024);
        writer.write_all(b"first\n")?;
        assert!(writer.failed);
        fs::remove_file(&path)?;
        writer.write_all(b"second\n")?;
        assert!(!writer.failed);
        drop(writer);
        let log = path.join("navix-server.log");
        assert_eq!(fs::read_to_string(&log)?, "second\n");
        fs::remove_file(log)?;
        fs::remove_dir(path)
    }
}
